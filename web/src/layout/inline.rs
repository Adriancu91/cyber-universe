//! Inline formatting contexts (CSS 2.1 §9.4.2, §10.8; CSS Text 3 §4 white space, §5 line breaking):
//! white space processing, words and break opportunities, greedy line filling around floats,
//! text-align / text-indent, vertical-align and the line box height from the inline boxes' leading.

use super::block::{AbsPending, Cx, Flow, edges, lp, replaced_size};
use super::{BoxId, Inline, Kind, Line, Piece, Rect};
use crate::style::{ComputedStyle, Float, Position, TextAlign, TextTransform, VerticalAlign, WhiteSpace};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum A {
    Word { bx: BoxId, text: String, w: f32 },
    /// A space: `breakable` when a line may end here; `collapsible` ones vanish at line ends.
    Space { bx: BoxId, w: f32, breakable: bool, collapsible: bool, text: &'static str },
    Break(BoxId),
    Start(BoxId, f32),
    End(BoxId, f32),
    Atomic(BoxId),
    Float(BoxId),
    Abs(BoxId),
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x1B000..=0x1B2FF | 0x20000..=0x2FFFF)
}

/// Punctuation no line may start with: UAX #14 classes CL, CP, EX, IS, NS and closing QU (sorted code points).
const NO_BREAK_BEFORE: [u32; 107] = [
    0x0021, 0x0022, 0x0027, 0x0029, 0x002C, 0x002E, 0x003A, 0x003B, 0x003F, 0x005D, 0x007D, 0x0E5A, 0x0E5B, 0x0F3B,
    0x0F3D, 0x169C, 0x17D4, 0x17D6, 0x17DA, 0x2019, 0x201D, 0x203C, 0x2046, 0x207E, 0x208E, 0x232A, 0x2769, 0x276B,
    0x276D, 0x276F, 0x2771, 0x2773, 0x2775, 0x27E7, 0x27E9, 0x27EB, 0x2984, 0x2986, 0x2988, 0x298A, 0x298C, 0x298E,
    0x2990, 0x2992, 0x2994, 0x2996, 0x2998, 0x29D9, 0x29DB, 0x29FD, 0x3001, 0x3002, 0x3005, 0x3009, 0x300B, 0x300D,
    0x300F, 0x3011, 0x3015, 0x3017, 0x3019, 0x301B, 0x301C, 0x301E, 0x301F, 0x303B, 0x303C, 0x309B, 0x309C, 0x309D,
    0x309E, 0x30A0, 0x30FB, 0x30FD, 0x30FE, 0xFE36, 0xFE38, 0xFE3A, 0xFE3C, 0xFE3E, 0xFE40, 0xFE42, 0xFE44, 0xFE48,
    0xFE50, 0xFE52, 0xFE54, 0xFE55, 0xFE5A, 0xFE5C, 0xFE5E, 0xFF01, 0xFF09, 0xFF0C, 0xFF0E, 0xFF1A, 0xFF1B, 0xFF1F,
    0xFF3D, 0xFF5D, 0xFF60, 0xFF61, 0xFF63, 0xFF64, 0xFF65, 0xFF9E, 0xFF9F,
];

/// Punctuation no line may end with: UAX #14 class OP and opening QU (sorted code points).
const NO_BREAK_AFTER: [u32; 65] = [
    0x0028, 0x005B, 0x007B, 0x0F3A, 0x0F3C, 0x169B, 0x2018, 0x201A, 0x201C, 0x201E, 0x2045, 0x207D, 0x208D, 0x2329,
    0x2768, 0x276A, 0x276C, 0x276E, 0x2770, 0x2772, 0x2774, 0x27E6, 0x27E8, 0x27EA, 0x2983, 0x2985, 0x2987, 0x2989,
    0x298B, 0x298D, 0x298F, 0x2991, 0x2993, 0x2995, 0x2997, 0x29D8, 0x29DA, 0x29FC, 0x3008, 0x300A, 0x300C, 0x300E,
    0x3010, 0x3014, 0x3016, 0x3018, 0x301A, 0x301D, 0xFE35, 0xFE37, 0xFE39, 0xFE3B, 0xFE3D, 0xFE3F, 0xFE41, 0xFE43,
    0xFE47, 0xFE59, 0xFE5B, 0xFE5D, 0xFF08, 0xFF3B, 0xFF5B, 0xFF5F, 0xFF62,
];

/// The marks `line-break: loose` lets a line start with (CSS Text 3 §5.3): iteration marks, the middle dot, colons
/// and the fullwidth exclamation and question marks.
fn loose_breaks_before(c: char) -> bool {
    matches!(c as u32, 0x3005 | 0x303B | 0x309D | 0x309E | 0x30FB | 0x30FC | 0x30FD | 0x30FE | 0xFF01 | 0xFF1A | 0xFF1B | 0xFF1F | 0x203C | 0x2047..=0x2049)
}

fn no_break_before(c: char) -> bool {
    NO_BREAK_BEFORE.binary_search(&(c as u32)).is_ok()
}

fn no_break_after(c: char) -> bool {
    NO_BREAK_AFTER.binary_search(&(c as u32)).is_ok()
}

fn transform(t: &str, tt: TextTransform, word_start: bool) -> String {
    match tt {
        TextTransform::None => t.into(),
        TextTransform::Uppercase => t.to_uppercase(),
        TextTransform::Lowercase => t.to_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::new();
            let mut first = word_start;
            for c in t.chars() {
                if first && c.is_alphanumeric() {
                    out.extend(c.to_uppercase());
                    first = false;
                } else {
                    out.push(c);
                }
            }
            out
        }
    }
}

/// The inline edges (margin + border + padding) of an inline box: (left, right).
pub(crate) fn inline_edges(s: &ComputedStyle, cb_w: f32) -> (f32, f32) {
    let (p, b) = edges(s, cb_w);
    let ml = s.margin[3].map_or(0.0, |m| lp(m, cb_w));
    let mr = s.margin[1].map_or(0.0, |m| lp(m, cb_w));
    (ml + b.left + p.left, mr + b.right + p.right)
}

/// White space processing and word splitting of a container's inline items.
pub(crate) fn atoms(cx: &Cx, c: BoxId, items: &[Inline], cb_w: f32) -> Vec<A> {
    let mut out = Vec::new();
    let mut prev_collapsible = true;
    // (The sides where a block cut an inline box have no edges.)
    let cut = |b: BoxId, start: bool| cx.boxes[c].cuts.contains(&(b, start));
    // Segment breaks kept as forced breaks (white-space-trim: discard-inner removes them, not <br>s).
    let mut segs: Vec<usize> = Vec::new();
    for it in items {
        // (Spaces on either side of a white-space-trim box's edges are collapsed after trimming: see below.)
        if let Inline::Start(b) | Inline::End(b) = it
            && cx.boxes[*b].style.ws_trim != 0
        {
            prev_collapsible = false;
        }
        match it {
            Inline::Start(b) => out.push(A::Start(*b, if cut(*b, true) { 0.0 } else { inline_edges(&cx.boxes[*b].style, cb_w).0 })),
            Inline::End(b) => out.push(A::End(*b, if cut(*b, false) { 0.0 } else { inline_edges(&cx.boxes[*b].style, cb_w).1 })),
            Inline::Atomic(b) => {
                out.push(A::Atomic(*b));
                prev_collapsible = false;
            }
            Inline::Float(b) => out.push(A::Float(*b)),
            Inline::Abs(b) => out.push(A::Abs(*b)),
            Inline::Break(b) => {
                out.push(A::Break(*b));
                prev_collapsible = true;
            }
            Inline::Text(b, t) => {
                let s = cx.boxes[*b].style.clone();
                let ws = s.white_space;
                let collapse = ws.collapses_spaces();
                let newlines = ws.keeps_newlines();
                let wraps = ws.wraps();
                let space_w = cx.fonts.width(" ", &s) + s.word_spacing + s.letter_spacing;
                let justified = cx.boxes[c].style.text_align == TextAlign::Justify || cx.boxes[c].style.text_align_last == Some(TextAlign::Justify);
                let mut word = String::new();
                // A word that goes on across inline box edges is still the same word (for capitalize).
                let mut word_start = !matches!(out.iter().rev().find(|a| !matches!(a, A::Start(..) | A::End(..))), Some(A::Word { .. }));
                let flush = |word: &mut String, out: &mut Vec<A>, word_start: &mut bool| {
                    if word.is_empty() {
                        return;
                    }
                    let text = transform(word, s.text_transform, *word_start);
                    let w = word_width(cx, &text, &s);
                    out.push(A::Word { bx: *b, text, w });
                    word.clear();
                    *word_start = false;
                };
                let chars: Vec<char> = t.chars().collect();
                for (ci, &c) in chars.iter().enumerate() {
                    let next = chars.get(ci + 1).copied();
                    let c = match c {
                        '\r' | '\x0C' => ' ',
                        '\t' if collapse => ' ',
                        '\n' if !newlines => ' ',
                        c => c,
                    };
                    match c {
                        '\n' => {
                            flush(&mut word, &mut out, &mut word_start);
                            segs.push(out.len());
                            out.push(A::Break(*b));
                            prev_collapsible = true;
                            word_start = true;
                        }
                        ' ' => {
                            flush(&mut word, &mut out, &mut word_start);
                            word_start = true;
                            if collapse {
                                if prev_collapsible {
                                    // A collapsed space that may wrap still lets the line break where it was, on
                                    // the space it joined (CSS Text 3 §4.1.1, §5.1).
                                    if wraps
                                        && let Some(A::Space { breakable, collapsible: true, .. }) = out.iter_mut().rev().find(|a| !matches!(a, A::Start(..) | A::End(..)))
                                    {
                                        *breakable = true;
                                    }
                                    continue;
                                }
                                prev_collapsible = true;
                                out.push(A::Space { bx: *b, w: space_w, breakable: wraps, collapsible: true, text: " " });
                            } else {
                                out.push(A::Space { bx: *b, w: space_w, breakable: wraps, collapsible: false, text: " " });
                            }
                        }
                        '\t' => {
                            flush(&mut word, &mut out, &mut word_start);
                            let tw = if s.tab_size.1 { s.tab_size.0 } else { space_w * s.tab_size.0 };
                            out.push(A::Space { bx: *b, w: tw, breakable: wraps, collapsible: false, text: "        " });
                            prev_collapsible = false;
                        }
                        // In justified text a no-break space is a word separator too (CSS Text 3 §7.2).
                        c if justified && word_separator(c).is_some() => {
                            flush(&mut word, &mut out, &mut word_start);
                            let text = word_separator(c).unwrap_or(" ");
                            let w = cx.fonts.width(text, &s) + s.word_spacing + s.letter_spacing;
                            out.push(A::Space { bx: *b, w, breakable: false, collapsible: false, text });
                            prev_collapsible = false;
                            word_start = true;
                        }
                        '\u{AD}' => {}
                        '\u{200B}' => {
                            flush(&mut word, &mut out, &mut word_start);
                            out.push(A::Space { bx: *b, w: 0.0, breakable: wraps, collapsible: false, text: "" });
                            // (It is not white space: a space after it stays.)
                            prev_collapsible = false;
                        }
                        // break-spaces (without break-all): the other space separators do not wrap on their own; they go with what is
                        // before them (no break before), with a break after (CSS Text 3 §4.1.3, UAX #14 BA).
                        c if other_space(c).is_some() && s.white_space == WhiteSpace::BreakSpaces && !breaks_anywhere(&s) => {
                            word.push(c);
                            flush(&mut word, &mut out, &mut word_start);
                            if !matches!(c, '\u{2007}' | '\u{202F}') {
                                out.push(A::Space { bx: *b, w: 0.0, breakable: wraps, collapsible: false, text: "" });
                            }
                            prev_collapsible = false;
                        }
                        c if other_space(c).is_some() => {
                            flush(&mut word, &mut out, &mut word_start);
                            let text = other_space(c).unwrap_or(" ");
                            let w = cx.fonts.width(text, &s) + s.letter_spacing;
                            // (The figure space and the narrow no-break space allow no break after them.)
                            let breakable = wraps && !matches!(c, '\u{2007}' | '\u{202F}');
                            out.push(A::Space { bx: *b, w, breakable, collapsible: false, text });
                            prev_collapsible = false;
                            word_start = true;
                        }
                        c if is_cjk(c) && s.word_break_keep => {
                            // keep-all: CJK letters join like Latin ones; a break stays after commas and stops.
                            word.push(c);
                            let stop = matches!(c, '\u{3001}' | '\u{3002}' | '\u{FF0C}' | '\u{FF0E}' | '\u{FF61}' | '\u{FF64}');
                            // auto-phrase guesses Japanese phrases: one ends where kana gives way to kanji or katakana.
                            let phrase_end = s.word_break_phrase
                                && matches!(c as u32, 0x3041..=0x309F)
                                && next.is_some_and(|n| matches!(n as u32, 0x30A0..=0x30FF | 0x4E00..=0x9FFF));
                            if (stop || phrase_end) && !next.is_some_and(no_break_before) {
                                flush(&mut word, &mut out, &mut word_start);
                                out.push(A::Space { bx: *b, w: 0.0, breakable: wraps, collapsible: false, text: "" });
                            }
                            prev_collapsible = false;
                        }
                        c if is_cjk(c) => {
                            // Ideographs break on both sides, but not before closing or after opening punctuation.
                            let held = |c: char| {
                                (no_break_before(c) && !(s.line_break_loose && loose_breaks_before(c)))
                                    || (s.white_space == WhiteSpace::BreakSpaces && !breaks_anywhere(&s) && other_space(c).is_some())
                            };
                            if !held(c) {
                                flush(&mut word, &mut out, &mut word_start);
                            }
                            word.push(c);
                            if !no_break_after(c) && !next.is_some_and(held) {
                                flush(&mut word, &mut out, &mut word_start);
                                out.push(A::Space { bx: *b, w: 0.0, breakable: wraps, collapsible: false, text: "" });
                            }
                            prev_collapsible = false;
                        }
                        c => {
                            word.push(c);
                            prev_collapsible = false;
                            if c == '-' && word.chars().count() > 2 {
                                flush(&mut word, &mut out, &mut word_start);
                                out.push(A::Space { bx: *b, w: 0.0, breakable: wraps, collapsible: false, text: "" });
                            }
                        }
                    }
                }
                flush(&mut word, &mut out, &mut word_start);
            }
        }
    }
    trim_white_space(cx, c, out, &segs)
}

/// `white-space-trim` (CSS Text 4 §4.2): the collapsible spaces just before (discard-before) or after (discard-after)
/// an inline box or inline-block go away, and all white space just inside a box's edges or the block's
/// (discard-inner, preserved spaces, tabs and segment breaks included). Other boxes' edges do not stop the search.
fn trim_white_space(cx: &Cx, c: BoxId, atoms: Vec<A>, segs: &[usize]) -> Vec<A> {
    let bits = |b: BoxId| cx.boxes[b].style.ws_trim;
    if bits(c) == 0 && !atoms.iter().any(|a| matches!(a, A::Start(b, _) | A::Atomic(b) if bits(*b) != 0)) {
        return atoms;
    }
    let n = atoms.len();
    let mut kill = alloc::vec![false; n];
    // From `from` on (or back), across box edges other than `own`'s; `inner` also takes preserved white space.
    let mut sweep = |from: usize, back: bool, inner: bool, own: Option<BoxId>| {
        let mut j = from as isize;
        while j >= 0 && (j as usize) < n {
            let k = j as usize;
            match &atoms[k] {
                A::Space { collapsible: true, .. } => kill[k] = true,
                // (Only spaces and tabs: U+3000 and the other space separators are not white space here.)
                A::Space { text, .. } if inner && !text.is_empty() && text.bytes().all(|c| c == b' ') => kill[k] = true,
                A::Break(_) if inner && segs.contains(&k) => kill[k] = true,
                A::Start(b, _) | A::End(b, _) if Some(*b) != own => {}
                _ => break,
            }
            j += if back { -1 } else { 1 };
        }
    };
    if bits(c) & 4 != 0 {
        // At the block's start, a leading run with segment breaks goes up to its last one (the first line keeps
        // its indentation).
        let run = atoms.iter().take_while(|a| matches!(a, A::Space { .. } | A::Break(_) | A::Start(..) | A::End(..))).count();
        match (0..run).rev().find(|k| segs.contains(k)) {
            Some(last) => sweep(last, true, true, None),
            None => sweep(0, false, true, None),
        }
        sweep(n.wrapping_sub(1), true, true, None);
    }
    for (i, a) in atoms.iter().enumerate() {
        match a {
            // An inline-block (a block container, not a replaced box or a flex / grid one): before and after it.
            A::Atomic(b)
                if cx.boxes[*b].style.display == crate::style::Display::InlineBlock && cx.boxes[*b].kind != super::Kind::Replaced =>
            {
                let t = bits(*b);
                if t & 1 != 0 && i > 0 {
                    sweep(i - 1, true, false, None);
                }
                if t & 2 != 0 {
                    sweep(i + 1, false, false, None);
                }
            }
            A::Start(b, _) => {
                let t = bits(*b);
                if t & 1 != 0 && i > 0 {
                    sweep(i - 1, true, false, Some(*b));
                }
                if t & 4 != 0 {
                    sweep(i + 1, false, true, Some(*b));
                }
            }
            A::End(b, _) => {
                let t = bits(*b);
                if t & 4 != 0 && i > 0 {
                    sweep(i - 1, true, true, Some(*b));
                }
                if t & 2 != 0 {
                    sweep(i + 1, false, false, Some(*b));
                }
            }
            _ => {}
        }
    }
    // The collapsible spaces left: one in a row (across box edges) stays.
    let mut out = Vec::with_capacity(n);
    let mut prev_space = false;
    for (a, k) in atoms.into_iter().zip(kill) {
        if k {
            continue;
        }
        match a {
            A::Space { collapsible: true, .. } if prev_space => continue,
            A::Space { collapsible: true, .. } => prev_space = true,
            A::Start(..) | A::End(..) => {}
            _ => prev_space = false,
        }
        out.push(a);
    }
    out
}

/// The "other space separators" (CSS Text 3 §4.1.3: Unicode Zs besides U+0020 and U+00A0), as text.
fn other_space(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{1680}' => "\u{1680}",
        '\u{2000}' => "\u{2000}",
        '\u{2001}' => "\u{2001}",
        '\u{2002}' => "\u{2002}",
        '\u{2003}' => "\u{2003}",
        '\u{2004}' => "\u{2004}",
        '\u{2005}' => "\u{2005}",
        '\u{2006}' => "\u{2006}",
        '\u{2007}' => "\u{2007}",
        '\u{2008}' => "\u{2008}",
        '\u{2009}' => "\u{2009}",
        '\u{200A}' => "\u{200A}",
        '\u{202F}' => "\u{202F}",
        '\u{205F}' => "\u{205F}",
        '\u{3000}' => "\u{3000}",
        _ => return None,
    })
}

/// Whether an atom is an other space separator that hangs at the end of a line whatever overflows (white-space
/// normal, nowrap and pre-line; CSS Text 3 §4.1.3 step 4). Under pre-wrap it hangs like the preserved spaces.
fn hangs_always(cx: &Cx, a: &A) -> bool {
    matches!(a, A::Space { bx, text, .. } if text.chars().next().and_then(other_space).is_some()
        && cx.boxes[*bx].style.white_space.collapses_spaces())
}

fn atom_width(cx: &Cx, a: &A) -> f32 {
    match a {
        A::Word { w, .. } | A::Space { w, .. } => *w,
        A::Start(_, w) | A::End(_, w) => *w,
        A::Atomic(b) => cx.boxes[*b].frame.margin_box().w,
        _ => 0.0,
    }
}

/// The bidi embedding levels of a container's atoms (UAX #9 over its whole text, `unicode-bidi` on its inline
/// boxes as the formatting characters CSS Writing Modes 3 §2.4.2 lists), and each atom's paragraph level; words of mixed
/// levels are split. No levels when everything is left to right at level 0.
fn bidi_levels(cx: &Cx, atoms: &mut Vec<A>, cs: &ComputedStyle) -> (Vec<u8>, Vec<u8>) {
    use crate::bidi::{self, Class};
    let ctrl = |s: &ComputedStyle, open: bool| -> &'static [char] {
        match (s.unicode_bidi, s.rtl, open) {
            (1, false, true) => &['\u{202A}'],
            (1, true, true) => &['\u{202B}'],
            (2, false, true) => &['\u{2066}'],
            (2, true, true) => &['\u{2067}'],
            (3, false, true) => &['\u{202D}'],
            (3, true, true) => &['\u{202E}'],
            (4, false, true) => &['\u{2066}', '\u{202D}'],
            (4, true, true) => &['\u{2067}', '\u{202E}'],
            (5, _, true) => &['\u{2068}'],
            (1 | 3, _, false) => &['\u{202C}'],
            (2 | 5, _, false) => &['\u{2069}'],
            (4, _, false) => &['\u{202C}', '\u{2069}'],
            _ => &[],
        }
    };
    // The characters, and for each atom the range of them it holds.
    let mut chars: Vec<char> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(atoms.len());
    for a in atoms.iter() {
        let s = chars.len();
        match a {
            A::Word { text, .. } => chars.extend(text.chars()),
            A::Space { text, .. } => chars.extend(text.chars()),
            A::Break(_) => chars.push(' '),
            A::Atomic(_) => chars.push('\u{FFFC}'),
            A::Start(ib, _) => chars.extend_from_slice(ctrl(&cx.boxes[*ib].style, true)),
            A::End(ib, _) => chars.extend_from_slice(ctrl(&cx.boxes[*ib].style, false)),
            _ => {}
        }
        ranges.push((s, chars.len()));
    }
    let cls: Vec<Class> = chars.iter().map(|&c| bidi::class(c)).collect();
    // Forced line breaks end bidi paragraphs; with `plaintext` each one takes the direction of its first strong
    // letter (CSS Writing Modes 3 §2.4.1).
    let mut paras: Vec<(usize, usize, u8)> = Vec::new();
    let mut ps = 0;
    for (k, a) in atoms.iter().enumerate() {
        if let A::Break(_) = a {
            paras.push((ps, ranges[k].1, 0));
            ps = ranges[k].1;
        }
    }
    paras.push((ps, chars.len(), 0));
    for p in &mut paras {
        p.2 = if cs.unicode_bidi == 5 { u8::from(bidi::first_strong(&chars[p.0..p.1].iter().collect::<String>()) == Some(true)) } else { u8::from(cs.rtl) };
    }
    let base = paras[0].2;
    // (Formatting characters in the text still need taking out.)
    // (An override on the container itself covers each of its paragraphs.)
    let over = matches!(cs.unicode_bidi, 3 | 4);
    if base == 0 && !over && !cls.iter().any(|c| matches!(c, Class::R | Class::AL | Class::AN)) && !chars.iter().any(|c| bidi_control(*c)) {
        return (Vec::new(), Vec::new());
    }
    let mut lv: Vec<u8> = Vec::with_capacity(cls.len());
    for &(s, e, b) in &paras {
        if over {
            let mut c = alloc::vec![if cs.rtl { Class::RLO } else { Class::LRO }];
            c.extend_from_slice(&cls[s..e]);
            lv.extend_from_slice(&bidi::levels(&c, b)[1..]);
        } else {
            lv.extend(bidi::levels(&cls[s..e], b));
        }
    }
    let base_at = |c: usize| paras.iter().find(|p| c < p.1).map_or(base, |p| p.2);
    // Per atom: words split where the level changes; an atom without characters takes the level next to it (the
    // following one for a box start, the one before otherwise).
    let mut out_atoms: Vec<A> = Vec::with_capacity(atoms.len());
    let mut out: Vec<u8> = Vec::with_capacity(atoms.len());
    let mut bases: Vec<u8> = Vec::with_capacity(atoms.len());
    let n = atoms.len();
    for (k, a) in core::mem::take(atoms).into_iter().enumerate() {
        let (s, e) = ranges[k];
        let near = |fwd: bool| -> u8 {
            if fwd {
                (k + 1..n).find(|&m| ranges[m].1 > ranges[m].0).map_or(base, |m| lv[ranges[m].0])
            } else {
                (0..k).rev().find(|&m| ranges[m].1 > ranges[m].0).map_or(base, |m| lv[ranges[m].1 - 1])
            }
        };
        match a {
            // (The formatting characters are not drawn.)
            A::Word { bx, text, w } if lv[s..e].iter().any(|l| *l != lv[s]) || text.chars().any(bidi_control) => {
                let st = cx.boxes[bx].style.clone();
                let ch: Vec<(char, u8)> = text.chars().zip(lv[s..e].iter().copied()).filter(|(c, _)| !bidi_control(*c)).collect();
                if ch.is_empty() {
                    // Only formatting characters: an empty word keeps the atom's place.
                    out_atoms.push(A::Word { bx, text: String::new(), w: 0.0 });
                    out.push(lv[s]);
                }
                let mut p = 0;
                while p < ch.len() {
                    let mut q = p + 1;
                    while q < ch.len() && ch[q].1 == ch[p].1 {
                        q += 1;
                    }
                    let piece: String = ch[p..q].iter().map(|c| c.0).collect();
                    let pw = word_width(cx, &piece, &st);
                    out_atoms.push(A::Word { bx, text: piece, w: pw });
                    out.push(ch[p].1);
                    p = q;
                }
                let _ = w;
            }
            A::Start(..) if e == s => {
                out.push(near(true));
                out_atoms.push(a);
            }
            A::Start(..) | A::End(..) if e > s => {
                // (A box edge sits at the level outside the box.)
                out.push(lv[s]);
                out_atoms.push(a);
            }
            a => {
                out.push(if e > s { lv[s] } else { near(false) });
                out_atoms.push(a);
            }
        }
        bases.resize(out.len(), base_at(s));
    }
    *atoms = out_atoms;
    (out, bases)
}

/// A word's width with its letter spacing; the bidi formatting characters in it take no room.
fn word_width(cx: &Cx, text: &str, s: &ComputedStyle) -> f32 {
    if text.chars().any(bidi_control) {
        let t: String = text.chars().filter(|c| !bidi_control(*c)).collect();
        return word_width(cx, &t, s);
    }
    cx.fonts.width(text, s) + s.letter_spacing * text.chars().count() as f32
}

/// The bidi formatting characters (marks, embeddings, overrides, isolates): they act, they are not drawn.
fn bidi_control(c: char) -> bool {
    matches!(c as u32, 0x200E | 0x200F | 0x061C | 0x202A..=0x202E | 0x2066..=0x2069)
}

/// The leading box of an inline box: (ascent + half-leading, descent + half-leading).
fn leading(cx: &Cx, s: &ComputedStyle) -> (f32, f32) {
    let (a, d) = cx.fonts.metrics(s);
    let lh = if s.line_height == crate::style::LineHeight::Normal { cx.fonts.normal_line_height(s) } else { s.line_height_px() };
    let half = (lh - (a + d)) / 2.0;
    (a + half, d + half)
}

/// How far an inline box's baseline sits below its parent's (positive = down).
fn va_shift(cx: &Cx, s: &ComputedStyle, parent: &ComputedStyle, own_top: f32, own_bottom: f32) -> f32 {
    let pfs = parent.font_size;
    let (pa, pd) = cx.fonts.metrics(parent);
    match s.vertical_align {
        VerticalAlign::Baseline | VerticalAlign::Top | VerticalAlign::Bottom => 0.0,
        VerticalAlign::Sub => pfs * 0.2,
        VerticalAlign::Super => -pfs * 0.35,
        VerticalAlign::Len(v) => -v.resolve(0.0),
        VerticalAlign::Middle => -pfs * 0.25 - (own_bottom + own_top) / 2.0,
        VerticalAlign::TextTop => -pa - own_top,
        VerticalAlign::TextBottom => pd - own_bottom,
    }
}

/// Lays out the lines of block container `b` between x0 and x0 + w of the flow's coordinates.
pub fn layout_lines(cx: &mut Cx, b: BoxId, x0: f32, w: f32, flow: &mut Flow) {
    let cs = cx.boxes[b].style.clone();
    let mut shrink = 0.0;
    // (Balancing is for short texts, as in browsers. Under line-clamp, only a clamp of this block's own lines,
    // by number, is balanced: the lines kept, with the same content in them.)
    let clamp = cx.clamp_n.filter(|_| cx.clamping);
    if cs.wrap_balance && cs.white_space.wraps() && (!cx.clamping || clamp.is_some()) {
        // text-wrap: balance (CSS Text 4 §6.1.2): the narrowest lines that keep the same lines count and height, laid
        // out on trial (on a copy of the flow; the absolute boxes they record are dropped). They never get narrower
        // than the longest word, so no word is broken for it.
        let trial = |cx: &mut Cx, s: f32| {
            let mut f = flow.clone();
            let na = cx.abs.len();
            lines_at(cx, b, x0, w, &mut f, s);
            cx.abs.truncate(na);
            let ls = &cx.boxes[b].lines;
            (ls.len(), ls.last().map_or(0.0, |l| l.rect.y + l.rect.h))
        };
        let n0 = trial(cx, 0.0);
        let total = cx.boxes[b].lines.len();
        if let Some(n) = clamp
            && total > n
            && n >= 2
        {
            // Clamped first: the letters the n lines keep, less the words the ellipsis displaces from the last one.
            // Then those letters, with the ellipsis after them, balanced over the n lines (CSS Text 4 §6.1.2).
            let ell = cx.fonts.width("\u{2026}", &cs);
            let target = {
                let ls = &cx.boxes[b].lines;
                let before: usize = ls[..n - 1].iter().map(|l| line_letters(l)).sum();
                before + fitting_letters(cx, &ls[n - 1], ell)
            };
            let fits = |cx: &mut Cx, s: f32| {
                trial(cx, s);
                let mut seen = 0;
                for l in cx.boxes[b].lines.iter().take(n) {
                    let here = line_letters(l);
                    if seen + here >= target {
                        // (The line's box keeps its full width; the shrink narrows where it wraps.)
                        return end_of_letter(cx, l, target - seen) + ell <= l.rect.x + l.rect.w - s + 0.5;
                    }
                    seen += here;
                }
                false
            };
            let (mut lo, mut hi) = (0.0f32, w);
            for _ in 0..12 {
                let mid = (lo + hi) / 2.0;
                if fits(cx, mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            shrink = lo;
        } else if (2..=6).contains(&n0.0) {
            let words = inline_content_widths(cx, b, w).0;
            let (mut lo, mut hi) = (0.0f32, (w - words).max(0.0));
            for _ in 0..12 {
                let mid = (lo + hi) / 2.0;
                let t = trial(cx, mid);
                if t.0 == n0.0 && t.1 <= n0.1 + 0.01 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            shrink = lo;
        }
    }
    lines_at(cx, b, x0, w, flow, shrink);
}

/// The letters (not spaces) of a line's text.
fn line_letters(l: &Line) -> usize {
    l.pieces.iter().map(|p| if let Piece::Text { text, .. } = p { text.chars().filter(|c| !c.is_whitespace()).count() } else { 0 }).sum()
}

/// Where on line `l` its `k`-th letter ends.
fn end_of_letter(cx: &Cx, l: &Line, mut k: usize) -> f32 {
    for p in &l.pieces {
        let Piece::Text { bx, x, text, .. } = p else { continue };
        let here = text.chars().filter(|c| !c.is_whitespace()).count();
        if k > here {
            k -= here;
            continue;
        }
        let mut seen = 0;
        let end = text.char_indices().find_map(|(i, c)| {
            seen += usize::from(!c.is_whitespace());
            (seen == k).then_some(i + c.len_utf8())
        });
        return x + cx.fonts.width(&text[..end.unwrap_or(0)], &cx.boxes[*bx].style);
    }
    l.rect.x
}

/// How many letters of line `l`, word by word, end early enough to leave room for an ellipsis `ell` wide.
fn fitting_letters(cx: &Cx, l: &Line, ell: f32) -> usize {
    let right = l.rect.x + l.rect.w;
    let mut n = 0;
    for p in &l.pieces {
        let Piece::Text { bx, x, text, .. } = p else { continue };
        let st = &cx.boxes[*bx].style;
        let mut start = 0;
        for word in text.split(' ') {
            let end = start + word.len();
            if !word.is_empty() {
                if x + cx.fonts.width(&text[..end], st) + ell > right + 0.5 {
                    return n;
                }
                n += word.chars().count();
            }
            start = end + 1;
        }
    }
    n
}

/// The lines of a block, each line `shrink` narrower than the room it has (for balancing).
fn lines_at(cx: &mut Cx, b: BoxId, x0: f32, w: f32, flow: &mut Flow, shrink: f32) {
    // A box may be laid out again (flex items are measured first): start from no lines.
    cx.boxes[b].lines.clear();
    let items = core::mem::take(&mut cx.boxes[b].inlines);
    let mut atoms = atoms(cx, b, &items, w);
    cx.boxes[b].inlines = items;
    let cs = cx.boxes[b].style.clone();
    let (mut lv, mut bases) = bidi_levels(cx, &mut atoms, &cs);
    // The container's height, when definite, for the percentage heights of replaced elements on its lines.
    let cb_h = {
        let f = cx.boxes[b].frame;
        let pv = f.padding.v() + f.border.v();
        super::block::spec_height(&cs, None, pv).map(|h| super::block::clamp_h(&cs, h, None, pv)).or(cx.given_h.filter(|g| g.0 == b).map(|g| g.1))
    };
    // Atomic inlines and floats get their sizes first.
    for a in &atoms {
        match a {
            A::Atomic(k) => size_atomic(cx, *k, w, cb_h, flow.positioned),
            A::Float(k) => {
                super::block::layout_atomic_box(cx, *k, w, cb_h, flow.positioned);
            }
            _ => {}
        }
    }
    let strut = leading(cx, &cs);
    let mut i = 0;
    let mut first_line = true;
    let indent = lp(cs.text_indent, w);
    let mut deferred_floats: Vec<BoxId> = Vec::new();
    let mut n = atoms.len();
    // A line taller than the strut (atomic inlines) is laid out again against the floats beside its full height.
    let mut tall: Option<f32> = None;
    while i < n || !deferred_floats.is_empty() {
        let line_y = flow.y + flow.pending.value();
        for f in deferred_floats.drain(..) {
            place_float_at(cx, flow, f, x0, w, line_y);
        }
        if i >= n {
            break;
        }
        // Collapsible spaces at the start of a line go away.
        while i < n && matches!(atoms[i], A::Space { collapsible: true, .. }) {
            i += 1;
        }
        let est_h = tall.take().unwrap_or(strut.0 + strut.1);
        let (mut lx0, mut lx1) = flow.floats.band(line_y, est_h, x0, x0 + w);
        let ind = if first_line { indent } else { 0.0 };
        let mut avail = lx1 - lx0 - ind - shrink;
        let mut width = 0.0f32;
        let mut has_content = false;
        // Block-level absolute boxes after content on this line (their static position is below it).
        let mut below: Vec<BoxId> = Vec::new();
        let mut last_break: Option<(usize, f32)> = None;
        let mut j = i;
        let mut forced = false;
        while j < n {
            match &atoms[j] {
                A::Float(f) => {
                    let f = *f;
                    let fw = cx.boxes[f].frame.margin_box().w;
                    // The float goes on this line only if the content up to the next break opportunity fits too.
                    let mut rest = 0.0;
                    for a in &atoms[j + 1..] {
                        match a {
                            A::Space { breakable: true, .. } | A::Break(_) | A::Float(_) => break,
                            A::Atomic(_) if cs.white_space.wraps() => break,
                            A::Abs(_) => {}
                            a => rest += atom_width(cx, a),
                        }
                    }
                    // That content does not fit: the line ends at the last break, and the float comes with the next.
                    if width + rest > avail + 0.01
                        && has_content
                        && let Some((at, _)) = last_break
                    {
                        j = at;
                        break;
                    }
                    // (Collapsible spaces before it would end the line, so they take no room.)
                    let sp: f32 = atoms[i..j].iter().rev().take_while(|a| matches!(a, A::Space { collapsible: true, .. } | A::Float(_))).filter(|a| !matches!(a, A::Float(_))).map(|a| atom_width(cx, a)).sum();
                    if width - sp + rest + fw <= avail + 0.01 || !has_content {
                        place_float_at(cx, flow, f, x0, w, line_y);
                        let band = flow.floats.band(line_y, est_h, x0, x0 + w);
                        lx0 = band.0;
                        lx1 = band.1;
                        avail = lx1 - lx0 - ind - shrink;
                    } else {
                        deferred_floats.push(f);
                    }
                    j += 1;
                    continue;
                }
                A::Abs(a) => {
                    let ks = cx.boxes[*a].style.clone();
                    // A block-level box starts where a block would: at the container's start edge (the right one
                    // in right-to-left text), not after the line's content.
                    let rtl_block = cs.rtl && !ks.abs_inline;
                    let ltr_block = !cs.rtl && !ks.abs_inline;
                    cx.abs.push(AbsPending {
                        bx: *a,
                        origin: flow.origin,
                        sx: if rtl_block || ltr_block { x0 } else { lx0 + ind + width },
                        sy: line_y,
                        rtl_w: rtl_block.then_some(w),
                        cb: if ks.position == Position::Fixed { None } else { flow.positioned },
                        area: None,
                        align: None,
                    });
                    // After content on the line, a block-level box starts below it, as a block would.
                    if !ks.abs_inline && has_content {
                        below.push(*a);
                    }
                    j += 1;
                    continue;
                }
                A::Break(_) => {
                    j += 1;
                    forced = true;
                    has_content = true;
                    break;
                }
                _ => {}
            }
            // A preserved tab reaches the next tab stop (every tab-size from the block's start edge), at least half a `ch`
            // away (CSS Text 3 §4.2).
            if let A::Space { bx, text: "        ", w: tw, .. } = &mut atoms[j] {
                let ts = &cx.boxes[*bx].style;
                let space = cx.fonts.width(" ", ts) + ts.word_spacing + ts.letter_spacing;
                let stop = if ts.tab_size.1 { ts.tab_size.0 } else { space * ts.tab_size.0 };
                if stop <= 0.0 {
                    *tw = 0.0;
                } else {
                    let pos = (lx0 - x0) + ind + width;
                    let mut next = (((pos / stop) as i64) as f32 + 1.0) * stop - pos;
                    if next < cx.fonts.width("0", ts) / 2.0 - 0.01 {
                        next += stop;
                    }
                    *tw = next;
                }
            }
            let aw = atom_width(cx, &atoms[j]);
            let is_space = matches!(atoms[j], A::Space { .. });
            // A word must fit with the inline ends that close right after it (their margins, borders, padding,
            // negative ones included), up to the next break opportunity.
            let mut ends = 0.0;
            if let A::Word { .. } = atoms[j] {
                // Words that follow with no break opportunity between (across inline box edges) go with it.
                let mut k = j + 1;
                while let Some(a @ (A::End(..) | A::Start(..) | A::Word { .. })) = atoms.get(k) {
                    ends += atom_width(cx, a);
                    k += 1;
                }
            }
            // Spaces never push to the next line: collapsible ones vanish, pre-wrap ones hang.
            let hangs = matches!(atoms[j], A::Space { bx, collapsible: false, .. } if cx.boxes[bx].style.white_space == WhiteSpace::PreWrap)
                || hangs_always(cx, &atoms[j]);
            if width + aw + ends > avail + 0.01 && (has_content || matches!(atoms[j], A::Word { .. })) && !hangs && !matches!(atoms[j], A::Space { collapsible: true, .. } | A::End(..)) {
                // word-break: break-all makes every letter a break opportunity: the word fills the line first.
                if let A::Word { bx, text, w: ww } = &atoms[j]
                    && breaks_anywhere(&cx.boxes[*bx].style)
                    && cx.boxes[*bx].style.white_space.wraps()
                    && text.chars().count() > 1
                {
                    let (bx, text, ww) = (*bx, text.clone(), *ww);
                    let st = cx.boxes[bx].style.clone();
                    if let Some((head, tail)) = split_word(cx, &st, &text, avail - width, false) {
                        let hw = cx.fonts.width(&head, &st);
                        atoms[j] = A::Word { bx, text: head, w: hw };
                        atoms.insert(j + 1, A::Word { bx, text: tail, w: ww - hw });
                        if !lv.is_empty() {
                            lv.insert(j + 1, lv[j]);
                            bases.insert(j + 1, bases[j]);
                        }
                        j += 1;
                        has_content = true;
                        break;
                    }
                }
                // line-break: anywhere: a preserved space that does not fit starts the next line.
                if let A::Space { bx, collapsible: false, .. } = atoms[j]
                    && cx.boxes[bx].style.line_break_anywhere
                    && cx.boxes[bx].style.white_space.wraps()
                {
                    break;
                }
                // A preserved space that does not fit (break-spaces) after a break-all word: the latest break is
                // inside that word, before its last letter.
                if matches!(atoms[j], A::Space { collapsible: false, .. })
                    && j > i
                    && let A::Word { bx, text, w: ww } = &atoms[j - 1]
                    && breaks_anywhere(&cx.boxes[*bx].style)
                    && cx.boxes[*bx].style.white_space.wraps()
                    && text.chars().count() > 1
                    && last_break.is_none_or(|(at, _)| at < j)
                {
                    let (bx, text, ww) = (*bx, text.clone(), *ww);
                    let st = cx.boxes[bx].style.clone();
                    let cut = text.char_indices().last().map_or(0, |(k, _)| k);
                    let (head, tail) = (String::from(&text[..cut]), String::from(&text[cut..]));
                    let hw = cx.fonts.width(&head, &st);
                    atoms[j - 1] = A::Word { bx, text: head, w: hw };
                    atoms.insert(j, A::Word { bx, text: tail, w: ww - hw });
                    if !lv.is_empty() {
                        lv.insert(j, lv[j - 1]);
                        bases.insert(j, bases[j - 1]);
                    }
                    break;
                }
                if let Some((at, _)) = last_break {
                    j = at;
                    break;
                }
                // No break opportunity yet: break inside the word when allowed, else overflow.
                if let A::Word { bx, text, w: ww } = &atoms[j] {
                    let st = cx.boxes[*bx].style.clone();
                    if (st.overflow_wrap_anywhere || breaks_anywhere(&st) || st.word_break_word || st.word_break_keep) && st.white_space.wraps() && text.chars().count() > 1 {
                        let (bx, text, ww) = (*bx, text.clone(), *ww);
                        let room = avail - width;
                        if let Some((head, tail)) = split_word(cx, &st, &text, room, width == 0.0) {
                            let hw = cx.fonts.width(&head, &st);
                            atoms[j] = A::Word { bx, text: head, w: hw };
                            atoms.insert(j + 1, A::Word { bx, text: tail, w: ww - hw });
                        if !lv.is_empty() {
                            lv.insert(j + 1, lv[j]);
                            bases.insert(j + 1, bases[j]);
                        }
                            j += 1;
                            has_content = true;
                            break;
                        }
                    }
                }
            }
            // Atomic inlines are break opportunities on both sides (CSS Text 3 §5.1, like ideographs).
            if let A::Atomic(_) = atoms[j]
                && cs.white_space.wraps()
            {
                if has_content && width + aw > avail + 0.01 {
                    if j > i {
                        break;
                    }
                }
                last_break = Some((j + 1, width + aw));
            }
            if is_space {
                if let A::Space { breakable: true, .. } = atoms[j] {
                    last_break = Some((j + 1, width));
                }
            } else if !matches!(atoms[j], A::Start(_, 0.0) | A::End(_, 0.0)) {
                has_content = true;
            }
            if let A::Space { collapsible: false, .. } = atoms[j] {
                has_content = true;
            }
            width += aw;
            j += 1;
            // A long word alone on a line that may break inside.
            if j == n {
                break;
            }
        }
        // `n` grows when a word was split.
        n = atoms.len();
        // Content too wide for a line shortened by floats moves down until it fits or no float is beside it
        // (CSS 2.1 §9.5). (Not when the line placed a float itself.)
        // Floats this line placed already stay placed: only a leading run of them (with spaces and
        // empty inline edges) is passed over.
        let need = atoms[i..j].iter().filter_map(|a| if let A::Atomic(k) = a { Some(cx.boxes[*k].frame.margin_box().h) } else { None }).fold(0.0f32, f32::max);
        if need > est_h + 0.01
            && !atoms[i..j].iter().any(|a| matches!(a, A::Float(_)))
            && flow.floats.band(line_y, need, x0, x0 + w) != (lx0, lx1)
        {
            tall = Some(need);
            continue;
        }
        let lead = atoms[i..j].iter().take_while(|a| matches!(a, A::Float(_) | A::Space { .. } | A::Start(_, 0.0) | A::End(_, 0.0))).count();
        let restart = i + atoms[i..i + lead].iter().rposition(|a| matches!(a, A::Float(_))).map_or(0, |k| k + 1);
        // (Trailing spaces hang; text that may not wrap stays beside the floats, as browsers do.)
        let trail: f32 = atoms[restart..j].iter().rev().take_while(|a| matches!(a, A::Space { .. })).map(|a| atom_width(cx, a)).sum();
        let wraps = cs.white_space.wraps() && atoms[restart..j].iter().all(|a| !matches!(a, A::Word { bx, .. } if !cx.boxes[*bx].style.white_space.wraps()));
        if has_content
            && wraps
            && width - trail > avail + 0.01
            && (lx0 > x0 + 0.01 || lx1 < x0 + w - 0.01)
            && !atoms[restart..j].iter().any(|a| matches!(a, A::Float(_)))
        {
            let next = flow.floats.items.iter().filter(|(r, _)| r.w > 0.0 && r.y < line_y + est_h.max(0.01) && r.bottom() > line_y).map(|(r, _)| r.bottom()).fold(f32::MAX, f32::min);
            if next < f32::MAX {
                flow.resolve(cx.boxes);
                flow.y = flow.y.max(next);
                // (The line starts again, after the floats it placed.)
                i = restart;
                continue;
            }
        }
        let (line_start, line_end) = (i, j);
        let line = &atoms[i..j];
        i = j;
        let content = has_content || line.iter().any(|a| matches!(a, A::Start(_, w) | A::End(_, w) if *w > 0.0));
        let shift = if !content {
            // An empty line: an inline-level absolute box sits where text-align puts a zero-width inline.
            align_shift(physical_align(&cs), lx1 - lx0 - ind)
        } else {
            let y = flow.resolve(cx.boxes);
            let last_line = i >= atoms.len() || forced;
            // (text-indent is on the start side: the right one in right-to-left text.)
            let (ls, le) = if cs.rtl { (lx0, lx1 - ind) } else { (lx0 + ind, lx1) };
            let line_lv = if lv.is_empty() { &[][..] } else { &lv[line_start..line_end] };
            let base_level = bases.get(line_start).copied().unwrap_or(0);
            let s = place_line(cx, b, line, line_lv, base_level, ls, le, y, flow, strut, &cs, last_line, forced, first_line);
            first_line = false;
            let bottom = flow.y + flow.pending.value();
            for e in cx.abs.iter_mut().filter(|e| below.contains(&e.bx)) {
                e.sy = bottom;
            }
            s
        };
        below.clear();
        if shift != 0.0 {
            let ids: Vec<BoxId> = line.iter().filter_map(|a| if let A::Abs(k) = a { Some(*k) } else { None }).collect();
            for e in cx.abs.iter_mut().filter(|e| ids.contains(&e.bx)) {
                if cx.boxes[e.bx].style.abs_inline {
                    e.sx += shift;
                }
            }
        }
    }
    // The open-ended pieces count of `n` changes when words split: finish with any trailing floats.
    let line_y = flow.y + flow.pending.value();
    for f in deferred_floats.drain(..) {
        place_float_at(cx, flow, f, x0, w, line_y);
    }
}

/// `word-break: break-all` or `line-break: anywhere`: a break opportunity between any two letters.
fn breaks_anywhere(st: &ComputedStyle) -> bool {
    st.word_break_all || st.line_break_anywhere
}

/// Whether `word-break: break-all` may break before `chars[k]`: never before closing punctuation, a solidus or a
/// no-break space, nor after opening punctuation, a prefix sign or a no-break space (UAX #14 CL/IS/SY/GL/OP/PR).
/// Under keep-all (only used when nothing else fits) the breaks are the usual ones next to CJK letters.
fn letter_break_ok(st: &ComputedStyle, chars: &[char], k: usize) -> bool {
    if k == 0 || k >= chars.len() {
        return true;
    }
    let (a, b) = (chars[k - 1], chars[k]);
    if st.word_break_keep && !st.line_break_anywhere && !st.overflow_wrap_anywhere && !st.word_break_word && !st.overflow_wrap_min {
        return (is_cjk(a) || is_cjk(b)) && !no_break_before(b) && !no_break_after(a);
    }
    if st.line_break_anywhere || !st.word_break_all {
        return true;
    }
    let prefix = matches!(a, '$' | '+' | '\\' | '\u{A3}' | '\u{A5}' | '\u{B1}' | '\u{20AC}' | '\u{2116}');
    !(no_break_before(b) || matches!(b, '/' | '\u{A0}') || no_break_after(a) || prefix || a == '\u{A0}')
}

fn split_word(cx: &Cx, st: &ComputedStyle, text: &str, room: f32, line_empty: bool) -> Option<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut k = 0;
    let mut acc = String::new();
    while k < chars.len() {
        let mut t = acc.clone();
        t.push(chars[k]);
        if cx.fonts.width(&t, st) > room {
            break;
        }
        acc = t;
        k += 1;
    }
    if k == 0 {
        if !line_empty {
            return None;
        }
        k = 1;
    }
    // Never inside a grapheme cluster: back up to its start (or, on an empty line, go on to its end).
    let joined = |k: usize| {
        k > 0 && k < chars.len() && (extends(chars[k]) || chars[k - 1] == '\u{200D}' || !letter_break_ok(st, &chars, k))
    };
    let mut b = k;
    while joined(b) {
        b -= 1;
    }
    if b == 0 {
        if !line_empty {
            return None;
        }
        b = k;
        while joined(b) {
            b += 1;
        }
    }
    let k = b;
    if k >= chars.len() {
        return None;
    }
    Some((chars[..k].iter().collect(), chars[k..].iter().collect()))
}

/// A character that joins the one before it into a grapheme cluster: combining marks, joiners, variation
/// selectors, emoji modifiers and tags.
fn extends(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200C | 0x200D | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F | 0xE0100..=0xE01EF)
}

fn place_float_at(cx: &mut Cx, flow: &mut Flow, f: BoxId, x0: f32, w: f32, y: f32) {
    let left = cx.boxes[f].style.float == Float::Left;
    let mb = cx.boxes[f].frame.margin_box();
    let s = cx.boxes[f].style.clone();
    let mut y0 = y;
    if s.clear != crate::style::Clear::None {
        let (l, r) = match s.clear {
            crate::style::Clear::Left => (true, false),
            crate::style::Clear::Right => (false, true),
            _ => (true, true),
        };
        y0 = y0.max(flow.floats.clear(l, r));
    }
    let (x, fy) = flow.floats.place(mb.w, mb.h, left, y0, x0, x0 + w);
    let fr = &mut cx.boxes[f].frame;
    fr.content.x = x + fr.margin.left + fr.border.left + fr.padding.left;
    fr.content.y = fy + fr.margin.top + fr.border.top + fr.padding.top;
}

/// Sizes an atomic inline (its frame size; the position comes with its line).
fn size_atomic(cx: &mut Cx, k: BoxId, cb_w: f32, cb_h: Option<f32>, positioned: Option<BoxId>) {
    if cx.boxes[k].kind == Kind::Replaced {
        let s = cx.boxes[k].style.clone();
        let (p, b) = edges(&s, cb_w);
        let (w, h) = replaced_size(&cx.boxes[k], cb_w, cb_h);
        let f = &mut cx.boxes[k].frame;
        f.padding = p;
        f.border = b;
        f.margin.left = s.margin[3].map_or(0.0, |m| lp(m, cb_w));
        f.margin.right = s.margin[1].map_or(0.0, |m| lp(m, cb_w));
        f.margin.top = s.margin[0].map_or(0.0, |m| lp(m, cb_w));
        f.margin.bottom = s.margin[2].map_or(0.0, |m| lp(m, cb_w));
        f.content.w = w;
        f.content.h = h;
        cx.boxes[k].root = true;
    } else {
        super::block::layout_atomic_box(cx, k, cb_w, cb_h, positioned);
    }
}

/// text-align with `start` / `end` turned into left / right by the direction.
fn physical_align(cs: &ComputedStyle) -> TextAlign {
    physical(cs.text_align, cs.rtl)
}

fn physical(a: TextAlign, rtl: bool) -> TextAlign {
    match (a, rtl) {
        (TextAlign::Start, false) | (TextAlign::End, true) => TextAlign::Left,
        (TextAlign::Start, true) | (TextAlign::End, false) => TextAlign::Right,
        (a, _) => a,
    }
}

/// The word separators other than the space that justification stretches (CSS Text 3 §7.2): no-break space,
/// Ethiopic word space, Aegean, Ugaritic and Phoenician word dividers.
fn word_separator(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{A0}' => "\u{A0}",
        '\u{1361}' => "\u{1361}",
        '\u{10100}' => "\u{10100}",
        '\u{10101}' => "\u{10101}",
        '\u{1039F}' => "\u{1039F}",
        '\u{1091F}' => "\u{1091F}",
        _ => return None,
    })
}

/// A justification opportunity: a space where the line may break or another word separator, but not a preserved
/// tab (CSS Text 3 §7.3).
fn justifies(a: &A) -> bool {
    matches!(a, A::Space { breakable, text, .. } if (*breakable || text.chars().next().and_then(word_separator).is_some()) && *text != "        ")
}

/// How far text-align moves a line's start when `extra` space is left on it.
fn align_shift(a: TextAlign, extra: f32) -> f32 {
    match a {
        TextAlign::Right | TextAlign::End => extra.max(0.0),
        TextAlign::Center => extra.max(0.0) / 2.0,
        _ => 0.0,
    }
}

/// Positions the atoms of one line box at y, between x_start and x_end; gives how far text-align moved its start.
#[allow(clippy::too_many_arguments)]
fn place_line(
    cx: &mut Cx,
    b: BoxId,
    line: &[A],
    lv: &[u8],
    base: u8,
    x_start: f32,
    x_end: f32,
    y: f32,
    flow: &mut Flow,
    strut: (f32, f32),
    cs: &ComputedStyle,
    last_line: bool,
    forced: bool,
    _first: bool,
) -> f32 {
    // Trailing collapsible spaces do not count.
    let mut end = line.len();
    while end > 0 {
        match &line[end - 1] {
            A::Space { collapsible: true, .. } | A::Float(_) | A::Abs(_) | A::Break(_) => end -= 1,
            A::End(_, _) => {
                // Spaces before an inline box's end still trail.
                let mut k = end - 1;
                while k > 0 && matches!(line[k - 1], A::End(..)) {
                    k -= 1;
                }
                if k > 0 && matches!(line[k - 1], A::Space { collapsible: true, .. }) {
                    // Drop that space: rebuild below by skipping it.
                    break;
                }
                break;
            }
            _ => break,
        }
    }
    // Spaces at the end of the line: collapsible ones go away; preserved ones under pre-wrap hang (CSS Text 3
    // §4.1.3) and then do not count for alignment (they are still painted): always at a soft wrap, only when they
    // would overflow before a forced break or the end of the block.
    let pw: Vec<bool> = line
        .iter()
        .map(|a| matches!(a, A::Space { bx, collapsible: false, .. } if cx.boxes[*bx].style.white_space == WhiteSpace::PreWrap))
        .collect();
    let always: Vec<bool> = line.iter().map(|a| hangs_always(cx, a)).collect();
    // (Collapsible spaces between hanging other space separators are not at the end of the line: still painted.)
    let last_always = always.iter().rposition(|x| *x);
    let end_kind = |k: usize, hang: bool| {
        matches!(line[k], A::End(..) | A::Float(_) | A::Abs(_) | A::Break(_) | A::Space { collapsible: true, .. }) || (hang && pw[k]) || always[k]
    };
    let trailing_with = |idx: usize, hang: bool| -> bool {
        (matches!(line[idx], A::Space { collapsible: true, .. }) || (hang && pw[idx]) || always[idx]) && (idx + 1..line.len()).all(|k| end_kind(k, hang))
    };
    let avail = x_end - x_start;
    let hang = {
        let all: f32 = (0..line.len()).filter(|&k| !trailing_with(k, false)).map(|k| atom_width(cx, &line[k])).sum();
        (!forced && !last_line) || all > avail + 0.01
    };
    let trailing: Vec<bool> = (0..line.len()).map(|k| trailing_with(k, hang)).collect();
    let trailing_space = |idx: usize| trailing[idx];
    let used: f32 = (0..line.len()).filter(|&k| !trailing_space(k)).map(|k| atom_width(cx, &line[k])).sum();
    let extra = (avail - used).max(0.0);
    // (A justified last line aligns to the start, the right edge in right-to-left text.)
    // The last line (and one before a forced break): text-align-last, or by default text-align with justify
    // turned to start.
    let last = last_line || forced;
    // (With `plaintext` start and end follow the paragraph's own direction.)
    let rtl = if cs.unicode_bidi == 5 { base % 2 == 1 } else { cs.rtl };
    let align = match (last, cs.text_align_last) {
        (true, Some(a)) => physical(a, rtl),
        (true, None) if cs.text_align == TextAlign::Justify => physical(TextAlign::Start, rtl),
        _ => physical(cs.text_align, rtl),
    };
    // Only the content after the last preserved tab is justified (CSS Text 3 §7.1.1).
    let after_tab = line.iter().rposition(|a| matches!(a, A::Space { text: "        ", .. })).map_or(0, |k| k + 1);
    let (mut x, justify_gap) = match align {
        TextAlign::Right => (x_start + extra, 0.0),
        TextAlign::Center => (x_start + extra / 2.0, 0.0),
        TextAlign::Justify if cs.text_justify_none => (x_start, 0.0),
        TextAlign::Justify => {
            let gaps = (after_tab..line.len()).filter(|&k| justifies(&line[k]) && !trailing_space(k)).count();
            (x_start, if gaps > 0 { extra / gaps as f32 } else { 0.0 })
        }
        _ => (x_start, 0.0),
    };
    // Content too long for the line is start-aligned: it overflows the end edge, the left one in right-to-left text
    // (CSS Text 3 §6.1).
    if used > avail + 0.01 {
        x = if rtl { x_start + avail - used } else { x_start };
    }
    let start_shift = x - x_start;
    let _ = end;

    // Vertical metrics: shifts of the inline boxes, then the line's top and bottom around the baseline 0.
    let mut stack: Vec<(BoxId, f32)> = Vec::new(); // (inline box, baseline shift)
    // Inline boxes open at the start of this line (from earlier lines) are found by scanning back.
    let mut top = -strut.0;
    let mut bottom = strut.1;
    let mut shifts: Vec<(BoxId, f32)> = Vec::new();
    let mut atomic_tops: Vec<(BoxId, f32)> = Vec::new();
    let mut late: Vec<(BoxId, bool)> = Vec::new(); // vertical-align top / bottom atomics
    // vertical-align top / bottom inline boxes: (box, at top, subtree top, subtree bottom, where its subtree's
    // shifts and atomic tops start, where they end).
    #[allow(clippy::type_complexity)]
    let mut late_ib: Vec<(BoxId, bool, f32, f32, (usize, usize), Option<(usize, usize)>)> = Vec::new();
    let open_before = open_inline_boxes(cx, b, line);
    for &ib in &open_before {
        let parent_shift = stack.last().map_or(0.0, |s| s.1);
        let st = cx.boxes[ib].style.clone();
        let parent = stack.last().map_or(cs.clone(), |s| (*cx.boxes[s.0].style).clone());
        let (a, d) = leading(cx, &st);
        let sh = parent_shift + va_shift(cx, &st, &parent, -a, d);
        top = top.min(sh - a);
        bottom = bottom.max(sh + d);
        stack.push((ib, sh));
        shifts.push((ib, sh));
    }
    for a in line {
        match a {
            A::Start(ib, _) => {
                let parent_shift = stack.last().map_or(0.0, |s| s.1);
                let st = cx.boxes[*ib].style.clone();
                let parent = stack.last().map_or(cs.clone(), |s| (*cx.boxes[s.0].style).clone());
                let (aa, d) = leading(cx, &st);
                let sh = parent_shift + va_shift(cx, &st, &parent, -aa, d);
                if matches!(st.vertical_align, VerticalAlign::Top | VerticalAlign::Bottom) && late_ib.iter().all(|l| l.5.is_some()) {
                    // An inline box aligned to the line's top or bottom: its subtree is placed once the line is known.
                    late_ib.push((*ib, st.vertical_align == VerticalAlign::Top, sh - aa, sh + d, (shifts.len(), atomic_tops.len()), None));
                } else if let Some(l) = late_ib.iter_mut().rev().find(|l| l.5.is_none()) {
                    l.2 = l.2.min(sh - aa);
                    l.3 = l.3.max(sh + d);
                } else {
                    top = top.min(sh - aa);
                    bottom = bottom.max(sh + d);
                }
                stack.push((*ib, sh));
                shifts.push((*ib, sh));
            }
            A::End(ib, _) => {
                if let Some(p) = stack.iter().rposition(|s| s.0 == *ib) {
                    stack.truncate(p);
                }
                if let Some(l) = late_ib.iter_mut().find(|l| l.0 == *ib && l.5.is_none()) {
                    l.5 = Some((shifts.len(), atomic_tops.len()));
                }
            }
            A::Atomic(k) => {
                let parent_shift = stack.last().map_or(0.0, |s| s.1);
                let st = cx.boxes[*k].style.clone();
                let parent = stack.last().map_or(cs.clone(), |s| (*cx.boxes[s.0].style).clone());
                let f = cx.boxes[*k].frame;
                let mb = f.margin_box();
                // The atomic's baseline: its last line's (inline-block, overflow visible), else its bottom margin edge.
                let base_from_top = match cx.boxes[*k].last_baseline {
                    Some(lb) if cx.boxes[*k].kind == Kind::InlineBlock && st.overflow_y == crate::style::Overflow::Visible => {
                        f.margin.top + f.border.top + f.padding.top + lb
                    }
                    // An inline table: its first row's baseline.
                    Some(lb) if cx.boxes[*k].kind == Kind::Table => f.margin.top + f.border.top + f.padding.top + lb,
                    _ => mb.h,
                };
                match st.vertical_align {
                    VerticalAlign::Top | VerticalAlign::Bottom => late.push((*k, st.vertical_align == VerticalAlign::Top)),
                    VerticalAlign::Middle => {
                        let t = parent_shift - parent.font_size * 0.25 - mb.h / 2.0;
                        top = top.min(t);
                        bottom = bottom.max(t + mb.h);
                        atomic_tops.push((*k, t));
                    }
                    _ => {
                        let sh = parent_shift + va_shift(cx, &st, &parent, -base_from_top, mb.h - base_from_top);
                        let t = sh - base_from_top;
                        if let Some(l) = late_ib.iter_mut().rev().find(|l| l.5.is_none()) {
                            l.2 = l.2.min(t);
                            l.3 = l.3.max(t + mb.h);
                        } else {
                            top = top.min(t);
                            bottom = bottom.max(t + mb.h);
                        }
                        atomic_tops.push((*k, t));
                    }
                }
            }
            _ => {}
        }
    }
    // Boxes aligned to the top grow the line downward; those aligned to the bottom grow it upward.
    let late_h: Vec<(f32, bool)> = late.iter().map(|(k, at_top)| (cx.boxes[*k].frame.margin_box().h, *at_top)).chain(late_ib.iter().map(|l| (l.3 - l.2, l.1))).collect();
    for &(h, at_top) in &late_h {
        if bottom - top < h {
            if at_top {
                bottom = top + h;
            } else {
                top = bottom - h;
            }
        }
    }
    for l in &late_ib {
        let delta = if l.1 { top - l.2 } else { bottom - l.3 };
        let (s0, a0) = l.4;
        let (s1, a1) = l.5.unwrap_or((shifts.len(), atomic_tops.len()));
        for e in &mut shifts[s0..s1] {
            e.1 += delta;
        }
        for e in &mut atomic_tops[a0..a1] {
            e.1 += delta;
        }
    }
    let baseline = y - top;
    let line_h = bottom - top;
    for (k, at_top) in late {
        let h = cx.boxes[k].frame.margin_box().h;
        let t = if at_top { top } else { bottom - h };
        atomic_tops.push((k, t));
    }

    // Horizontal pass: pieces.
    let shift_of = |ib: BoxId| shifts.iter().rev().find(|s| s.0 == ib).map_or(0.0, |s| s.1);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut spans: Vec<(BoxId, f32, bool)> = open_before.iter().map(|&ib| (ib, x, false)).collect();
    let mut cur_text: Option<(BoxId, f32, f32, String)> = None; // (box, x, width, text)
    let flush_text = |cur: &mut Option<(BoxId, f32, f32, String)>, pieces: &mut Vec<Piece>, shift: &dyn Fn(BoxId) -> f32, owner_is_container: &dyn Fn(BoxId) -> bool| {
        if let Some((bx, tx, tw, t)) = cur.take()
            && !t.is_empty()
        {
            let sh = if owner_is_container(bx) { 0.0 } else { shift(bx) };
            pieces.push(Piece::Text { bx, x: tx, y: baseline + sh, w: tw, text: t });
        }
    };
    let owners: Vec<(BoxId, bool)> = line
        .iter()
        .filter_map(|a| match a {
            A::Word { bx, .. } | A::Space { bx, .. } => Some((*bx, *bx == b || cx.boxes[*bx].kind != Kind::InlineBox)),
            _ => None,
        })
        .collect();
    let is_container = |bx: BoxId| owners.iter().find(|o| o.0 == bx).is_some_and(|o| o.1);
    // Bidi: white space at the line's end goes back to the paragraph level (L1), then the items take their visual
    // order (L2); words at an odd level are drawn with their letters reversed and mirrored (L4).
    let mut lvl = lv.to_vec();
    for k in (0..lvl.len()).rev() {
        match line[k] {
            A::Space { .. } | A::Break(_) => lvl[k] = base,
            // (Box edges and out-of-flow boxes are not characters: passed over.)
            A::Start(..) | A::End(..) | A::Float(_) | A::Abs(_) => {}
            _ => break,
        }
    }
    let order: Vec<usize> = if lvl.is_empty() { (0..line.len()).collect() } else { crate::bidi::visual_order(&lvl) };
    // Reordered lines: each inline box shows as many pieces as it has runs of items side by side (CSS Writing
    // Modes 3 §2.4.3). Its start edge goes on its first piece in its own direction (the left one when left to
    // right), its end edge on its last one; the edge items themselves take no room where the reordering put them.
    let reordered = !lvl.is_empty();
    let mut owners: Vec<Vec<BoxId>> = Vec::new();
    let mut boxes_here: Vec<BoxId> = Vec::new();
    // (Per visual position: the edges drawn before / after its item: (box, left side, width).)
    let mut before: Vec<Vec<(BoxId, bool, f32)>> = Vec::new();
    let mut after: Vec<Vec<(BoxId, bool, f32)>> = Vec::new();
    if reordered {
        let mut stack: Vec<BoxId> = open_before.clone();
        boxes_here = open_before.clone();
        for a in line {
            if let A::Start(ib, _) = a {
                stack.push(*ib);
                boxes_here.push(*ib);
            }
            owners.push(stack.clone());
            if let A::End(ib, _) = a
                && let Some(p) = stack.iter().rposition(|s| s == ib)
            {
                stack.truncate(p);
            }
        }
        before = alloc::vec![Vec::new(); order.len()];
        after = alloc::vec![Vec::new(); order.len()];
        // Outer boxes first: their edges go outside the inner ones'.
        for &ib in &boxes_here {
            let runs = runs_of(&order, &owners, ib);
            let (Some(&(l0, _)), Some(&(_, r1))) = (runs.first(), runs.last()) else { continue };
            let rtl = cx.boxes[ib].style.rtl;
            let (lw, rw) = inline_edges(&cx.boxes[ib].style, x_end - x_start);
            for a in line {
                match a {
                    // (The edges' widths are physical: the left one's on the left whatever the direction.)
                    A::Start(b2, _) if *b2 == ib => {
                        if rtl { after[r1].insert(0, (ib, false, rw)) } else { before[l0].push((ib, true, lw)) }
                    }
                    A::End(b2, _) if *b2 == ib => {
                        if rtl { before[l0].push((ib, true, lw)) } else { after[r1].insert(0, (ib, false, rw)) }
                    }
                    _ => {}
                }
            }
        }
    }
    // In a right-to-left paragraph the preserved spaces that hang at the line's end are on its left: they hang out
    // of the line there.
    if reordered && base % 2 == 1 {
        let hang: f32 = order.iter().take_while(|&&k| matches!(line[k], A::Space { .. }) && trailing_space(k)).filter(|&&k| pw[k] || always[k]).map(|&k| atom_width(cx, &line[k])).sum();
        x -= hang;
    }
    let mut edge_x: Vec<(BoxId, bool, f32)> = Vec::new();
    let (mut pre_x, mut post_x) = (alloc::vec![0.0f32; order.len()], alloc::vec![0.0f32; order.len()]);
    for (pos, &k) in order.iter().enumerate() {
        let a = &line[k];
        if reordered {
            if pos > 0 {
                for &(ib, left, ew) in &after[pos - 1] {
                    edge_x.push((ib, left, x));
                    x += ew;
                }
                post_x[pos - 1] = x;
            }
            pre_x[pos] = x;
            for &(ib, left, ew) in &before[pos] {
                edge_x.push((ib, left, x));
                x += ew;
            }
        }
        match a {
            A::Word { bx, text, w } if lvl.get(k).is_some_and(|l| l % 2 == 1) => {
                let text: String = text.chars().rev().map(crate::bidi::mirror).collect();
                match &mut cur_text {
                    Some((cb, _, cw, ct)) if *cb == *bx => {
                        ct.push_str(&text);
                        *cw += w;
                    }
                    _ => {
                        flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                        cur_text = Some((*bx, x, *w, text));
                    }
                }
                x += w;
            }
            A::Word { bx, text, w } => {
                match &mut cur_text {
                    Some((cb, _, cw, ct)) if *cb == *bx => {
                        ct.push_str(text);
                        *cw += w;
                    }
                    _ => {
                        flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                        cur_text = Some((*bx, x, *w, text.clone()));
                    }
                }
                x += w;
            }
            A::Space { bx, w, text, .. } => {
                if trailing_space(k) && !pw[k] && !always[k] && last_always.is_none_or(|h| k > h) {
                    continue;
                }
                let gw = if k >= after_tab && justifies(&line[k]) && !trailing_space(k) { justify_gap } else { 0.0 };
                // A justified space (or a tab, whose width depends on where it is) is a piece of its own, so the
                // words after it are drawn where they are.
                if gw > 0.0 || *text == "        " {
                    flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                    cur_text = Some((*bx, x, w + gw, String::from(*text)));
                    flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                    x += w + gw;
                    continue;
                }
                match &mut cur_text {
                    Some((cb, _, cw, ct)) if *cb == *bx => {
                        ct.push_str(text);
                        *cw += w + gw;
                    }
                    _ => {
                        flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                        cur_text = Some((*bx, x, w + gw, String::from(*text)));
                    }
                }
                x += w + gw;
            }
            A::Start(..) | A::End(..) if reordered => flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container),
            A::Start(ib, ew) => {
                flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                let cut = cx.boxes[b].cuts.contains(&(*ib, true));
                let ml = if cut { 0.0 } else { cx.boxes[*ib].style.margin[3].map_or(0.0, |m| lp(m, x_end - x_start)) };
                spans.push((*ib, x + ml, !cut));
                x += ew;
            }
            A::End(ib, ew) => {
                flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                let cut = cx.boxes[b].cuts.contains(&(*ib, false));
                let mr = if cut { 0.0 } else { cx.boxes[*ib].style.margin[1].map_or(0.0, |m| lp(m, x_end - x_start)) };
                x += ew;
                if let Some(p) = spans.iter().rposition(|s| s.0 == *ib) {
                    let (sb, sx, first) = spans.remove(p);
                    pieces.push(span_piece(cx, sb, sx, x - mr - sx, baseline + shift_of(sb), first, !cut));
                }
            }
            A::Atomic(k2) => {
                flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
                let t = atomic_tops.iter().find(|t| t.0 == *k2).map_or(0.0, |t| t.1);
                let f = &mut cx.boxes[*k2].frame;
                f.content.x = x + f.margin.left + f.border.left + f.padding.left;
                f.content.y = baseline + t + f.margin.top + f.border.top + f.padding.top;
                x += f.margin_box().w;
                pieces.push(Piece::Atomic(*k2));
            }
            _ => {}
        }
    }
    flush_text(&mut cur_text, &mut pieces, &shift_of, &is_container);
    if reordered {
        if let Some(last) = after.last() {
            for &(ib, left, ew) in last {
                edge_x.push((ib, left, x));
                x += ew;
            }
        }
        if let Some(p) = post_x.last_mut() {
            *p = x;
        }
        for &ib in boxes_here.iter().rev() {
            let st = cx.boxes[ib].style.clone();
            let m = |side: usize| st.margin[side].map_or(0.0, |m| lp(m, x_end - x_start));
            let rw = inline_edges(&st, x_end - x_start).1;
            let runs = runs_of(&order, &owners, ib);
            for (r, &(p0, p1)) in runs.iter().enumerate() {
                let left_edge = (r == 0).then(|| edge_x.iter().find(|e| e.0 == ib && e.1)).flatten();
                let right_edge = (r + 1 == runs.len()).then(|| edge_x.iter().find(|e| e.0 == ib && !e.1)).flatten();
                let sx = left_edge.map_or(pre_x[p0], |e| e.2 + m(3));
                let ex = right_edge.map_or(post_x[p1], |e| e.2 + rw - m(1));
                let has_start = if st.rtl { right_edge.is_some() } else { left_edge.is_some() };
                let has_end = if st.rtl { left_edge.is_some() } else { right_edge.is_some() };
                pieces.push(span_piece(cx, ib, sx, ex - sx, baseline + shift_of(ib), has_start, has_end));
            }
        }
        spans.clear();
    }
    // Inline boxes still open at the line's end.
    for (sb, sx, first) in spans.into_iter().rev() {
        pieces.push(span_piece(cx, sb, sx, x - sx, baseline + shift_of(sb), first, false));
    }
    let rect = Rect { x: x_start, y, w: x_end - x_start, h: line_h };
    cx.boxes[b].lines.push(Line { rect, baseline, pieces });
    flow.y = y + line_h;
    start_shift
}

/// The runs of visual positions (first, last) whose items lie inside inline box `ib`.
fn runs_of(order: &[usize], owners: &[Vec<BoxId>], ib: BoxId) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut p = 0;
    while p < order.len() {
        if owners[order[p]].contains(&ib) {
            let s = p;
            while p + 1 < order.len() && owners[order[p + 1]].contains(&ib) {
                p += 1;
            }
            runs.push((s, p));
        }
        p += 1;
    }
    runs
}

/// The inline boxes already open when a line starts (opened on earlier lines, not closed yet), outermost first.
fn open_inline_boxes(cx: &Cx, b: BoxId, line: &[A]) -> Vec<BoxId> {
    // Walk the earlier lines' pieces: a span that is not `last` is still open.
    let mut open: Vec<BoxId> = Vec::new();
    if let Some(prev) = cx.boxes[b].lines.last() {
        // (A box cut in pieces by reordered text is open only if none of its pieces ends it.)
        for p in &prev.pieces {
            if let Piece::Span { bx, last: false, .. } = p
                && !open.contains(bx)
                && !prev.pieces.iter().any(|q| matches!(q, Piece::Span { bx: b2, last: true, .. } if b2 == bx))
            {
                open.push(*bx);
            }
        }
        // Spans were pushed innermost first at the line end: outermost first now.
        open.reverse();
    }
    let _ = line;
    open
}

fn span_piece(cx: &Cx, ib: BoxId, x: f32, w: f32, base: f32, first: bool, last: bool) -> Piece {
    let s = &cx.boxes[ib].style;
    let (a, d) = cx.fonts.metrics(s);
    let (p, bd) = edges(s, 0.0);
    let top = base - a - p.top - bd.top;
    let h = a + d + p.v() + bd.v();
    Piece::Span { bx: ib, x, w: w.max(0.0), top, h, first, last }
}

/// Min-content and max-content widths of inline content (for shrink-to-fit and tables).
pub(crate) fn inline_content_widths(cx: &mut Cx, b: BoxId, cb_w: f32) -> (f32, f32) {
    let items = core::mem::take(&mut cx.boxes[b].inlines);
    let atoms = atoms(cx, b, &items, cb_w);
    cx.boxes[b].inlines = items;
    for a in &atoms {
        if let A::Atomic(k) | A::Float(k) = a {
            let (mn, _) = super::intrinsic::margin_box_widths(cx, *k);
            let _ = mn;
        }
    }
    let indent = lp(cx.boxes[b].style.text_indent, 0.0);
    let mut min_w = 0.0f32;
    let mut max_w = 0.0f32;
    let mut line = indent;
    // The first line's indent is part of its first unbreakable piece.
    let mut lead = indent;
    let mut word = lead;
    let mut floats_w = 0.0f32;
    // Collapsible spaces at the end of a line are removed (CSS Text 3 §4.1.3): their width since the last content.
    let mut tail = 0.0f32;
    for a in &atoms {
        match a {
            A::Word { bx, text, w } => {
                let st = cx.boxes[*bx].style.clone();
                if (breaks_anywhere(&st) || st.overflow_wrap_min || st.word_break_word) && st.white_space.wraps() && text.chars().count() > 1 {
                    // A break opportunity between any two letters: the widest letter (the first one with what
                    // comes before it, the last one with what follows).
                    // (Letters break-all may not separate count as one piece.)
                    let chars: Vec<char> = text.chars().collect();
                    let mut cw: Vec<f32> = Vec::new();
                    let mut piece = String::new();
                    for (k, &c) in chars.iter().enumerate() {
                        if k > 0 && !letter_break_ok(&st, &chars, k) {
                            piece.push(c);
                            continue;
                        }
                        if !piece.is_empty() {
                            cw.push(cx.fonts.width(&piece, &st));
                        }
                        piece = String::from(c);
                    }
                    cw.push(cx.fonts.width(&piece, &st));
                    min_w = min_w.max(word + cw[0]);
                    for &c in cw.iter().take(cw.len().saturating_sub(1)).skip(1) {
                        min_w = min_w.max(c);
                    }
                    word = if cw.len() > 1 { cw[cw.len() - 1] } else { word + cw[0] };
                } else {
                    word += w;
                }
                line += w;
                tail = 0.0;
                lead = 0.0;
            }
            A::Space { w, breakable, collapsible, .. } => {
                tail = if *collapsible || hangs_always(cx, a) { tail + w } else { 0.0 };
                if *breakable {
                    min_w = min_w.max(word);
                    word = 0.0;
                } else {
                    word += w;
                }
                line += w;
            }
            A::Start(_, w) | A::End(_, w) => {
                word += w;
                line += w;
            }
            A::Atomic(k) => {
                let (mn, mx) = super::intrinsic::margin_box_widths(cx, *k);
                min_w = min_w.max(word).max(mn + lead);
                lead = 0.0;
                word = 0.0;
                line += mx;
                tail = 0.0;
            }
            A::Float(k) => {
                let (mn, mx) = super::intrinsic::margin_box_widths(cx, *k);
                min_w = min_w.max(mn);
                floats_w += mx;
            }
            A::Break(_) => {
                min_w = min_w.max(word - tail);
                lead = 0.0;
                word = 0.0;
                max_w = max_w.max(line - tail);
                line = 0.0;
                tail = 0.0;
            }
            A::Abs(_) => {}
        }
    }
    min_w = min_w.max(word - tail);
    max_w = (max_w.max(line - tail) + floats_w).max(min_w);
    (min_w, max_w)
}
