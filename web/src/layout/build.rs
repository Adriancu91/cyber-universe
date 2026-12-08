//! The box tree (CSS 2.1 §9.2, §17.2.1): every element produces boxes after its `display`; inline content next to
//! blocks is wrapped in anonymous blocks, an inline element holding a block is split around it, a table gets
//! its missing rows and cells; list items get their markers; ::before / ::after their generated text.

use super::{Fonts, Inline, Kind, LBox, Layout, Resources};
use crate::css::props::ContentItem;
use crate::style::{ComputedStyle, Display, Float, Position, Styles};
use crate::dom::{Document, NodeData, NodeId, Ns};
use alloc::{format, rc::Rc, string::String, vec, vec::Vec};

enum Entry {
    Block(super::BoxId),
    Inl(Inline),
}

struct B<'a> {
    doc: &'a Document,
    st: &'a Styles,
    res: &'a dyn Resources,
    boxes: Vec<LBox>,
    of_node: Vec<Vec<super::BoxId>>,
    /// The list-item counters of the lists we are in: (current value, a list item's default increment).
    lists: Vec<(i32, i32)>,
    quote_depth: usize,
    /// Boxes whose first line already has its ::first-letter (an inner one wins over an outer one).
    lettered: alloc::collections::BTreeSet<super::BoxId>,
    /// CSS counters in scope (CSS 2.1 §12.4.1): per name, the nested instances, innermost last, each with the
    /// element whose children's end closes its scope.
    counters: alloc::collections::BTreeMap<String, Vec<(i32, NodeId)>>,
    /// A run-in waiting for the block it runs into: (that block, the run-in).
    run_in: Option<(NodeId, NodeId)>,
}

/// What looking for the first letter in a box found.
enum Letter {
    Done,
    /// Something that ends the search (an image, a line break, a table...).
    Stop,
    /// Nothing yet (empty, or only white space): look further.
    Empty,
}

/// The ::first-letter part at the start of `t` (after its white space): (start, end) byte offsets, or None when
/// there is no letter. Punctuation before and after the letter is included (CSS 2.1 §5.12.2), with the marks that
/// combine with it.
fn first_letter_span(t: &str) -> Option<(usize, usize)> {
    let start = t.len() - t.trim_start_matches([' ', '\t', '\n', '\r', '\x0C']).len();
    let mut it = t[start..].char_indices().map(|(i, c)| (i + start, c)).peekable();
    // Leading punctuation, then one letter (or digit, or any other character that is not punctuation or space).
    let mut end;
    loop {
        let (i, c) = it.next()?;
        end = i + c.len_utf8();
        if c.is_whitespace() {
            return None;
        }
        if !super::punct::is_punct(c) {
            break;
        }
    }
    // Combining marks and the punctuation that follows.
    while let Some(&(i, c)) = it.peek() {
        let mark = matches!(c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F);
        if !mark && !super::punct::is_punct(c) {
            break;
        }
        end = i + c.len_utf8();
        it.next();
    }
    Some((start, end))
}

pub fn build(doc: &Document, st: &Styles, _fonts: &dyn Fonts, res: &dyn Resources, viewport: (f32, f32)) -> Layout {
    let mut b = B { doc, st, res, boxes: Vec::new(), of_node: vec![Vec::new(); doc.nodes.len()], lists: Vec::new(), quote_depth: 0, lettered: Default::default(), counters: Default::default(), run_in: None };
    let root_el = doc.children(Document::ROOT).iter().copied().find(|&n| doc.element(n).is_some());
    let mut root = None;
    if let Some(r) = root_el
        && let Some(s) = st.get(r)
        && s.display != Display::None
    {
        b.counter_ops(&s.clone(), Document::ROOT);
        root = Some(b.block_level(r, s.clone()));
    }
    Layout { boxes: b.boxes, root, viewport, height: 0.0, width: 0.0, of_node: b.of_node, quirks: doc.quirks == crate::dom::Quirks::Full }
}

/// An element drawn as a picture rather than from its content. An `object` is one only when its resource (an image)
/// is loaded; otherwise its content is shown instead (HTML §4.8.7).
fn is_replaced(doc: &Document, res: &dyn Resources, n: NodeId) -> bool {
    let Some(e) = doc.element(n) else { return false };
    if e.ns == Ns::Html && e.name == "object" {
        return res.image_size(n).is_some();
    }
    if e.ns == Ns::Svg && e.name == "svg" {
        return true;
    }
    e.ns == Ns::Html
        && match e.name.as_str() {
            "img" | "video" | "iframe" | "canvas" | "embed" | "object" | "select" | "meter" | "progress" => true,
            "input" => !e.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")),
            _ => false,
        }
}

fn whitespace_only(s: &str) -> bool {
    s.bytes().all(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C'))
}

/// A list marker's text for an ordinal and a list-style-type.
pub fn marker_text(kind: &str, n: i32) -> String {
    match kind {
        "none" => String::new(),
        "disc" | "circle" | "square" | "disclosure-open" | "disclosure-closed" => format!("{} ", counter_text(kind, n)),
        _ => format!("{}. ", counter_text(kind, n)),
    }
}

/// A counter's value written in a counter style (CSS Counter Styles 3: the predefined ones we know; others are
/// decimal).
pub fn counter_text(kind: &str, n: i32) -> String {
    let alpha = |n: i32, upper: bool| -> String {
        if n <= 0 {
            return format!("{}", n);
        }
        let mut v = Vec::new();
        let mut k = n;
        while k > 0 {
            k -= 1;
            v.push((if upper { b'A' } else { b'a' } + (k % 26) as u8) as char);
            k /= 26;
        }
        v.iter().rev().collect()
    };
    let roman = |n: i32, upper: bool| -> String {
        if !(1..4000).contains(&n) {
            return format!("{}", n);
        }
        let table = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
        let mut s = String::new();
        let mut k = n;
        for (v, t) in table {
            while k >= v {
                s.push_str(t);
                k -= v;
            }
        }
        if upper { s.to_ascii_uppercase() } else { s }
    };
    match kind {
        "none" => String::new(),
        "disc" => "\u{2022}".into(),
        "circle" => "\u{25E6}".into(),
        "square" => "\u{25AA}".into(),
        "disclosure-open" => "\u{25BE}".into(),
        "disclosure-closed" => "\u{25B8}".into(),
        "decimal-leading-zero" if (0..10).contains(&n) => format!("0{}", n),
        "decimal-leading-zero" if (-9..0).contains(&n) => format!("-0{}", -n),
        "lower-roman" => roman(n, false),
        "upper-roman" => roman(n, true),
        "lower-alpha" | "lower-latin" => alpha(n, false),
        "upper-alpha" | "upper-latin" => alpha(n, true),
        "lower-greek" => {
            let g = "αβγδεζηθικλμνξοπρστυφχψω";
            let c: Vec<char> = g.chars().collect();
            if n >= 1 && (n as usize) <= c.len() { format!("{}", c[n as usize - 1]) } else { format!("{}", n) }
        }
        // Additive systems: one letter per decimal digit, from the largest (CSS Counter Styles 3 §6.1).
        "armenian" | "upper-armenian" | "lower-armenian" | "georgian" => {
            let max = if kind == "georgian" { 19999 } else { 9999 };
            if !(1..=max).contains(&n) {
                return format!("{}", n);
            }
            let letter = |v: i32, pos: u32| -> char {
                let i = (pos * 9 + v as u32 - 1) as usize;
                match kind {
                    "georgian" => "აბგდევზჱთიკლმნჲოპჟრსტჳფქღყშჩცძწჭხჴჯჰჵ".chars().nth(i).unwrap_or('?'),
                    "lower-armenian" => char::from_u32(0x561 + i as u32).unwrap_or('?'),
                    _ => char::from_u32(0x531 + i as u32).unwrap_or('?'),
                }
            };
            let mut out = String::new();
            if n >= 10000 {
                out.push('ჵ');
            }
            let mut pos = 4;
            while pos > 0 {
                pos -= 1;
                let d = (n / 10i32.pow(pos)) % 10;
                if d > 0 {
                    out.push(letter(d, pos));
                }
            }
            out
        }
        _ => format!("{}", n),
    }
}

impl<'a> B<'a> {
    fn new_box(&mut self, kind: Kind, node: Option<NodeId>, style: Rc<ComputedStyle>) -> super::BoxId {
        self.boxes.push(LBox::new(kind, node, style));
        let id = self.boxes.len() - 1;
        if let Some(n) = node {
            self.of_node[n].push(id);
        }
        id
    }

    fn style(&self, n: NodeId) -> Option<Rc<ComputedStyle>> {
        self.st.get(n).cloned()
    }

    /// A block-level (or out-of-flow, or atomic inline) box for element `n`.
    fn block_level(&mut self, n: NodeId, s: Rc<ComputedStyle>) -> super::BoxId {
        if is_replaced(self.doc, self.res, n) {
            return self.replaced(n, s);
        }
        match s.display {
            Display::Table | Display::InlineTable => self.table(n, s),
            _ => {
                let kind = if s.display.is_inline_level() && !s.is_out_of_flow() { Kind::InlineBlock } else { Kind::Block };
                // A run-in's clearance goes with it into the block it runs into.
                let s = self.run_in_clear(n, s);
                let bx = self.new_box(kind, Some(n), s.clone());
                self.container(n, bx);
                bx
            }
        }
    }

    /// `s` with the clearance of a run-in that runs into `n`.
    // (Kept out of the recursive tree walk: a whole style on its frame would cost every level of nesting.)
    #[inline(never)]
    fn run_in_clear(&self, n: NodeId, s: Rc<ComputedStyle>) -> Rc<ComputedStyle> {
        if let Some((t, r)) = self.run_in
            && t == n
            && let Some(rs) = self.style(r)
            && rs.clear != crate::style::Clear::None
            && s.clear == crate::style::Clear::None
        {
            let mut c = (*s).clone();
            c.clear = rs.clear;
            return Rc::new(c);
        }
        s
    }

    #[inline(never)]
    fn replaced(&mut self, n: NodeId, s: Rc<ComputedStyle>) -> super::BoxId {
        let bx = self.new_box(Kind::Replaced, Some(n), s.clone());
        let e = self.doc.element(n).unwrap();
        let fs = s.font_size;
        let attr_n = |a: &str| e.attr(a).and_then(|v| v.trim().parse::<f32>().ok());
        let size = match e.name.as_str() {
            "img" => self.res.image_size(n),
            "svg" if e.ns == Ns::Svg => {
                let svg = crate::svg::Svg::from_dom(self.doc, n, Some(self.st));
                let size = svg.default_size();
                self.boxes[bx].no_ratio = svg.natural().2.is_none();
                self.boxes[bx].fills = matches!(svg.natural(), (None, None, Some(_)));
                self.boxes[bx].svg = Some(Rc::new(svg));
                Some(size)
            }
            // A canvas is its bitmap: width and height attributes (non-negative integers), 300 × 150 by default.
            "canvas" => {
                let dim = |a: &str, d: f32| e.attr(a).and_then(|v| v.trim().parse::<u32>().ok()).map_or(d, |v| v as f32);
                Some((dim("width", 300.0), dim("height", 150.0)))
            }
            // An embedded image is drawn as one.
            "embed" | "object" if self.res.image_size(n).is_some() => self.res.image_size(n),
            // The default object size: no ratio of its own (CSS Images 3 §4.1).
            "video" | "iframe" | "embed" | "object" | "svg" => {
                self.boxes[bx].no_ratio = true;
                Some((300.0, 150.0))
            }
            "textarea" => Some((attr_n("cols").unwrap_or(20.0) * fs * 0.55, attr_n("rows").unwrap_or(2.0) * s.line_height_px())),
            "select" => {
                let longest = self.select_text(n).chars().count().max(4) as f32;
                Some((longest * fs * 0.55 + fs * 1.2, s.line_height_px()))
            }
            "meter" | "progress" => Some((fs * 5.0, fs)),
            "input" => {
                let t = e.attr("type").unwrap_or("text").to_ascii_lowercase();
                match t.as_str() {
                    // (13 × 13 with the 1 px border of the UA sheet)
                    "checkbox" | "radio" => Some((11.0, 11.0)),
                    "submit" | "reset" | "button" => {
                        let label = e.attr("value").map(String::from).unwrap_or_else(|| if t == "reset" { "Reset".into() } else if t == "submit" { "Submit".into() } else { String::new() });
                        Some((label.chars().count() as f32 * fs * 0.55, s.line_height_px()))
                    }
                    "image" => self.res.image_size(n),
                    "range" => Some((129.0, 16.0)),
                    "color" => Some((50.0, 27.0)),
                    "file" => Some((fs * 18.0, s.line_height_px())),
                    _ => Some((attr_n("size").unwrap_or(20.0) * fs * 0.55, s.line_height_px())),
                }
            }
            _ => None,
        };
        // Form controls have a natural size but no natural ratio (CSS Images 3 §4.1).
        let image_input = e.name == "input" && e.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("image"));
        if matches!(e.name.as_str(), "input" | "textarea" | "select" | "meter" | "progress") && !image_input {
            self.boxes[bx].no_ratio = true;
        }
        self.boxes[bx].intrinsic = size;
        bx
    }

    fn select_text(&self, n: NodeId) -> String {
        let mut best = String::new();
        let mut stack = vec![n];
        while let Some(k) = stack.pop() {
            if self.doc.is_html(k, &["option"]) {
                let t = self.doc.text_content(k);
                if t.chars().count() > best.chars().count() {
                    best = t;
                }
                continue;
            }
            stack.extend(self.doc.children(k).iter().copied());
        }
        best
    }

    /// Fills a block container's children (blocks) or inline items.
    fn container(&mut self, n: NodeId, bx: super::BoxId) {
        let s = self.boxes[bx].style.clone();
        // Lists: a new list-item counter scope.
        let list = self.doc.is_html(n, &["ol", "ul", "menu", "dir"]);
        if list {
            let e = self.doc.element(n).unwrap();
            let reversed = e.name == "ol" && e.attr("reversed").is_some();
            let start = e.attr("start").and_then(|v| v.trim().parse::<i32>().ok());
            let cur = match (start, reversed) {
                (Some(v), false) => v - 1,
                (Some(v), true) => v + 1,
                (None, false) => 0,
                (None, true) => self.reversed_start(n),
            };
            self.lists.push((cur, if reversed { -1 } else { 1 }));
        }
        let inside = if s.display == Display::ListItem { self.list_marker(n, bx) } else { None };
        let mut entries = Vec::new();
        let mut open = Vec::new();
        self.children_of(n, bx, &mut entries, &mut open);
        if list {
            self.lists.pop();
        }
        self.container_finish(n, bx, s, entries, inside);
    }

    /// The rest of `container`, once the children are built: inline items, or blocks with anonymous blocks around
    /// the runs of inline items.
    // (Out of the recursive tree walk, which then keeps small frames: programs have a 64 KiB stack.)
    #[inline(never)]
    fn container_finish(&mut self, n: NodeId, bx: super::BoxId, s: Rc<ComputedStyle>, entries: Vec<Entry>, inside: Option<[Inline; 3]>) {
        let has_blocks = entries.iter().any(|e| matches!(e, Entry::Block(_)));
        // A flex or grid container's children are its items: every run of text becomes an anonymous item (CSS Flexbox 1
        // §4, CSS Grid 1 §6), and its absolutely positioned children stay its own children.
        let flex = matches!(s.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid);
        if !has_blocks && !flex {
            self.boxes[bx].inlines = entries.into_iter().map(|e| if let Entry::Inl(i) = e { i } else { unreachable!() }).collect();
            self.first_letter_of(n, bx);
            if let Some(items) = inside {
                self.boxes[bx].inlines.splice(0..0, items);
            }
            self.first_line_of(n, bx);
            return;
        }
        // The edges a block inside inline boxes adds: an End followed by a Start of the same box later on.
        let mut cut_at: Vec<Option<bool>> = alloc::vec![None; entries.len()];
        for (k, e) in entries.iter().enumerate() {
            if let Entry::Inl(Inline::End(ib)) = e
                && let Some(j) = entries[k + 1..].iter().position(|e| matches!(e, Entry::Inl(Inline::Start(i)) if i == ib))
            {
                cut_at[k] = Some(false);
                cut_at[k + 1 + j] = Some(true);
            }
        }
        // Wrap each run of inline items in an anonymous block (dropping runs of collapsible white space only).
        let mut run: Vec<Inline> = Vec::new();
        let mut run_cuts: Vec<(super::BoxId, bool)> = Vec::new();
        let mut kids = Vec::new();
        let flush = |me: &mut Self, run: &mut Vec<Inline>, cuts: &mut Vec<(super::BoxId, bool)>, kids: &mut Vec<super::BoxId>| {
            let cuts = core::mem::take(cuts);
            if run.is_empty() {
                return;
            }
            let meaningful = run.iter().any(|i| match i {
                Inline::Text(b, t) => !whitespace_only(t) || !me.boxes[*b].style.white_space.collapses_spaces(),
                Inline::Start(_) | Inline::End(_) => false,
                _ => true,
            });
            if meaningful {
                let anon = me.new_box(Kind::AnonBlock, None, anon_style(&s, Display::Block));
                me.boxes[anon].inlines = core::mem::take(run);
                me.boxes[anon].cuts = cuts;
                kids.push(anon);
            }
            run.clear();
        };
        for (e, cut) in entries.into_iter().zip(cut_at) {
            match e {
                Entry::Inl(Inline::Abs(b)) if flex => {
                    flush(self, &mut run, &mut run_cuts, &mut kids);
                    kids.push(b);
                }
                Entry::Inl(i) => {
                    if let (Some(start), Inline::Start(ib) | Inline::End(ib)) = (cut, &i) {
                        run_cuts.push((*ib, start));
                    }
                    run.push(i)
                }
                Entry::Block(b) => {
                    flush(self, &mut run, &mut run_cuts, &mut kids);
                    kids.push(b);
                }
            }
        }
        flush(self, &mut run, &mut run_cuts, &mut kids);
        self.boxes[bx].children = kids;
        if !flex {
            self.first_letter_of(n, bx);
        }
        if let Some(items) = inside {
            // On the first line, or on a line of its own before a first block.
            match self.boxes[bx].children.first().copied() {
                Some(c) if self.boxes[c].kind == Kind::AnonBlock => drop(self.boxes[c].inlines.splice(0..0, items)),
                _ => {
                    let anon = self.new_box(Kind::AnonBlock, None, anon_style(&s, Display::Block));
                    self.boxes[anon].inlines = items.to_vec();
                    self.boxes[bx].children.insert(0, anon);
                }
            }
        }
        self.first_line_of(n, bx);
    }

    /// Gives element `n`'s ::first-line style, if it has one, to the box holding its first line: `bx` itself, or
    /// its first in-flow block child, down (CSS 2.1 §5.12.1). An inner element's own ::first-line comes first.
    fn first_line_of(&mut self, n: NodeId, bx: super::BoxId) {
        let Some(fl) = self.st.first_line(n).cloned() else { return };
        let owner = self.boxes[bx].style.clone();
        let mut b = bx;
        loop {
            // Only block containers have a first formatted line (not flex or grid containers).
            let d = self.boxes[b].style.display;
            if self.boxes[b].first_line.is_some() || matches!(d, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid) {
                return;
            }
            if !self.boxes[b].inlines.is_empty() || self.boxes[b].children.is_empty() {
                break;
            }
            let next = self.boxes[b].children.iter().copied().find(|&c| {
                let cs = &self.boxes[c].style;
                !cs.is_out_of_flow() && cs.float == crate::style::Float::None
            });
            match next {
                Some(c) if matches!(self.boxes[c].kind, Kind::Block | Kind::AnonBlock) => b = c,
                _ => return,
            }
        }
        self.boxes[b].first_line = Some((fl, owner));
    }

    /// Applies element `n`'s ::first-letter style, if it has one, to the first letter of its box `bx`.
    fn first_letter_of(&mut self, n: NodeId, bx: super::BoxId) {
        let Some(fl) = self.st.first_letter(n).cloned() else { return };
        if self.lettered.contains(&bx) {
            return;
        }
        if let Letter::Done = self.put_letter(bx, &fl) {
            self.lettered.insert(bx);
        }
    }

    /// Looks for the first letter of box `bx`'s first line and wraps it in a box styled `fl`.
    fn put_letter(&mut self, bx: super::BoxId, fl: &Rc<ComputedStyle>) -> Letter {
        if self.lettered.contains(&bx) {
            return Letter::Stop;
        }
        if !self.boxes[bx].inlines.is_empty() {
            let r = self.letter_in_inlines(bx, fl);
            if let Letter::Done = r {
                self.lettered.insert(bx);
            }
            return r;
        }
        let kids = self.boxes[bx].children.clone();
        for k in kids {
            let ks = &self.boxes[k].style;
            if ks.is_out_of_flow() {
                continue;
            }
            if !matches!(self.boxes[k].kind, Kind::Block | Kind::AnonBlock) || matches!(ks.display, Display::Flex | Display::Grid) {
                return Letter::Stop;
            }
            match self.put_letter(k, fl) {
                Letter::Empty => continue,
                r => return r,
            }
        }
        Letter::Empty
    }

    fn letter_in_inlines(&mut self, bx: super::BoxId, fl: &Rc<ComputedStyle>) -> Letter {
        let mut i = 0;
        while i < self.boxes[bx].inlines.len() {
            match &self.boxes[bx].inlines[i] {
                Inline::Start(_) | Inline::End(_) | Inline::Float(_) | Inline::Abs(_) => {}
                Inline::Atomic(_) | Inline::Break(_) => return Letter::Stop,
                Inline::Text(owner, t) => {
                    let owner = *owner;
                    if whitespace_only(t) {
                        i += 1;
                        continue;
                    }
                    let Some((a, e)) = first_letter_span(t) else { return Letter::Stop };
                    let t = t.clone();
                    let mut put = Vec::new();
                    if a > 0 {
                        put.push(Inline::Text(owner, String::from(&t[..a])));
                    }
                    let letter = String::from(&t[a..e]);
                    if fl.float != Float::None {
                        let b = self.new_box(Kind::Block, None, fl.clone());
                        self.boxes[b].inlines = vec![Inline::Text(b, letter)];
                        put.push(Inline::Float(b));
                    } else {
                        let ib = self.new_box(Kind::InlineBox, None, fl.clone());
                        put.extend([Inline::Start(ib), Inline::Text(ib, letter), Inline::End(ib)]);
                    }
                    if e < t.len() {
                        put.push(Inline::Text(owner, String::from(&t[e..])));
                    }
                    self.boxes[bx].inlines.splice(i..=i, put);
                    return Letter::Done;
                }
            }
            i += 1;
        }
        Letter::Empty
    }

    /// What element `n` (style `s`) does to the list-item counter of its list: its `counter-increment` (a list
    /// item's default: 1, or -1 in a reversed list), then its `value` or `counter-set`. Returns the value after.
    fn list_value(&mut self, n: Option<NodeId>, s: &ComputedStyle) -> i32 {
        let (inc, set) = self.list_ops(n, s, self.lists.last().map_or(1, |l| l.1));
        match self.lists.last_mut() {
            Some((cur, _)) => {
                *cur = set.unwrap_or(cur.wrapping_add(inc));
                *cur
            }
            None => set.unwrap_or(1),
        }
    }

    /// Element `n`'s (or a pseudo-element's, None) increment and set of the list-item counter (`dir`: a list item's
    /// default increment).
    fn list_ops(&self, n: Option<NodeId>, s: &ComputedStyle, dir: i32) -> (i32, Option<i32>) {
        let find = |l: &Option<Rc<[(String, i32)]>>| l.iter().flat_map(|l| l.iter()).find(|(k, _)| k == "list-item").map(|t| t.1);
        let item = s.display == Display::ListItem;
        let inc = find(&s.counter_increment).unwrap_or(if item { dir } else { 0 });
        let value = if item { n.and_then(|n| self.doc.element(n)).and_then(|e| e.attr("value")).and_then(|v| v.trim().parse::<i32>().ok()) } else { None };
        (inc, value.or(find(&s.counter_set)))
    }

    /// A reversed list's counter before its first item, without `start` (CSS Lists 3 §4.4.2, HTML ordinal values),
    /// the first value set, plus the counting down to that element; with none, the whole count down plus the last
    /// step, so that the last item ends on that step's size.
    fn reversed_start(&self, n: NodeId) -> i32 {
        let (mut sum, mut last) = (0i32, 0i32);
        // The list's descendants in tree order, not entering nested lists (they count on their own).
        let mut stack: Vec<NodeId> = self.doc.children(n).iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            let Some(s) = self.st.get(c) else { continue };
            if s.display == Display::None {
                continue;
            }
            if !self.doc.is_html(c, &["ol", "ul", "menu", "dir"]) {
                stack.extend(self.doc.children(c).iter().rev().copied());
            }
            let (inc, set) = self.list_ops(Some(c), s, -1);
            if inc != 0 {
                sum = sum.wrapping_sub(inc);
                last = inc;
            }
            if let Some(v) = set {
                return v.wrapping_add(sum);
            }
        }
        sum.wrapping_sub(last)
    }

    #[inline(never)]
    fn list_marker(&mut self, n: NodeId, bx: super::BoxId) -> Option<[Inline; 3]> {
        let s = self.boxes[bx].style.clone();
        let value = self.list_value(Some(n), &s);
        let mstyle = self.st.marker(n).cloned().unwrap_or_else(|| s.clone());
        let text = if s.list_style_image.is_some() { "\u{2022} ".into() } else { marker_text(s.list_style_type, value) };
        if text.is_empty() {
            return None;
        }
        if s.list_style_inside {
            // An inside marker is an inline box before the content (CSS Lists 3 §3.1), placed once the content is built.
            // Without a ::marker style the box only inherits from the item (none of its margins or borders).
            // It keeps its spaces (the UA ::marker style has white-space: pre).
            let mut m = self.st.marker(n).map(|m| (**m).clone()).unwrap_or_else(|| (*anon_style(&s, Display::Inline)).clone());
            m.white_space = crate::style::WhiteSpace::Pre;
            let mstyle = Rc::new(m);
            let ib = self.new_box(Kind::InlineBox, None, mstyle);
            return Some([Inline::Start(ib), Inline::Text(ib, text), Inline::End(ib)]);
        }
        self.boxes[bx].marker = Some((text, mstyle));
        None
    }

    fn generated(&mut self, n: NodeId, which: u8, owner: super::BoxId, out: &mut Vec<Entry>) {
        let s = match which {
            0 => self.st.before(n),
            _ => self.st.after(n),
        };
        let Some(s) = s.cloned() else { return };
        if s.display == Display::None {
            return;
        }
        let Some(items) = s.content.clone() else { return };
        self.counter_ops(&s, n);
        // A column holds no content: generated text in one is not shown.
        if matches!(s.display, Display::TableColumn | Display::TableColumnGroup) {
            return;
        }
        let mut text = String::new();
        // Images split the text: (text before, image box) in order.
        let mut images: Vec<(String, super::BoxId)> = Vec::new();
        let e = self.doc.element(n);
        let lang_ro = self.lang_of(n).is_some_and(|l| l.starts_with("ro"));
        for it in items.iter() {
            match it {
                ContentItem::Str(t) => text.push_str(t),
                // HTML attribute names match in any case; XML ones exactly.
                ContentItem::Attr(a) => {
                    let name = if self.doc.xml { a.clone() } else { a.to_ascii_lowercase() };
                    text.push_str(e.and_then(|e| e.attr(&name)).unwrap_or(""))
                }
                ContentItem::OpenQuote | ContentItem::CloseQuote => {
                    let open = matches!(it, ContentItem::OpenQuote);
                    if !open {
                        self.quote_depth = self.quote_depth.saturating_sub(1);
                    }
                    let pairs: Vec<(String, String)> = match &s.quotes {
                        Some(q) => q.to_vec(),
                        None if lang_ro => vec![("\u{201E}".into(), "\u{201D}".into()), ("\u{00AB}".into(), "\u{00BB}".into())],
                        None => vec![("\u{201C}".into(), "\u{201D}".into()), ("\u{2018}".into(), "\u{2019}".into())],
                    };
                    if let Some(p) = pairs.get(self.quote_depth.min(pairs.len().saturating_sub(1))) {
                        text.push_str(if open { &p.0 } else { &p.1 });
                    }
                    if open {
                        self.quote_depth += 1;
                    }
                }
                ContentItem::NoOpenQuote => self.quote_depth += 1,
                ContentItem::NoCloseQuote => self.quote_depth = self.quote_depth.saturating_sub(1),
                ContentItem::Counter(name, style) => {
                    let v = *self.counter_values(name, n).last().unwrap();
                    text.push_str(&counter_text(style, v));
                }
                ContentItem::Counters(name, sep, style) => {
                    let all = self.counter_values(name, n);
                    let parts: Vec<String> = all.iter().map(|&v| counter_text(style, v)).collect();
                    text.push_str(&parts.join(sep.as_str()));
                }
                // An image that does not load is left out.
                ContentItem::Url(u) => {
                    if let Some(size) = self.res.url_size(u) {
                        let img = self.new_box(Kind::Replaced, None, anon_style(&s, Display::Inline));
                        self.boxes[img].intrinsic = Some(size);
                        self.boxes[img].url = Some(Rc::from(u.as_str()));
                        images.push((core::mem::take(&mut text), img));
                    }
                }
            }
        }
        // The content as inline items styled by `by`.
        let items_of = |by: super::BoxId, images: &[(String, super::BoxId)], text: &str| -> Vec<Inline> {
            let mut v = Vec::new();
            for (t, img) in images {
                if !t.is_empty() {
                    v.push(Inline::Text(by, t.clone()));
                }
                v.push(Inline::Atomic(*img));
            }
            v.push(Inline::Text(by, String::from(text)));
            v
        };
        let _ = owner;
        if s.display.is_inline_level() && !s.is_out_of_flow() && s.display == Display::Inline {
            let ib = self.new_box(Kind::InlineBox, None, s.clone());
            out.push(Entry::Inl(Inline::Start(ib)));
            out.extend(items_of(ib, &images, &text).into_iter().map(Entry::Inl));
            out.push(Entry::Inl(Inline::End(ib)));
        } else {
            let kind = if s.display.is_inline_level() && !s.is_out_of_flow() { Kind::InlineBlock } else { Kind::Block };
            let b = self.new_box(kind, None, s.clone());
            if matches!(s.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid) {
                // A flex or grid container: its text is an anonymous item (CSS Flexbox 1 §4).
                if !whitespace_only(&text) || !images.is_empty() {
                    let anon = self.new_box(Kind::AnonBlock, None, anon_style(&s, Display::Block));
                    self.boxes[anon].inlines = items_of(b, &images, &text);
                    self.boxes[b].children.push(anon);
                }
            } else {
                self.boxes[b].inlines = items_of(b, &images, &text);
            }
            // A list item gets its marker, numbered in its list.
            if s.display == Display::ListItem {
                let value = self.list_value(None, &s);
                let text = if s.list_style_image.is_some() { "\u{2022} ".into() } else { marker_text(s.list_style_type, value) };
                if !text.is_empty() {
                    self.boxes[b].marker = Some((text, s.clone()));
                }
            }
            out.push(if kind == Kind::InlineBlock {
                Entry::Inl(Inline::Atomic(b))
            } else if s.float != Float::None {
                Entry::Inl(Inline::Float(b))
            } else if matches!(s.position, Position::Absolute | Position::Fixed) {
                Entry::Inl(Inline::Abs(b))
            } else {
                Entry::Block(b)
            });
        }
    }

    fn lang_of(&self, n: NodeId) -> Option<String> {
        let mut cur = Some(n);
        while let Some(k) = cur {
            if let Some(l) = self.doc.element(k).and_then(|e| e.attr("lang")) {
                return Some(l.to_ascii_lowercase());
            }
            cur = self.doc.parent(k);
        }
        None
    }

    /// The boxes of `n`'s children (plus ::before / ::after), appended to `out`.
    /// `owner` styles bare text: the innermost open inline box, or the container.
    fn children_of(&mut self, n: NodeId, owner: super::BoxId, out: &mut Vec<Entry>, open: &mut Vec<super::BoxId>) {
        if let Some((target, r)) = self.run_in
            && target == n
        {
            self.run_in = None;
            self.run_in_box(r, out, open);
        }
        self.generated(n, 0, owner, out);
        let kids: Vec<NodeId> = self.doc.children(n).to_vec();
        let mut i = 0;
        while i < kids.len() {
            if let Some(target) = self.runs_into(n, &kids, i) {
                self.run_in = Some((target, kids[i]));
                i += 1;
                continue;
            }
            if !self.table_part(kids[i]) {
                self.node(kids[i], owner, out, open);
                i += 1;
                continue;
            }
            // Table parts outside a table: the consecutive ones (with the white space between them) go into an
            // anonymous table (CSS 2.1 §17.2.1, rule 3).
            let mut end = i + 1;
            let mut last = i;
            while end < kids.len() {
                let k = kids[end];
                if self.table_part(k) {
                    last = end;
                } else if !matches!(&self.doc.nodes[k].data, NodeData::Text(t) if whitespace_only(t)) {
                    break;
                }
                end += 1;
            }
            self.anonymous_table(n, kids[i..=last].to_vec(), out, open);
            i = last + 1;
        }
        self.generated(n, 1, owner, out);
    }

    /// The block that the run-in `kids[i]` runs into (CSS 2.1 §9.2.3): the next sibling box, past white space and
    /// out-of-flow siblings, when it is a block or list item in the flow. None when `kids[i]` is no run-in, holds a
    /// block itself (it is then a block), or is followed by anything else.
    fn runs_into(&self, n: NodeId, kids: &[NodeId], i: usize) -> Option<NodeId> {
        let s = self.style(kids[i])?;
        if !s.run_in || s.display != Display::Block || is_replaced(self.doc, self.res, kids[i]) || self.holds_block(kids[i]) {
            return None;
        }
        // White space between them counts only when it is kept.
        let collapses = self.style(n).is_none_or(|p| p.white_space.collapses_spaces());
        for &k in &kids[i + 1..] {
            match &self.doc.nodes[k].data {
                NodeData::Text(t) if whitespace_only(t) && collapses => continue,
                NodeData::Element(_) => {}
                NodeData::Text(_) => return None,
                _ => continue,
            }
            let Some(ks) = self.style(k) else { continue };
            if ks.display == Display::None || ks.is_out_of_flow() {
                continue;
            }
            let block = matches!(ks.display, Display::Block | Display::ListItem) && !ks.run_in && !is_replaced(self.doc, self.res, k);
            return block.then_some(k);
        }
        None
    }

    /// Whether `n` has a block-level child in the flow (looking through inline boxes and `display: contents`).
    fn holds_block(&self, n: NodeId) -> bool {
        // Table parts in an inline (or a run-in) go into an inline table.
        let inline = self.style(n).is_some_and(|p| p.display == Display::Inline || p.run_in);
        self.doc.children(n).iter().any(|&k| {
            let Some(ks) = self.style(k) else { return false };
            if ks.display == Display::None || ks.is_out_of_flow() || (inline && self.table_part(k)) {
                return false;
            }
            if matches!(ks.display, Display::Inline | Display::Contents) {
                return self.holds_block(k);
            }
            !ks.display.is_inline_level()
        })
    }

    /// A run-in laid out as the first inline box of the block it runs into.
    #[inline(never)]
    fn run_in_box(&mut self, r: NodeId, out: &mut Vec<Entry>, open: &mut Vec<super::BoxId>) {
        let Some(s) = self.style(r) else { return };
        let mut s = (*s).clone();
        s.display = Display::Inline;
        self.enter_counters(r);
        let ib = self.new_box(Kind::InlineBox, Some(r), Rc::new(s));
        out.push(Entry::Inl(Inline::Start(ib)));
        open.push(ib);
        self.children_of(r, ib, out, open);
        open.pop();
        out.push(Entry::Inl(Inline::End(ib)));
        self.leave_counters(r);
    }

    /// Wraps stray table parts in an anonymous table. Never inlined into `children_of`, which recurses once per level
    /// of the tree: the fallback style here would put kilobytes on every one of its frames.
    #[inline(never)]
    fn anonymous_table(&mut self, n: NodeId, parts: Vec<NodeId>, out: &mut Vec<Entry>, open: &mut Vec<super::BoxId>) {
        let parent = self.style(n).unwrap_or_else(|| Rc::new(ComputedStyle::initial()));
        let inline = parent.display == Display::Inline || parent.run_in;
        let t = self.table_of(None, anon_style(&parent, if inline { Display::InlineTable } else { Display::Table }), parts);
        if inline {
            out.push(Entry::Inl(Inline::Atomic(t)));
        } else {
            self.block_in_flow(t, out, open);
        }
    }

    /// A table part (row group, row, cell, column, caption) that needs a table around it.
    fn table_part(&self, k: NodeId) -> bool {
        self.doc.element(k).is_some()
            && self.st.get(k).is_some_and(|s| {
                !s.is_out_of_flow()
                    && matches!(
                        s.display,
                        Display::TableRowGroup
                            | Display::TableHeaderGroup
                            | Display::TableFooterGroup
                            | Display::TableRow
                            | Display::TableCell
                            | Display::TableColumn
                            | Display::TableColumnGroup
                            | Display::TableCaption
                    )
            })
    }

    /// An element's counter-reset, then counter-set, then counter-increment (CSS Lists 3 §4.5); new instances live
    /// until the end of `scope`'s children.
    fn counter_ops(&mut self, s: &ComputedStyle, scope: NodeId) {
        for (name, v) in s.counter_reset.iter().flat_map(|l| l.iter()) {
            let st = self.counters.entry(name.clone()).or_default();
            // A sibling's reset replaces the instance a previous sibling made.
            if st.last().is_some_and(|t| t.1 == scope) {
                st.pop();
            }
            st.push((*v, scope));
        }
        for (name, v) in s.counter_set.iter().flat_map(|l| l.iter()) {
            let st = self.counters.entry(name.clone()).or_default();
            match st.last_mut() {
                Some(t) => t.0 = *v,
                None => st.push((*v, scope)),
            }
        }
        // A list item counts itself in `list-item` unless its counter-increment names it (CSS Lists 3 §4.4).
        let own = (s.display == Display::ListItem && !s.counter_increment.iter().flat_map(|l| l.iter()).any(|(n, _)| n.as_str() == "list-item"))
            .then(|| (String::from("list-item"), 1));
        for (name, v) in s.counter_increment.iter().flat_map(|l| l.iter()).map(|(n, v)| (n.clone(), *v)).chain(own) {
            let st = self.counters.entry(name).or_default();
            match st.last_mut() {
                Some(t) => t.0 = t.0.wrapping_add(v),
                None => st.push((v, scope)),
            }
        }
    }

    /// The instances of counter `name` (outermost first); one at 0 is made when there is none (scope `scope`).
    fn counter_values(&mut self, name: &str, scope: NodeId) -> Vec<i32> {
        let st = self.counters.entry(String::from(name)).or_default();
        if st.is_empty() {
            st.push((0, scope));
        }
        st.iter().map(|t| t.0).collect()
    }

    fn enter_counters(&mut self, k: NodeId) {
        if let Some(s) = self.style(k)
            && s.display != Display::None
            && self.doc.element(k).is_some()
        {
            self.counter_ops(&s, self.doc.parent(k).unwrap_or(Document::ROOT));
            // Other elements may count in their list's numbering too.
            if s.display != Display::ListItem && !self.lists.is_empty() && self.list_ops(Some(k), &s, 0) != (0, None) {
                self.list_value(Some(k), &s);
            }
        }
    }

    /// The counters made for this element's children (and its ::before / ::after) end with it.
    fn leave_counters(&mut self, k: NodeId) {
        if self.doc.element(k).is_some() {
            for st in self.counters.values_mut() {
                while st.last().is_some_and(|t| t.1 == k) {
                    st.pop();
                }
            }
        }
    }

    fn node(&mut self, k: NodeId, owner: super::BoxId, out: &mut Vec<Entry>, open: &mut Vec<super::BoxId>) {
        self.enter_counters(k);
        self.node_inner(k, owner, out, open);
        self.leave_counters(k);
    }

    fn node_inner(&mut self, k: NodeId, owner: super::BoxId, out: &mut Vec<Entry>, open: &mut Vec<super::BoxId>) {
        match &self.doc.nodes[k].data {
            NodeData::Text(t) => {
                let t = t.clone();
                out.push(Entry::Inl(Inline::Text(owner, t)));
            }
            NodeData::Element(e) => {
                let Some(s) = self.style(k) else { return };
                if s.display == Display::None {
                    return;
                }
                if s.display == Display::Contents {
                    self.children_of(k, owner, out, open);
                    return;
                }
                if e.ns == Ns::Html && e.name == "br" && !s.is_out_of_flow() {
                    let b = self.new_box(Kind::InlineBox, Some(k), s.clone());
                    out.push(Entry::Inl(Inline::Break(b)));
                    return;
                }
                if e.ns == Ns::Html && e.name == "wbr" && s.display == Display::Inline && !s.is_out_of_flow() {
                    // A line break opportunity, like a zero-width space (HTML §4.5.29).
                    out.push(Entry::Inl(Inline::Text(owner, String::from("\u{200B}"))));
                    return;
                }
                if e.ns == Ns::Html && e.name == "img" && self.res.image_size(k).is_none() && s.width.is_none() {
                    // An image without a size yet: its alt text stands in (as browsers do for broken images).
                    let alt = String::from(e.attr("alt").unwrap_or(""));
                    if !alt.is_empty() && s.display.is_inline_level() && !s.is_out_of_flow() {
                        let ib = self.new_box(Kind::InlineBox, Some(k), s.clone());
                        out.push(Entry::Inl(Inline::Start(ib)));
                        out.push(Entry::Inl(Inline::Text(ib, alt)));
                        out.push(Entry::Inl(Inline::End(ib)));
                        return;
                    }
                }
                if s.float != Float::None {
                    let b = self.block_level(k, s);
                    out.push(Entry::Inl(Inline::Float(b)));
                    return;
                }
                if matches!(s.position, Position::Absolute | Position::Fixed) {
                    let b = self.block_level(k, s);
                    out.push(Entry::Inl(Inline::Abs(b)));
                    return;
                }
                let s = if e.ns == Ns::Html && e.name == "textarea" { self.textarea_style(k, s) } else { s };
                if is_replaced(self.doc, self.res, k) {
                    let b = self.replaced(k, s.clone());
                    if s.display.is_inline_level() {
                        out.push(Entry::Inl(Inline::Atomic(b)));
                    } else {
                        self.block_in_flow(b, out, open);
                    }
                    return;
                }
                match s.display {
                    Display::Inline => {
                        let ib = self.new_box(Kind::InlineBox, Some(k), s.clone());
                        out.push(Entry::Inl(Inline::Start(ib)));
                        open.push(ib);
                        self.children_of(k, ib, out, open);
                        open.pop();
                        out.push(Entry::Inl(Inline::End(ib)));
                    }
                    Display::InlineBlock | Display::InlineTable | Display::InlineFlex | Display::InlineGrid => {
                        let b = self.block_level(k, s);
                        out.push(Entry::Inl(Inline::Atomic(b)));
                    }
                    _ => {
                        let b = self.block_level(k, s);
                        self.block_in_flow(b, out, open);
                    }
                }
            }
            _ => {}
        }
    }

    /// A textarea's style: a block of its text (pre-wrap from the UA sheet), `cols` × `rows` in size unless the page
    /// sizes it, its overflow hidden (we draw no scroll bars).
    // (Out of the recursive tree walk: a whole style on its frame would cost every level of nesting.)
    #[inline(never)]
    fn textarea_style(&self, k: NodeId, s: Rc<ComputedStyle>) -> Rc<ComputedStyle> {
        let e = self.doc.element(k).unwrap();
        let mut t = (*s).clone();
        let attr_n = |a: &str| e.attr(a).and_then(|v| v.trim().parse::<f32>().ok()).filter(|&v| v > 0.0);
        // (In a column flex container the width is the cross size, left auto so that it may stretch.)
        let column = self.doc.parent(k).and_then(|p| self.style(p)).is_some_and(|ps| {
            matches!(ps.display, Display::Flex | Display::InlineFlex)
                && matches!(ps.flex_direction, crate::style::FlexDirection::Column | crate::style::FlexDirection::ColumnReverse)
        });
        if t.width.is_none() && !column {
            t.width = Some(crate::style::Lp::Px(attr_n("cols").unwrap_or(20.0) * t.font_size * 0.55));
        }
        if t.height.is_none() {
            t.height = Some(crate::style::Lp::Px(attr_n("rows").unwrap_or(2.0) * t.line_height_px()));
        }
        t.overflow_x = crate::style::Overflow::Hidden;
        t.overflow_y = crate::style::Overflow::Hidden;
        // Its value keeps every space and newline (only the wrapping follows white-space); it is no
        // line-clamp container.
        use crate::style::WhiteSpace as W;
        t.white_space = match t.white_space {
            W::NoWrap | W::Pre => W::Pre,
            W::BreakSpaces => W::BreakSpaces,
            _ => W::PreWrap,
        };
        t.line_clamp = None;
        Rc::new(t)
    }

    /// A block inside (possibly) open inline boxes: they are closed before it and reopened after (CSS 2.1 §9.2.1.1).
    fn block_in_flow(&mut self, b: super::BoxId, out: &mut Vec<Entry>, open: &[super::BoxId]) {
        for &i in open.iter().rev() {
            out.push(Entry::Inl(Inline::End(i)));
        }
        out.push(Entry::Block(b));
        for &i in open {
            out.push(Entry::Inl(Inline::Start(i)));
        }
    }

    /// A table: captions, then the rows (header groups first, footers last), with anonymous rows / cells
    /// where the markup lacks them.
    fn table(&mut self, n: NodeId, s: Rc<ComputedStyle>) -> super::BoxId {
        let kids: Vec<NodeId> = self.doc.children(n).to_vec();
        self.table_of(Some(n), s, kids)
    }

    /// A table box (of element `n`, or anonymous) holding the boxes of `kids`.
    fn table_of(&mut self, n: Option<NodeId>, s: Rc<ComputedStyle>, kids: Vec<NodeId>) -> super::BoxId {
        let t = self.new_box(Kind::Table, n, s.clone());
        let (mut head, mut body, mut foot) = (Vec::new(), Vec::new(), Vec::new());
        let mut captions = Vec::new();
        let mut cols = Vec::new();
        let mut col_styles = Vec::new();
        // Children that are not rows, groups, columns or captions: an anonymous row around the consecutive ones.
        let mut run: Vec<NodeId> = Vec::new();
        for k in kids {
            let ks = match &self.doc.nodes[k].data {
                NodeData::Element(_) => match self.style(k) {
                    Some(ks) => ks,
                    None => continue,
                },
                // (white space inside a run of inline content stays: it separates that content, §17.2.1 rule 1.1)
                NodeData::Text(t) if !whitespace_only(t) || !run.is_empty() => {
                    run.push(k);
                    continue;
                }
                _ => continue,
            };
            match ks.display {
                Display::None => {}
                Display::TableCaption => {
                    let c = self.new_box(Kind::TableCaption, Some(k), ks.clone());
                    self.container(k, c);
                    captions.push(c);
                }
                Display::TableHeaderGroup | Display::TableRowGroup | Display::TableFooterGroup => {
                    self.flush_row(&s, &mut run, &mut body);
                    let rows = self.row_group(k);
                    match ks.display {
                        Display::TableHeaderGroup if head.is_empty() => head = rows,
                        Display::TableFooterGroup if foot.is_empty() => foot = rows,
                        _ => body.extend(rows),
                    }
                }
                Display::TableRow => {
                    self.flush_row(&s, &mut run, &mut body);
                    let r = self.row(k, ks);
                    body.push(r);
                }
                Display::TableColumn | Display::TableColumnGroup => self.table_columns(k, &ks, None, &mut cols, &mut col_styles),
                _ => run.push(k),
            }
        }
        self.flush_row(&s, &mut run, &mut body);
        self.boxes[t].cols = cols;
        self.boxes[t].col_styles = col_styles;
        let mut rows = head;
        rows.extend(body);
        rows.extend(foot);
        self.boxes[t].children = rows;
        self.boxes[t].captions = captions;
        t
    }

    /// The columns of a `<col>` (`span` of them) or a `<colgroup>` (its `<col>`s, else `span` columns of its width).
    /// The columns of a `<col>` (`span` of them) or a `<colgroup>` (its `<col>`s, else `span` columns of its width),
    /// with their styles (column, column group) for borders and backgrounds.
    fn table_columns(&mut self, k: NodeId, ks: &Rc<ComputedStyle>, group: Option<&Rc<ComputedStyle>>, out: &mut Vec<Option<crate::style::Lp>>, styles: &mut Vec<super::ColStyle>) {
        // Columns make no boxes, but their counter properties still apply (CSS 2.1 §12.4).
        self.enter_counters(k);
        let width = col_width(ks);
        let span = self.doc.element(k).and_then(|e| e.attr("span")).and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(1).clamp(1, 1000);
        if ks.display == Display::TableColumnGroup {
            let before = out.len();
            for c in self.doc.children(k).to_vec() {
                if let Some(cs) = self.style(c)
                    && cs.display == Display::TableColumn
                {
                    self.table_columns(c, &cs, Some(ks), out, styles);
                }
            }
            if out.len() > before {
                return;
            }
            for _ in 0..span {
                out.push(width);
                styles.push((None, Some(ks.clone())));
            }
            return;
        }
        for _ in 0..span {
            out.push(width);
            styles.push((Some(ks.clone()), group.cloned()));
        }
    }

    fn anon_row(&mut self, table: &ComputedStyle) -> super::BoxId {
        self.new_box(Kind::TableRow, None, anon_style(table, Display::TableRow))
    }

    fn anon_cell(&mut self, parent: &ComputedStyle) -> super::BoxId {
        self.new_box(Kind::TableCell, None, anon_style(parent, Display::TableCell))
    }

    /// Table parts are built here, not through `node`: their counters too.
    fn row_group(&mut self, g: NodeId) -> Vec<super::BoxId> {
        self.enter_counters(g);
        let r = self.row_group_inner(g);
        self.leave_counters(g);
        r
    }

    fn row(&mut self, r: NodeId, rs: Rc<ComputedStyle>) -> super::BoxId {
        self.enter_counters(r);
        let b = self.row_inner(r, rs);
        self.leave_counters(r);
        b
    }

    fn cell(&mut self, k: NodeId, ks: Rc<ComputedStyle>) -> super::BoxId {
        self.enter_counters(k);
        let b = self.cell_inner(k, ks);
        self.leave_counters(k);
        b
    }

    fn row_group_inner(&mut self, g: NodeId) -> Vec<super::BoxId> {
        let gs = self.style(g).unwrap();
        let mut rows = Vec::new();
        let mut run: Vec<NodeId> = Vec::new();
        let kids: Vec<NodeId> = self.doc.children(g).to_vec();
        for k in kids {
            match &self.doc.nodes[k].data {
                NodeData::Element(_) => {
                    let Some(ks) = self.style(k) else { continue };
                    match ks.display {
                        Display::None => {}
                        Display::TableRow => {
                            self.flush_row(&gs, &mut run, &mut rows);
                            rows.push(self.row(k, ks));
                        }
                        _ => run.push(k),
                    }
                }
                NodeData::Text(t) if !whitespace_only(t) || !run.is_empty() => run.push(k),
                _ => {}
            }
        }
        self.flush_row(&gs, &mut run, &mut rows);
        for &r in &rows {
            self.boxes[r].group = Some(gs.clone());
        }
        rows
    }

    /// The children of a row group or table that are not rows: an anonymous row around the consecutive ones
    /// (CSS 2.1 §17.2.1, rule 2).
    fn flush_row(&mut self, parent: &Rc<ComputedStyle>, run: &mut Vec<NodeId>, rows: &mut Vec<super::BoxId>) {
        if run.is_empty() {
            return;
        }
        let r = self.anon_row(parent);
        let nodes = core::mem::take(run);
        let rs = self.boxes[r].style.clone();
        self.row_cells(r, &rs, &nodes);
        rows.push(r);
    }

    fn row_inner(&mut self, r: NodeId, rs: Rc<ComputedStyle>) -> super::BoxId {
        let row = self.new_box(Kind::TableRow, Some(r), rs.clone());
        let kids: Vec<NodeId> = self.doc.children(r).to_vec();
        self.pseudo_cell(r, 0, row, &rs);
        self.row_cells(row, &rs, &kids);
        self.pseudo_cell(r, 1, row, &rs);
        row
    }

    /// A row's ::before (0) or ::after (1): a cell of its own, or inside an anonymous one (CSS 2.1 §17.2.1).
    fn pseudo_cell(&mut self, r: NodeId, which: u8, row: super::BoxId, rs: &Rc<ComputedStyle>) {
        let mut out = Vec::new();
        self.generated(r, which, row, &mut out);
        match out.as_slice() {
            [] => {}
            [Entry::Block(b)] if self.boxes[*b].style.display == Display::TableCell => {
                self.boxes[*b].kind = Kind::TableCell;
                self.boxes[row].children.push(*b);
            }
            _ => {
                let c = self.anon_cell(rs);
                for e in out {
                    match e {
                        Entry::Inl(i) => self.boxes[c].inlines.push(i),
                        Entry::Block(b) => self.boxes[c].children.push(b),
                    }
                }
                self.boxes[row].children.push(c);
            }
        }
    }

    /// A row's cells from nodes: cells as they are, the consecutive other children in an anonymous cell.
    fn row_cells(&mut self, row: super::BoxId, rs: &Rc<ComputedStyle>, kids: &[NodeId]) {
        let mut stray = Vec::new();
        // White space goes away only between two table parts (CSS 2.1 §17.2.1, rule 1.1): next to inline content it
        // stays in the anonymous cell.
        let is_cell = |me: &Self, k: NodeId| me.style(k).is_some_and(|ks| matches!(ks.display, Display::TableCell | Display::None));
        for (i, &k) in kids.iter().enumerate() {
            let ks = match &self.doc.nodes[k].data {
                NodeData::Element(_) => self.style(k),
                NodeData::Text(t) if !whitespace_only(t) => {
                    stray.push(k);
                    continue;
                }
                NodeData::Text(_) => {
                    let next_inline = kids[i + 1..].iter().find(|&&n| !matches!(&self.doc.nodes[n].data, NodeData::Text(t) if whitespace_only(t)));
                    if !stray.is_empty() || next_inline.is_some_and(|&n| matches!(&self.doc.nodes[n].data, NodeData::Element(_)) && !is_cell(self, n)) {
                        stray.push(k);
                    }
                    continue;
                }
                _ => None,
            };
            let Some(ks) = ks else { continue };
            if ks.display == Display::None {
                continue;
            }
            if ks.display == Display::TableCell {
                if stray.iter().any(|&n| !matches!(&self.doc.nodes[n].data, NodeData::Text(t) if whitespace_only(t))) {
                    let c = self.anon_cell(rs);
                    self.cell_content(c, &stray);
                    self.boxes[row].children.push(c);
                }
                stray.clear();
                let c = self.cell(k, ks);
                self.boxes[row].children.push(c);
            } else {
                stray.push(k);
            }
        }
        if stray.iter().any(|&n| !matches!(&self.doc.nodes[n].data, NodeData::Text(t) if whitespace_only(t))) {
            let c = self.anon_cell(rs);
            self.cell_content(c, &stray);
            self.boxes[row].children.push(c);
        }
    }

    fn cell_inner(&mut self, k: NodeId, ks: Rc<ComputedStyle>) -> super::BoxId {
        let c = self.new_box(Kind::TableCell, Some(k), ks);
        let e = self.doc.element(k).unwrap();
        let span = |a: &str, max: u16| e.attr(a).and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(1).clamp(1, max);
        let (cs, rs) = (span("colspan", 1000), e.attr("rowspan").and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(1).min(65534));
        self.boxes[c].colspan = cs;
        self.boxes[c].rowspan = rs;
        self.container(k, c);
        c
    }

    /// An anonymous cell's content: the given nodes, as a block container would hold them.
    fn cell_content(&mut self, cell: super::BoxId, nodes: &[NodeId]) {
        let mut entries = Vec::new();
        let mut open = Vec::new();
        let mut i = 0;
        while i < nodes.len() {
            if !self.table_part(nodes[i]) {
                self.node(nodes[i], cell, &mut entries, &mut open);
                i += 1;
                continue;
            }
            // Table parts in an anonymous cell: an anonymous table around the consecutive ones (CSS 2.1 §17.2.1).
            let mut last = i;
            let mut end = i + 1;
            while end < nodes.len() {
                if self.table_part(nodes[end]) {
                    last = end;
                } else if !matches!(&self.doc.nodes[nodes[end]].data, NodeData::Text(t) if whitespace_only(t)) {
                    break;
                }
                end += 1;
            }
            let cs = self.boxes[cell].style.clone();
            let tb = self.table_of(None, anon_style(&cs, Display::Table), nodes[i..=last].to_vec());
            self.block_in_flow(tb, &mut entries, &open);
            i = last + 1;
        }
        if entries.iter().all(|e| matches!(e, Entry::Inl(_))) {
            self.boxes[cell].inlines = entries.into_iter().map(|e| if let Entry::Inl(i) = e { i } else { unreachable!() }).collect();
        } else {
            // Inline content next to blocks goes into anonymous blocks (white space alone is dropped).
            let st = self.boxes[cell].style.clone();
            let mut run: Vec<Inline> = Vec::new();
            let flush = |me: &mut Self, run: &mut Vec<Inline>| {
                let meaningful = run.iter().any(|i| match i {
                    Inline::Text(_, t) => !whitespace_only(t),
                    Inline::Start(_) | Inline::End(_) => false,
                    _ => true,
                });
                if meaningful {
                    let anon = me.new_box(Kind::AnonBlock, None, anon_style(&st, Display::Block));
                    me.boxes[anon].inlines = core::mem::take(run);
                    me.boxes[cell].children.push(anon);
                }
                run.clear();
            };
            for e in entries {
                match e {
                    Entry::Inl(i) => run.push(i),
                    Entry::Block(b) => {
                        flush(self, &mut run);
                        self.boxes[cell].children.push(b);
                    }
                }
            }
            flush(self, &mut run);
        }
    }
}

/// The style of an anonymous box: inherited from `parent`, the rest initial. Never inlined: the two whole styles it
/// builds take kilobytes of stack, which the recursive builders (one frame per level of the tree) must not carry.
#[inline(never)]
fn anon_style(parent: &ComputedStyle, display: Display) -> Rc<ComputedStyle> {
    let mut st = ComputedStyle::inherit_from(parent, &ComputedStyle::initial());
    st.display = display;
    Rc::new(st)
}

/// A column's width: its `width` within fixed min-width / max-width (an absent width takes a fixed minimum).
fn col_width(s: &ComputedStyle) -> Option<crate::style::Lp> {
    use crate::style::Lp;
    let min = if let Lp::Px(v) = s.min_width { v } else { 0.0 };
    let max = match s.max_width {
        Some(Lp::Px(v)) => v,
        _ => f32::INFINITY,
    };
    match s.width {
        Some(Lp::Px(w)) => Some(Lp::Px(w.min(max).max(min))),
        None if min > 0.0 => Some(Lp::Px(min)),
        w => w,
    }
}
