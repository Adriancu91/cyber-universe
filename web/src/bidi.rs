//! The Unicode Bidirectional Algorithm (UAX #9), written from the annex: the direction class of each character,
//! the embedding levels of a paragraph (rules X1–X10, W1–W7, N1–N2, I1–I2) and the visual order of a line (L2).
//! Simplifications: bracket pairs (N0) are not matched, and an isolate's text before and after it are not joined
//! into one run sequence.

use alloc::vec::Vec;

/// Bidirectional character types (UAX #9 Table 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    L,
    R,
    AL,
    EN,
    ES,
    ET,
    AN,
    CS,
    NSM,
    BN,
    B,
    S,
    WS,
    ON,
    LRE,
    LRO,
    RLE,
    RLO,
    PDF,
    LRI,
    RLI,
    FSI,
    PDI,
}

use Class::*;

/// The class of a character. The ranges cover the Latin, Hebrew, Arabic (and nearby) scripts, the digits, the
/// common punctuation and the formatting characters; any other letter is L.
pub fn class(c: char) -> Class {
    let u = c as u32;
    match u {
        0x30..=0x39 | 0xB2 | 0xB3 | 0xB9 | 0x6F0..=0x6F9 | 0x2070..=0x2079 | 0x2080..=0x2089 | 0xFF10..=0xFF19 => EN,
        0x2B | 0x2D | 0x207A | 0x207B | 0x208A | 0x208B | 0x2212 | 0xFB29 | 0xFE62 | 0xFE63 | 0xFF0B | 0xFF0D => ES,
        0x23..=0x25 | 0xA2..=0xA5 | 0xB0 | 0xB1 | 0x58F | 0x609 | 0x60A | 0x66A | 0x2030..=0x2034 | 0x20A0..=0x20CF | 0x212E | 0x2213 | 0xFE5F | 0xFE69 | 0xFE6A | 0xFF03..=0xFF05 | 0xFFE0 | 0xFFE1 | 0xFFE5 | 0xFFE6 => ET,
        0x2C | 0x2E | 0x2F | 0x3A | 0xA0 | 0x60C | 0x202F | 0x2044 | 0xFE50 | 0xFE52 | 0xFE55 | 0xFF0C | 0xFF0E | 0xFF0F | 0xFF1A => CS,
        0x600..=0x605 | 0x660..=0x669 | 0x66B | 0x66C | 0x6DD | 0x890 | 0x891 | 0x8E2 | 0x10D30..=0x10D39 | 0x10E60..=0x10E7E => AN,
        0x0A | 0x0D | 0x1C..=0x1E | 0x85 | 0x2029 => B,
        0x09 | 0x0B | 0x1F => S,
        0x0C | 0x20 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x205F | 0x3000 => WS,
        0x200E => L,
        0x200F => R,
        0x61C => AL,
        0x202A => LRE,
        0x202B => RLE,
        0x202C => PDF,
        0x202D => LRO,
        0x202E => RLO,
        0x2066 => LRI,
        0x2067 => RLI,
        0x2068 => FSI,
        0x2069 => PDI,
        0x00..=0x08 | 0x0E..=0x1B | 0x7F..=0x84 | 0x86..=0x9F | 0xAD | 0x180E | 0x200B..=0x200D | 0x2060..=0x2065 | 0xFEFF => BN,
        // Combining marks: of Latin text, then the Hebrew points and the Arabic vowel marks.
        0x300..=0x36F | 0x483..=0x489 | 0x591..=0x5BD | 0x5BF | 0x5C1 | 0x5C2 | 0x5C4 | 0x5C5 | 0x5C7 | 0x610..=0x61A | 0x64B..=0x65F | 0x670 | 0x6D6..=0x6DC | 0x6DF..=0x6E4 | 0x6E7 | 0x6E8 | 0x6EA..=0x6ED | 0x711 | 0x730..=0x74A | 0x7A6..=0x7B0 | 0x7EB..=0x7F3 | 0x816..=0x82D | 0x859..=0x85B | 0x898..=0x89F | 0x8CA..=0x8E1 | 0x8E3..=0x903 | 0x20D0..=0x20F0 | 0xFB1E | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F => NSM,
        // Hebrew, NKo, Samaritan, Mandaic and the Hebrew presentation forms; the old right-to-left scripts.
        0x590..=0x5FF | 0x7C0..=0x7FF | 0x800..=0x85F | 0xFB1D..=0xFB4F | 0x10800..=0x10CFF | 0x10D40..=0x10EBF | 0x10F00..=0x10F2F | 0x10F70..=0x10FFF | 0x1E800..=0x1EC6F | 0x1ED00..=0x1EDFF => R,
        // Arabic, Syriac, Thaana and their presentation forms.
        0x600..=0x6FF | 0x700..=0x74F | 0x750..=0x77F | 0x780..=0x7BF | 0x860..=0x8FF | 0xFB50..=0xFDCF | 0xFDF0..=0xFDFF | 0xFE70..=0xFEFF | 0x10D00..=0x10D3F | 0x10EC0..=0x10EFF | 0x10F30..=0x10F6F | 0x1EC70..=0x1ECFF | 0x1EE00..=0x1EEFF => AL,
        _ if c.is_alphabetic() => L,
        0x21..=0x7E | 0xA1..=0xBF | 0xD7 | 0xF7 | 0x2010..=0x2027 | 0x2035..=0x2043 | 0x2045..=0x205E | 0x2190..=0x2BFF | 0x3001..=0x3003 | 0x3008..=0x3011 | 0xFE30..=0xFE4F | 0xFFFC | 0xFFFD => ON,
        _ if c.is_numeric() => L,
        _ => ON,
    }
}

/// Whether a text's first strong character (outside isolates, HTML's "auto" direction / P2–P3) is right to left;
/// None without one.
pub fn first_strong(text: &str) -> Option<bool> {
    let mut depth = 0u32;
    for c in text.chars() {
        match class(c) {
            LRI | RLI | FSI => depth += 1,
            PDI => depth = depth.saturating_sub(1),
            L if depth == 0 => return Some(false),
            R | AL if depth == 0 => return Some(true),
            _ => {}
        }
    }
    None
}

/// The mirror image of a paired punctuation character (L4), for right-to-left text.
pub fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        '⁅' => '⁆',
        '⁆' => '⁅',
        '≤' => '≥',
        '≥' => '≤',
        _ => c,
    }
}

const MAX_DEPTH: u8 = 125;

#[derive(Clone, Copy)]
struct Entry {
    level: u8,
    over: Option<Class>,
    isolate: bool,
}

fn is_isolate_open(c: Class) -> bool {
    matches!(c, LRI | RLI | FSI)
}

/// Whether the text after an FSI at `i`, up to its PDI, starts with a right-to-left strong character.
fn fsi_rtl(cls: &[Class], i: usize) -> bool {
    let mut depth = 0u32;
    for &c in &cls[i + 1..] {
        match c {
            LRI | RLI | FSI => depth += 1,
            PDI if depth == 0 => return false,
            PDI => depth -= 1,
            L if depth == 0 => return false,
            R | AL if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// The embedding levels of a paragraph of characters of the given classes, at paragraph level `base` (0 or 1).
pub fn levels(cls: &[Class], base: u8) -> Vec<u8> {
    let n = cls.len();
    let mut lv = alloc::vec![base; n];
    let mut t: Vec<Class> = cls.to_vec();
    // X1–X8: explicit levels and directions.
    let mut stack = alloc::vec![Entry { level: base, over: None, isolate: false }];
    let (mut over_iso, mut over_emb, mut valid_iso) = (0u32, 0u32, 0u32);
    let mut removed = alloc::vec![false; n];
    for i in 0..n {
        let top = *stack.last().unwrap_or(&Entry { level: base, over: None, isolate: false });
        let c = cls[i];
        match c {
            RLE | LRE | RLO | LRO => {
                let rtl = matches!(c, RLE | RLO);
                let next = if rtl { (top.level + 1) | 1 } else { (top.level + 2) & !1 };
                if next <= MAX_DEPTH && over_iso == 0 && over_emb == 0 {
                    let over = match c {
                        RLO => Some(R),
                        LRO => Some(L),
                        _ => None,
                    };
                    stack.push(Entry { level: next, over, isolate: false });
                } else if over_iso == 0 {
                    over_emb += 1;
                }
                lv[i] = top.level;
                removed[i] = true;
            }
            RLI | LRI | FSI => {
                lv[i] = top.level;
                if let Some(o) = top.over {
                    t[i] = o;
                }
                let rtl = c == RLI || (c == FSI && fsi_rtl(cls, i));
                let next = if rtl { (top.level + 1) | 1 } else { (top.level + 2) & !1 };
                if next <= MAX_DEPTH && over_iso == 0 && over_emb == 0 {
                    valid_iso += 1;
                    stack.push(Entry { level: next, over: None, isolate: true });
                } else {
                    over_iso += 1;
                }
            }
            PDI => {
                if over_iso > 0 {
                    over_iso -= 1;
                } else if valid_iso > 0 {
                    over_emb = 0;
                    while stack.last().is_some_and(|e| !e.isolate) && stack.len() > 1 {
                        stack.pop();
                    }
                    if stack.len() > 1 {
                        stack.pop();
                    }
                    valid_iso -= 1;
                }
                let top = stack.last().copied().unwrap_or(top);
                lv[i] = top.level;
                if let Some(o) = top.over {
                    t[i] = o;
                }
            }
            PDF => {
                if over_iso > 0 {
                } else if over_emb > 0 {
                    over_emb -= 1;
                } else if !top.isolate && stack.len() >= 2 {
                    stack.pop();
                }
                lv[i] = top.level;
                removed[i] = true;
            }
            B => lv[i] = base,
            BN => {
                lv[i] = top.level;
                removed[i] = true;
            }
            _ => {
                lv[i] = top.level;
                if let Some(o) = top.over {
                    t[i] = o;
                }
            }
        }
    }
    // X10: runs of one level (the characters X9 removes left out), each resolved on its own.
    let kept: Vec<usize> = (0..n).filter(|&i| !removed[i]).collect();
    let mut s = 0;
    while s < kept.len() {
        let level = lv[kept[s]];
        let mut e = s;
        while e + 1 < kept.len() && lv[kept[e + 1]] == level {
            e += 1;
        }
        let idx = &kept[s..=e];
        let before = if s > 0 { lv[kept[s - 1]] } else { base };
        let after = if e + 1 < kept.len() { lv[kept[e + 1]] } else { base };
        // (An isolate initiator closing the run without its PDI here looks at the paragraph level.)
        let after = if is_isolate_open(cls[kept[e]]) { base } else { after };
        let dir = |l: u8| if l % 2 == 1 { R } else { L };
        let sos = dir(level.max(before));
        let eos = dir(level.max(after));
        resolve_run(&mut t, idx, level, sos, eos);
        for &i in idx {
            // I1–I2.
            let l = lv[i];
            lv[i] = match (l % 2, t[i]) {
                (0, R) => l + 1,
                (0, AN | EN) => l + 2,
                (1, L | EN | AN) => l + 1,
                _ => l,
            };
        }
        s = e + 1;
    }
    // Removed characters take the level of the one before them (or the paragraph's).
    let mut prev = base;
    for i in 0..n {
        if removed[i] {
            lv[i] = prev;
        } else {
            prev = lv[i];
        }
    }
    lv
}

/// W1–W7 and N1–N2 over one level run (indices into `t`), from its start / end types.
fn resolve_run(t: &mut [Class], idx: &[usize], level: u8, sos: Class, eos: Class) {
    let neutral = |c: Class| matches!(c, B | S | WS | ON | LRI | RLI | FSI | PDI);
    // W1.
    let mut prev = sos;
    for &i in idx {
        if t[i] == NSM {
            t[i] = if matches!(prev, LRI | RLI | FSI | PDI) { ON } else { prev };
        }
        prev = t[i];
    }
    // W2 + W3.
    let mut strong = sos;
    for &i in idx {
        match t[i] {
            L | R | AL => strong = t[i],
            EN if strong == AL => t[i] = AN,
            _ => {}
        }
    }
    for &i in idx {
        if t[i] == AL {
            t[i] = R;
        }
    }
    // W4.
    for k in 1..idx.len().saturating_sub(1) {
        let (a, m, z) = (t[idx[k - 1]], t[idx[k]], t[idx[k + 1]]);
        if m == ES && a == EN && z == EN {
            t[idx[k]] = EN;
        } else if m == CS && a == z && matches!(a, EN | AN) {
            t[idx[k]] = a;
        }
    }
    // W5: ETs next to an EN become EN.
    let mut k = 0;
    while k < idx.len() {
        if t[idx[k]] == ET {
            let s = k;
            while k < idx.len() && t[idx[k]] == ET {
                k += 1;
            }
            let near_en = (s > 0 && t[idx[s - 1]] == EN) || (k < idx.len() && t[idx[k]] == EN);
            if near_en {
                for &i in &idx[s..k] {
                    t[i] = EN;
                }
            }
        } else {
            k += 1;
        }
    }
    // W6.
    for &i in idx {
        if matches!(t[i], ES | ET | CS) {
            t[i] = ON;
        }
    }
    // W7.
    let mut strong = sos;
    for &i in idx {
        match t[i] {
            L | R => strong = t[i],
            EN if strong == L => t[i] = L,
            _ => {}
        }
    }
    // N1–N2: neutrals between two strong types of one direction (numbers count as R) take it, others the
    // embedding direction.
    let as_strong = |c: Class| match c {
        L => Some(L),
        R | EN | AN => Some(R),
        _ => None,
    };
    let emb = if level % 2 == 1 { R } else { L };
    let mut k = 0;
    while k < idx.len() {
        if neutral(t[idx[k]]) {
            let s = k;
            while k < idx.len() && neutral(t[idx[k]]) {
                k += 1;
            }
            let before = if s == 0 { Some(sos) } else { as_strong(t[idx[s - 1]]) };
            let after = if k == idx.len() { Some(eos) } else { as_strong(t[idx[k]]) };
            let to = match (before, after) {
                (Some(a), Some(b)) if a == b => a,
                _ => emb,
            };
            for &i in &idx[s..k] {
                t[i] = to;
            }
        } else {
            k += 1;
        }
    }
}

/// The visual order of a line's items from their levels (L2): from the highest level down to the lowest odd
/// one, every run at that level or above is reversed. Returns the logical indices left to right.
pub fn visual_order(lv: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..lv.len()).collect();
    let (Some(&hi), Some(lo)) = (lv.iter().max(), lv.iter().filter(|l| *l % 2 == 1).min().copied()) else {
        return order;
    };
    let mut level = hi;
    while level >= lo && level > 0 {
        let mut k = 0;
        while k < order.len() {
            if lv[order[k]] >= level {
                let s = k;
                while k < order.len() && lv[order[k]] >= level {
                    k += 1;
                }
                order[s..k].reverse();
            } else {
                k += 1;
            }
        }
        level -= 1;
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lv(s: &str, base: u8) -> Vec<u8> {
        let c: Vec<Class> = s.chars().map(class).collect();
        levels(&c, base)
    }

    #[test]
    fn hebrew_in_latin_text() {
        // "ab אב 12": the Hebrew letters and the space after them at 1; the digits follow Hebrew, so they stay
        // numbers (W7) and go to level 2.
        assert_eq!(lv("ab \u{5d0}\u{5d1} 12", 0), alloc::vec![0, 0, 0, 1, 1, 1, 2, 2]);
    }

    #[test]
    fn override_and_order() {
        let l = lv("\u{202e}abc\u{202c}", 0);
        assert_eq!(&l[1..4], &[1, 1, 1]);
        assert_eq!(visual_order(&[0, 1, 1, 0]), alloc::vec![0, 2, 1, 3]);
        assert_eq!(visual_order(&[1, 2, 2, 1]), alloc::vec![3, 1, 2, 0]);
    }
}
