//! The simplest layout that lets our own page tree (`arbore.rs`) say where things are, for tests: blocks with margins that
//! collapse, lines of text with a made-up font (half an em for a letter; the test font "Ahem" as it is), inline boxes, positions,
//! simple tables, rows and columns of boxes, what scrolls. No writing modes, no transforms but `translate`, floats without text
//! around them. The browser's real layout is that of the page engine.

use crate::arbore::Arbore;
use crate::tree::*;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

type Props = BTreeMap<String, String>;

/// One box, in the coordinates of its document, as if nothing were scrolled.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub rects: Vec<Rect>,
    /// top, right, bottom, left
    pub border: [f64; 4],
    pub padding: [f64; 4],
    /// The nearest box around it that can scroll it.
    pub up: Option<Node>,
    /// It stays in its place when the page is scrolled.
    pub fixed: bool,
    pub scrolls: bool,
    /// Cuts what goes out of it.
    pub cuts: bool,
    pub inline: bool,
    /// Width and height of what is inside, from the padding edge.
    pub extent: (f64, f64),
    /// Who is on top of whom.
    pub order: Vec<(i32, u32)>,
    pub seen: bool,
    pub touched: bool,
    /// Width and height of the box before a `transform` bent it (the rectangles are those around the bent boxes).
    pub unbent: Option<(f64, f64)>,
    /// The four corners of the bent box (its rectangle is the one around them).
    pub corners: Option<[(f64, f64); 4]>,
    /// Margins as they came out (`auto` ones too): top, right, bottom, left.
    pub margin: [f64; 4],
}
impl Place {
    pub fn around(&self) -> Rect {
        let Some(f) = self.rects.first() else { return Rect::default() };
        let (mut a, mut b, mut c, mut d) = (f.x, f.y, f.x + f.w, f.y + f.h);
        for r in &self.rects {
            (a, b, c, d) = (a.min(r.x), b.min(r.y), c.max(r.x + r.w), d.max(r.y + r.h));
        }
        Rect { x: a, y: b, w: c - a, h: d - b }
    }
    /// The padding box.
    pub fn inner(&self) -> Rect {
        let (r, b) = (self.around(), self.border);
        Rect { x: r.x + b[3], y: r.y + b[0], w: (r.w - b[1] - b[3]).max(0.0), h: (r.h - b[0] - b[2]).max(0.0) }
    }
}
/// A piece of a text in a line: its letters `from..to` (as scripts count them).
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub node: Node,
    pub from: usize,
    pub to: usize,
    pub at: Rect,
}

#[derive(Default)]
pub struct Layout {
    pub places: BTreeMap<Node, Place>,
    pub runs: Vec<Run>,
    pub view: (f64, f64),
    pub extent: (f64, f64),
}

#[derive(Clone)]
struct Style {
    p: Rc<Props>,
    name: Rc<str>,
    size: f64,
    line: Option<f64>,
    ahem: bool,
    space: u8,
    align: u8,
    seen: bool,
    touched: bool,
    rtl: bool,
}
/// Where a box is laid.
#[derive(Clone)]
struct Around {
    up: Option<Node>,
    fixed: bool,
    order: Vec<(i32, u32)>,
}
struct Waiting {
    el: Node,
    at: (f64, f64),
    style: Style,
    around: Around,
    fixed: bool,
}
enum Item {
    Open(Node, Style, f64),
    Close(f64),
    Word { node: Node, from: usize, to: usize, w: f64, style: Style },
    Space { node: Node, at: usize, w: f64, style: Style },
    Break(Node, Style),
    Atom { first: usize, first_run: usize, last: usize, last_run: usize, w: f64, h: f64, align: u8, style: Style },
    Block(Node, Style),
}

struct Work<'a> {
    t: &'a mut Arbore,
    root: Node,
    out: Vec<(Node, Place)>,
    runs: Vec<Run>,
    waiting: Vec<Vec<Waiting>>,
    view: (f64, f64),
    count: u32,
    depth: u32,
}

const SPACES: &[char] = &[' ', '\t', '\n', '\r', '\x0c'];

pub fn lay_out(t: &mut Arbore, doc: Node, view: (f64, f64)) -> Layout {
    let mut c = t.first_child(doc);
    while let Some(x) = c.filter(|x| t.kind(*x) != Some(NodeKind::Element)) {
        c = t.next_sibling(x);
    }
    let mut l = Layout { view, extent: view, ..Layout::default() };
    let Some(html) = c else { return l };
    let mut w = Work { t, root: html, out: Vec::new(), runs: Vec::new(), waiting: alloc::vec![Vec::new()], view, count: 0, depth: 0 };
    let first = Style { p: Rc::default(), name: "".into(), size: 16.0, line: None, ahem: false, space: 0, align: 0, seen: true, touched: true, rtl: false };
    let style = w.style(html, &first);
    if style.display() == "none" {
        return l;
    }
    let around = Around { up: None, fixed: false, order: Vec::new() };
    w.block(html, &style, (0.0, 0.0), view.0, Some(view.1), &around, None, false);
    while let Some(v) = w.waiting.last_mut().and_then(Vec::pop) {
        w.place(v, Rect { x: 0.0, y: 0.0, w: view.0, h: view.1 }, None, false);
    }
    l.runs = w.runs;
    let boxes = w.out;
    let mut size = view;
    for (n, p) in &boxes {
        l.places.insert(*n, p.clone());
    }
    for (n, p) in &boxes {
        if p.fixed {
            continue;
        }
        let r = p.around();
        match p.up {
            None => size = (size.0.max(r.x + r.w), size.1.max(r.y + r.h)),
            Some(u) if u != *n => {
                if let Some(u) = l.places.get_mut(&u) {
                    let i = u.inner();
                    u.extent = (u.extent.0.max(r.x + r.w - i.x), u.extent.1.max(r.y + r.h - i.y));
                }
            }
            _ => {}
        }
    }
    l.extent = size;
    l
}

/// A length in pixels; `of` = what a percentage counts from. `None` = `auto`, or not understood.
pub fn length(v: &str, em: f64, of: Option<f64>, view: (f64, f64)) -> Option<f64> {
    let v = v.trim();
    if let Some(t) = v.strip_prefix("calc(").and_then(|t| t.strip_suffix(')')) {
        return sum(t, em, of, view);
    }
    for (name, pick) in [("min(", f64::min as fn(f64, f64) -> f64), ("max(", f64::max)] {
        if let Some(t) = v.strip_prefix(name).and_then(|t| t.strip_suffix(')')) {
            return t.split(',').map(|x| sum(x, em, of, view)).collect::<Option<Vec<_>>>()?.into_iter().reduce(pick);
        }
    }
    let i = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    let n: f64 = v[..i].parse().ok()?;
    let k = match v[i..].to_ascii_lowercase().as_str() {
        "px" => 1.0,
        "" if n == 0.0 => 0.0,
        "em" => em,
        "rem" => 16.0,
        "ch" | "ex" => em / 2.0,
        "cap" => em * 0.7,
        "ic" => em,
        "rlh" => 16.0 * 1.15,
        "lh" => em * 1.15,
        "%" => of? / 100.0,
        "vw" | "svw" | "lvw" | "dvw" => view.0 / 100.0,
        "vh" | "svh" | "lvh" | "dvh" => view.1 / 100.0,
        "vmin" => view.0.min(view.1) / 100.0,
        "vmax" => view.0.max(view.1) / 100.0,
        "pt" => 4.0 / 3.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 9.6 / 2.54,
        "q" => 2.4 / 2.54,
        _ => return None,
    };
    Some(n * k)
}
fn sum(t: &str, em: f64, of: Option<f64>, view: (f64, f64)) -> Option<f64> {
    let (mut total, mut sign) = (0.0, 1.0);
    for w in t.replace(" + ", "\u{1}+\u{1}").replace(" - ", "\u{1}-\u{1}").split('\u{1}') {
        match w.trim() {
            "+" => sign = 1.0,
            "-" => sign = -1.0,
            w => {
                let mut v = None;
                let mut by = '*';
                for (i, f) in w.split_inclusive(['*', '/']).enumerate() {
                    let (f, next) = match f.strip_suffix('*') {
                        Some(f) => (f, '*'),
                        None => f.strip_suffix('/').map_or((f, '*'), |f| (f, '/')),
                    };
                    let x = length(f, em, of, view).or_else(|| f.trim().parse().ok())?;
                    v = Some(if i == 0 { x } else if by == '*' { v? * x } else { v? / x });
                    by = next;
                }
                total += sign * v?;
            }
        }
    }
    Some(total)
}

/// What the browser's own sheet says (only what changes sizes).
fn own(name: &str, k: &str) -> Option<&'static str> {
    Some(match (name, k) {
        ("body", "margin-top" | "margin-right" | "margin-bottom" | "margin-left") => "8px",
        ("p" | "dl" | "ul" | "ol" | "menu" | "blockquote" | "figure" | "pre", "margin-top" | "margin-bottom") => "1em",
        ("blockquote" | "figure", "margin-left" | "margin-right") => "40px",
        ("ul" | "ol" | "menu", "padding-left") | ("dd", "margin-left") => "40px",
        ("h1", "font-size") => "2em",
        ("h2", "font-size") => "1.5em",
        ("h3", "font-size") => "1.17em",
        ("h1", "margin-top" | "margin-bottom") => "0.67em",
        ("h2", "margin-top" | "margin-bottom") => "0.83em",
        ("h3" | "h4", "margin-top" | "margin-bottom") => "1em",
        ("button" | "input" | "select" | "textarea", "font-size") => "13.3333px",
        ("button", "padding-left" | "padding-right") => "6px",
        ("button" | "input" | "textarea", "padding-top" | "padding-bottom") => "1px",
        ("input", "padding-left" | "padding-right") => "2px",
        ("textarea", "padding-left" | "padding-right") => "2px",
        ("button" | "input" | "iframe", "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width") => "2px",
        ("button" | "input" | "iframe", "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style") => "inset",
        ("textarea" | "select", "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width") => "1px",
        ("textarea" | "select", "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style") => "solid",
        ("button" | "input" | "select", "box-sizing") => "border-box",
        ("textarea", "overflow-x" | "overflow-y") => "auto",
        ("hr", "margin-top" | "margin-bottom") => "0.5em",
        ("hr", "border-top-width" | "border-bottom-width") => "1px",
        ("hr", "border-top-style" | "border-bottom-style") => "inset",
        ("td" | "th", "padding-top" | "padding-right" | "padding-bottom" | "padding-left") => "1px",
        ("fieldset", "margin-left" | "margin-right" | "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width") => "2px",
        ("fieldset", "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style") => "groove",
        ("dialog", "position") => "absolute",
        ("pre" | "textarea", "white-space") => "pre",
        ("center" | "th" | "button", "text-align") => "center",
        _ => return None,
    })
}

impl Style {
    fn get(&self, k: &str) -> Option<&str> {
        self.p.get(k).map(String::as_str).filter(|v| !matches!(*v, "initial" | "unset" | "revert" | "inherit")).or_else(|| if self.p.get(k).is_some_and(|v| v == "initial" || v == "unset") { None } else { own(&self.name, k) })
    }
    fn is(&self, k: &str, v: &str) -> bool {
        self.get(k) == Some(v)
    }
    fn display(&self) -> &str {
        self.p.get("display").map_or("inline", String::as_str)
    }
    fn sides(&self, k: &str, tail: &str, of: f64, view: (f64, f64)) -> [f64; 4] {
        ["top", "right", "bottom", "left"].map(|s| {
            let name = if tail.is_empty() { alloc::format!("{k}-{s}") } else { alloc::format!("{k}-{s}-{tail}") };
            if tail == "width" && self.get(&alloc::format!("{k}-{s}-style")).is_none_or(|v| v == "none" || v == "hidden") {
                return 0.0;
            }
            match self.get(&name) {
                Some("medium") => 3.0,
                Some("thin" | "hairline") => 1.0,
                Some("thick") => 5.0,
                Some(v) => length(v, self.size, Some(of), view).unwrap_or(0.0),
                None if tail == "width" => 3.0,
                None => 0.0,
            }
        })
    }
    fn ascent(&self) -> f64 {
        self.size * if self.ahem { 0.8 } else { 0.9 }
    }
    fn descent(&self) -> f64 {
        self.size * if self.ahem { 0.2 } else { 0.25 }
    }
    fn height(&self) -> f64 {
        self.line.unwrap_or(self.ascent() + self.descent())
    }
    fn letter(&self, c: char) -> f64 {
        if matches!(c, '\u{200b}' | '\u{ad}' | '\u{200d}') { 0.0 } else { self.size * if self.ahem { 1.0 } else { 0.5 } }
    }
    fn wide(&self, t: &str) -> f64 {
        t.chars().map(|c| self.letter(c)).sum()
    }
    fn positioned(&self) -> bool {
        self.get("position").is_some_and(|v| v != "static") || self.get("transform").is_some_and(|v| v != "none")
    }
    fn away(&self) -> bool {
        matches!(self.get("position"), Some("absolute" | "fixed"))
    }
    fn scroller(&self) -> bool {
        [self.get("overflow-x"), self.get("overflow-y")].iter().any(|v| matches!(v, Some("auto" | "scroll" | "hidden" | "overlay")))
    }
}

/// Two margins that touch are one.
fn joined(a: f64, b: f64) -> f64 {
    a.max(b).max(0.0) + a.min(b).min(0.0)
}

impl Work<'_> {
    fn style(&mut self, el: Node, up: &Style) -> Style {
        let mut p = self.t.all_props(el);
        // (A picture that is a button has the shape of a picture.)
        let picture = self.t.local_name(el) == "input" && self.t.attr_text(el, "type").is_some_and(|t| t.eq_ignore_ascii_case("image"));
        let name: Rc<str> = if picture { "img" } else { self.t.local_name(el) }.into();
        let one = |p: &Props, k: &str| p.get(k).cloned().filter(|v| v != "inherit" && v != "unset").or_else(|| if p.contains_key(k) { None } else { own(&name, k).map(String::from) });
        let size = one(&p, "font-size").and_then(|v| match v.as_str() {
            "medium" | "initial" => Some(16.0),
            "small" => Some(13.0),
            "large" => Some(18.0),
            "x-large" => Some(24.0),
            "smaller" => Some(up.size / 1.2),
            "larger" => Some(up.size * 1.2),
            v => length(v, up.size, Some(up.size), self.view),
        });
        let size = size.unwrap_or(up.size);
        // (A width that is inherited is the length above, also where the border above is not drawn: CSS Borders 4.)
        for s in ["top", "right", "bottom", "left"] {
            let k = alloc::format!("border-{s}-width");
            if p.get(&k).is_some_and(|v| v.eq_ignore_ascii_case("inherit")) {
                let w = match up.p.get(&k).map(String::as_str) {
                    None | Some("medium" | "initial" | "unset" | "inherit") => 3.0,
                    Some("thin" | "hairline") => 1.0,
                    Some("thick") => 5.0,
                    Some(v) => length(v, up.size, None, self.view).unwrap_or(3.0),
                };
                p.insert(k, alloc::format!("{w}px"));
            }
            for k in [alloc::format!("padding-{s}"), alloc::format!("margin-{s}")] {
                if p.get(&k).is_some_and(|v| v.eq_ignore_ascii_case("inherit")) {
                    let v = up.p.get(&k).map(String::as_str).filter(|v| !matches!(*v, "initial" | "unset" | "inherit"));
                    let v = match v {
                        None => "0px".into(),
                        Some(v) if v.contains('%') || v == "auto" => v.to_string(),
                        Some(v) => length(v, up.size, None, self.view).map_or_else(|| v.to_string(), |n| alloc::format!("{n}px")),
                    };
                    p.insert(k, v);
                }
            }
        }
        let line = match one(&p, "line-height").as_deref() {
            Some("normal" | "initial") => None,
            Some(v) => v.parse::<f64>().ok().map(|k| k * size).or_else(|| length(v, size, Some(size), self.view)),
            None => up.line.map(|l| l / up.size * size),
        };
        let ahem = one(&p, "font-family").map_or(up.ahem, |v| v.to_ascii_lowercase().contains("ahem"));
        let space = match one(&p, "white-space").as_deref() {
            Some("nowrap") => 1,
            Some("pre") => 2,
            Some("pre-wrap" | "break-spaces") => 3,
            Some("pre-line") => 4,
            Some(_) => 0,
            None => up.space,
        };
        let align = match one(&p, "text-align").as_deref() {
            Some("center" | "-webkit-center") => 1,
            Some("right" | "end") => 2,
            Some(_) => 0,
            None => up.align,
        };
        let seen = one(&p, "visibility").map_or(up.seen, |v| v == "visible" || v == "initial");
        let touched = one(&p, "pointer-events").map_or(up.touched, |v| v != "none");
        let rtl = one(&p, "direction").map_or_else(|| self.t.attr_text(el, "dir").map_or(up.rtl, |d| d.eq_ignore_ascii_case("rtl")), |v| v == "rtl");
        let shown = self.t.display_of(el, p.get("display").map(String::as_str));
        let mut shown = if shown == "inherit" { up.display().to_string() } else { shown };
        if matches!(p.get("position").map(String::as_str), Some("absolute" | "fixed")) || p.get("float").is_some_and(|f| f == "left" || f == "right") {
            shown = match shown.as_str() {
                "inline" | "inline-block" => "block".into(),
                "inline-flex" => "flex".into(),
                _ => shown,
            };
        }
        p.insert("display".into(), shown);
        Style { p: Rc::new(p), name, size, line, ahem, space, align, seen, touched, rtl }
    }

    /// The children as they are shown: shadow trees and slots count.
    fn children(&self, el: Node) -> Vec<Node> {
        let mut l = self.t.shown_children(el);
        // (The button of a list is not among its lines.)
        if self.t.local_name(el) == "select" {
            if let Some(i) = l.iter().position(|&x| self.t.kind(x) == Some(NodeKind::Element)).filter(|&i| self.t.local_name(l[i]) == "button") {
                l.remove(i);
            }
        }
        l
    }

    /// Sizes of what is not made of children: width and height of the content.
    fn natural(&self, el: Node, s: &Style) -> Option<(f64, f64)> {
        let n = |k: &str| self.t.attr_text(el, k).and_then(|v| v.trim().trim_end_matches("px").parse::<f64>().ok());
        Some(match &*s.name {
            "img" => {
                let (w, h) = self.t.picture_size(el).unwrap_or((0.0, 0.0));
                match (n("width"), n("height")) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, if w > 0.0 { a * h / w } else { h }),
                    (None, Some(b)) => (if h > 0.0 { b * w / h } else { w }, b),
                    _ => (w, h),
                }
            }
            "svg" => {
                let view: Vec<f64> = self.t.attr_text(el, "viewBox").map(|v| v.split([' ', ',']).filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
                let (w, h) = (n("width"), n("height"));
                match view.as_slice() {
                    [_, _, a, b] if *a > 0.0 && *b > 0.0 => match (w, h) {
                        (Some(w), None) => (w, w * b / a),
                        (None, Some(h)) => (h * a / b, h),
                        (None, None) => (300.0, 300.0 * b / a),
                        (Some(w), Some(h)) => (w, h),
                    },
                    _ => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
                }
            }
            "video" if self.t.picture_size(el).is_some() => {
                let (w, h) = self.t.picture_size(el).unwrap_or((300.0, 150.0));
                (n("width").unwrap_or(w), n("height").unwrap_or(h))
            }
            "iframe" | "canvas" | "video" | "embed" => (n("width").unwrap_or(300.0), n("height").unwrap_or(150.0)),
            "object" if self.t.attr_text(el, "data").is_some() => (n("width").unwrap_or(300.0), n("height").unwrap_or(150.0)),
            "audio" => (300.0, 54.0),
            "input" => match self.t.attr_text(el, "type").unwrap_or_default().to_ascii_lowercase().as_str() {
                "checkbox" | "radio" => (9.0, 9.0),
                "button" | "submit" | "reset" => (s.wide(&self.t.attr_text(el, "value").unwrap_or_default()) + 8.0, s.height()),
                "range" => (121.0, 12.0),
                "image" => (0.0, 0.0),
                _ => (n("size").map_or(145.0, |k| k * s.size / 2.0), s.height().max(15.0)),
            },
            "textarea" => (n("cols").unwrap_or(20.0) * s.size / 2.0 + 44.0, n("rows").unwrap_or(2.0) * 15.0),
            "select" => (n("size").map_or(22.0, |_| 22.0) + 20.0, n("size").map_or(17.0, |k| k.max(1.0) * 17.0)),
            "meter" | "progress" => (if &*s.name == "meter" { 80.0 } else { 160.0 }, 16.0),
            _ => return None,
        })
    }

    fn push(&mut self, el: Node, p: Place) -> usize {
        self.out.push((el, p));
        self.out.len() - 1
    }
    fn shift(&mut self, from: usize, run: usize, dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for (_, p) in &mut self.out[from..] {
            for r in &mut p.rects {
                r.x += dx;
                r.y += dy;
            }
            if let Some(c) = &mut p.corners {
                c.iter_mut().for_each(|q| *q = (q.0 + dx, q.1 + dy));
            }
        }
        for r in &mut self.runs[run..] {
            r.at.x += dx;
            r.at.y += dy;
        }
    }

    /// A box and all in it, bent by its `transform` (counted from its own corner): what is told is the rectangle around each
    /// bent rectangle (as `getBoundingClientRect` wants it).
    fn turn(&mut self, from: usize, run: usize, m: [f64; 6]) {
        let Some((x0, y0)) = self.out.get(from).and_then(|(_, p)| p.rects.first()).map(|r| (r.x, r.y)) else { return };
        let bend = |c: [(f64, f64); 4]| c.map(|(x, y)| {
            let (u, v) = (x - x0, y - y0);
            (m[0] * u + m[2] * v + m[4] + x0, m[1] * u + m[3] * v + m[5] + y0)
        });
        let corners = |r: &Rect| [(r.x, r.y), (r.x + r.w, r.y), (r.x + r.w, r.y + r.h), (r.x, r.y + r.h)];
        let around = |c: &[(f64, f64); 4]| {
            let (a, b) = (c.iter().map(|p| p.0).fold(f64::MAX, f64::min), c.iter().map(|p| p.1).fold(f64::MAX, f64::min));
            let (e, f) = (c.iter().map(|p| p.0).fold(f64::MIN, f64::max), c.iter().map(|p| p.1).fold(f64::MIN, f64::max));
            Rect { x: a, y: b, w: e - a, h: f - b }
        };
        for (_, p) in &mut self.out[from..] {
            if p.rects.len() == 1 {
                // (A box bent twice: its own corners are bent again, not the rectangle around them.)
                if p.unbent.is_none() {
                    p.unbent = Some((p.rects[0].w, p.rects[0].h));
                }
                let c = bend(p.corners.unwrap_or_else(|| corners(&p.rects[0])));
                p.corners = Some(c);
                p.rects[0] = around(&c);
            } else {
                p.rects.iter_mut().for_each(|r| *r = around(&bend(corners(r))));
            }
        }
        for r in &mut self.runs[run..] {
            r.at = around(&bend(corners(&r.at)));
        }
    }

    /// The width that the content would like to have.
    fn wish(&mut self, el: Node, s: &Style) -> f64 {
        if let Some(n) = self.natural(el, s) {
            return n.0;
        }
        self.depth += 1;
        if self.depth > 200 {
            self.depth -= 1;
            return 0.0;
        }
        let (mut best, mut line, mut gap): (f64, f64, f64) = (0.0, 0.0, 0.0);
        let row = matches!(s.display(), "flex" | "inline-flex" | "table-row") && !s.get("flex-direction").is_some_and(|d| d.starts_with("column"));
        for c in self.children(el) {
            match self.t.kind(c) {
                Some(NodeKind::Text | NodeKind::CData) => {
                    let t = self.t.data(c).to_string();
                    if s.space >= 2 {
                        for (i, l) in t.split('\n').enumerate() {
                            if i > 0 {
                                best = best.max(line);
                                line = 0.0;
                            }
                            line += s.wide(l);
                        }
                        continue;
                    }
                    if t.starts_with(SPACES) && line > 0.0 {
                        gap = s.letter(' ');
                    }
                    for (i, w) in t.split(SPACES).filter(|w| !w.is_empty()).enumerate() {
                        line += if i > 0 { s.letter(' ') } else { gap } + s.wide(w);
                        gap = 0.0;
                    }
                    if t.ends_with(SPACES) && line > 0.0 {
                        gap = s.letter(' ');
                    }
                }
                Some(NodeKind::Element) => {
                    let cs = self.style(c, s);
                    if cs.display() == "none" || cs.away() {
                        continue;
                    }
                    if &*cs.name == "br" {
                        best = best.max(line);
                        (line, gap) = (0.0, 0.0);
                        continue;
                    }
                    let w = self.outer_wish(c, &cs);
                    let inside = row || cs.display().starts_with("inline") || cs.display() == "table-cell" || cs.get("float").is_some_and(|f| f != "none");
                    if inside {
                        line += gap + w;
                        gap = 0.0;
                    } else {
                        best = best.max(line).max(w);
                        (line, gap) = (0.0, 0.0);
                    }
                }
                _ => {}
            }
        }
        self.depth -= 1;
        best.max(line)
    }
    fn outer_wish(&mut self, c: Node, cs: &Style) -> f64 {
        let (b, p, m) = (cs.sides("border", "width", 0.0, self.view), cs.sides("padding", "", 0.0, self.view), cs.sides("margin", "", 0.0, self.view));
        let edge = b[1] + b[3] + p[1] + p[3];
        let own = cs.get("width").filter(|_| cs.display() != "inline" || self.natural(c, cs).is_some()).and_then(|v| length(v, cs.size, None, self.view));
        let w = match own {
            Some(w) if cs.is("box-sizing", "border-box") => w.max(edge),
            Some(w) => w + edge,
            None => self.wish(c, cs) + edge,
        };
        let limit = |k: &str| cs.get(k).and_then(|v| length(v, cs.size, None, self.view)).map(|v| if cs.is("box-sizing", "border-box") { v } else { v + edge });
        w.min(limit("max-width").unwrap_or(f64::MAX)).max(limit("min-width").unwrap_or(0.0)) + m[1] + m[3]
    }

    /// Lays a box whose margin edge begins at `at`; gives its border box size and its margins (top, bottom), joined with those of its
    /// first and last children. `fit` = as wide as its content; `given` = a size decided by what is around (width, height).
    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, el: Node, s: &Style, at: (f64, f64), wide: f64, high: Option<f64>, around: &Around, given: Option<(Option<f64>, Option<f64>)>, fit: bool) -> (f64, f64, f64, f64) {
        self.depth += 1;
        if self.depth > 200 {
            self.depth -= 1;
            return (0.0, 0.0, 0.0, 0.0);
        }
        let view = self.view;
        let (b, p, mut m) = (s.sides("border", "width", wide, view), s.sides("padding", "", wide, view), s.sides("margin", "", wide, view));
        let (ex, ey) = (b[1] + b[3] + p[1] + p[3], b[0] + b[2] + p[0] + p[2]);
        let border_box = s.is("box-sizing", "border-box");
        let natural = self.natural(el, s);
        let px = |v: Option<&str>, of: Option<f64>, edge: f64| v.and_then(|v| length(v, s.size, of, view)).map(|v| if border_box { v.max(edge) } else { v + edge });
        let (given_w, given_h) = given.unwrap_or_default();
        let auto = |k: &str| s.get(k) == Some("auto");
        // Size containment: the box is sized as if it were empty, on the contained axes (CSS Containment 2, 3.1; CSS Conditional 5, 7.4).
        let kept = |k: &str, w: &str| s.get(k).is_some_and(|v| v.split_ascii_whitespace().any(|x| x == w));
        let block_kept = (kept("container-type", "size") || kept("contain", "size") || kept("contain", "strict")) && natural.is_none();
        let inline_kept = (block_kept || kept("container-type", "inline-size") || kept("contain", "inline-size")) && natural.is_none();
        let w_own = px(s.get("width"), Some(wide), ex);
        let mut w = match (given_w, w_own) {
            (Some(w), _) | (None, Some(w)) => w,
            _ if natural.is_some() || fit || matches!(s.display(), "table" | "inline-table") || s.is("width", "max-content") || s.is("width", "fit-content") => {
                let k = natural.map(|n| n.0).unwrap_or_else(|| if inline_kept { 0.0 } else { self.wish(el, s) }) + ex;
                if natural.is_some() { k } else { k.min((wide - m[1] - m[3]).max(0.0)) }
            }
            _ => (wide - m[1] - m[3]).max(ex),
        };
        if given_w.is_none() {
            w = w.min(px(s.get("max-width"), Some(wide), ex).unwrap_or(f64::MAX)).max(px(s.get("min-width"), Some(wide), ex).unwrap_or(0.0));
        }
        if given_w.is_none() && !fit && s.display() != "inline-block" {
            let rest = (wide - w - m[1] - m[3]).max(0.0);
            match (auto("margin-left"), auto("margin-right")) {
                (true, true) => (m[3], m[1]) = (rest / 2.0, rest / 2.0),
                (true, false) => m[3] = rest,
                (false, true) => m[1] = rest,
                _ => {}
            }
        }
        let h_own = given_h.or_else(|| px(s.get("height"), high, ey)).or_else(|| natural.map(|n| if s.get("height").is_none() && w_own.is_some() && &*s.name == "img" && n.0 > 0.0 && self.t.attr_text(el, "height").is_none() { (w - ex) * n.1 / n.0 } else { n.1 } + ey));
        let root = el == self.root;
        // (What is written on `body` about overflow is for the window.)
        let of_window = root || (&*s.name == "body" && self.t.parent(el) == Some(self.root) && !self.root_scrolls());
        let scrolls = s.scroller() && !of_window && !matches!(s.display(), "inline" | "table-row");
        let cuts = scrolls || (!of_window && (s.is("overflow-x", "clip") || s.is("overflow-y", "clip")));
        let positioned = s.positioned() || root;
        self.count += 1;
        let order = if positioned || s.get("opacity").is_some_and(|o| o != "1") || s.get("z-index").is_some_and(|z| z != "auto") && given.is_some() {
            let z = s.get("z-index").and_then(|z| z.parse::<i32>().ok()).unwrap_or(0);
            let mut o = around.order.clone();
            o.push((if z < 0 { z } else { z.saturating_add(1) }, self.count));
            o
        } else {
            let mut o = around.order.clone();
            o.push((0, self.count));
            o
        };
        let inner_order = if positioned || order.last().is_some_and(|x| x.0 != 0) { order.clone() } else { around.order.clone() };
        let (first, run) = (self.out.len(), self.runs.len());
        let x = at.0 + m[3];
        let y = at.1;
        self.push(el, Place { rects: alloc::vec![Rect { x, y, w, h: 0.0 }], border: b, padding: p, up: around.up, fixed: around.fixed, scrolls, cuts, inline: false, extent: (0.0, 0.0), order, seen: s.seen, touched: s.touched, unbent: None, corners: None, margin: m });
        let within = Around { up: if scrolls { Some(el) } else { around.up }, fixed: around.fixed, order: inner_order };
        if positioned {
            self.waiting.push(Vec::new());
        }
        let content = (x + b[3] + p[3], y + b[0] + p[0]);
        let cw = (w - ex).max(0.0);
        let ch = h_own.map(|h| (h - ey).max(0.0));
        // Margins of the first and last children go through when nothing is between.
        let apart = scrolls || cuts || fit || given.is_some() || root || !matches!(s.display(), "block" | "list-item");
        let open = (!apart && b[0] + p[0] == 0.0, !apart && b[2] + p[2] == 0.0 && h_own.is_none());
        let (mut high_in, top, bottom) = if natural.is_some() { (natural.map_or(0.0, |n| n.1), 0.0, 0.0) } else { self.inside(el, s, content, cw, ch.or(if s.get("height").is_some_and(|v| v.ends_with('%')) { None } else { ch }), &within, open) };
        if open.0 && top != 0.0 {
            m[0] = joined(m[0], top);
        }
        if open.1 {
            m[2] = joined(m[2], bottom);
        } else {
            high_in += bottom;
        }
        let mut h = h_own.unwrap_or(if block_kept { ey } else { high_in + ey });
        if given_h.is_none() {
            h = h.min(px(s.get("max-height"), high, ey).unwrap_or(f64::MAX)).max(px(s.get("min-height"), high, ey).unwrap_or(0.0));
        }
        if let Some((_, q)) = self.out.get_mut(first) {
            q.rects[0].h = h;
            q.extent = ((w - b[1] - b[3]).max(0.0), (h - b[0] - b[2]).max(high_in + p[0] + p[2]));
        }
        // (The `::before` and `::after` blocks are not laid out here; what a scroller can scroll counts them, below the rest.)
        if scrolls {
            let (mut wide_, mut high_) = (0.0f64, 0.0);
            for which in ["::before", "::after"] {
                if let Some((pw, ph)) = self.t.pseudo_block(el, which) {
                    wide_ = wide_.max(length(&pw, s.size, Some(cw), self.view).unwrap_or(0.0));
                    high_ += length(&ph, s.size, None, self.view).unwrap_or(0.0);
                }
            }
            if let Some((_, q)) = self.out.get_mut(first).filter(|_| wide_ > 0.0 || high_ > 0.0) {
                q.extent = (q.extent.0.max(wide_ + p[1] + p[3]), q.extent.1.max(high_in + high_ + p[0] + p[2]));
            }
        }
        if &*s.name == "select" && self.t.is_open(el) {
            // The list that the page draws (`::picker(select)`), under its button, over everything.
            let over = Around { up: None, fixed: around.fixed, order: alloc::vec![(i32::MAX, self.count)] };
            self.inside(el, s, (x, y + h), w.max(120.0), None, &over, (false, false));
        }
        if positioned {
            let mine = self.waiting.pop().unwrap_or_default();
            let cb = Rect { x: x + b[3], y: y + b[0], w: w - b[1] - b[3], h: h - b[0] - b[2] };
            for v in mine {
                if v.fixed && !s.get("transform").is_some_and(|t| t != "none") {
                    if let Some(l) = self.waiting.first_mut() {
                        l.push(v);
                    }
                } else {
                    self.place(v, cb, if scrolls { Some(el) } else { around.up }, around.fixed);
                }
            }
        }
        // Relative: moved with everything inside.
        let mut by = (0.0, 0.0);
        if s.is("position", "relative") {
            let side = |k: &str, of: Option<f64>| s.get(k).and_then(|v| length(v, s.size, of, view));
            by = (side("left", Some(wide)).or_else(|| side("right", Some(wide)).map(|v| -v)).unwrap_or(0.0), side("top", high).or_else(|| side("bottom", high).map(|v| -v)).unwrap_or(0.0));
        }
        // (What is not flat, or not understood here, only moves, as before.)
        // (`translate`, `rotate` and `scale` come before `transform`, in this order.)
        let mut whole = String::new();
        for (k, f) in [("translate", "translate"), ("rotate", "rotate"), ("scale", "scale")] {
            if let Some(v) = s.get(k).filter(|v| *v != "none") {
                let v: Vec<&str> = v.split_whitespace().collect();
                if !(k == "rotate" && v.len() > 1) {
                    whole.push_str(&alloc::format!("{f}({}) ", v.join(", ")));
                }
            }
        }
        if let Some(t) = s.get("transform").filter(|t| *t != "none") {
            whole.push_str(t);
        }
        let turned = (!whole.is_empty()).then_some(whole.as_str()).map(|t| turned_by(t, s.get("transform-origin"), s.size, (w, h), view).unwrap_or_else(|| {
            let v = moved_by(t, s.size, (w, h), view);
            [1.0, 0.0, 0.0, 1.0, v.0, v.1]
        }));
        if let Some(m) = turned.filter(|m| m[..4] == [1.0, 0.0, 0.0, 1.0]) {
            by = (by.0 + m[4], by.1 + m[5]);
        }
        self.shift(first, run, by.0, by.1);
        if let Some(m) = turned.filter(|m| m[..4] != [1.0, 0.0, 0.0, 1.0]) {
            self.turn(first, run, m);
        }
        self.depth -= 1;
        (w, h, m[0], m[2])
    }
    fn root_scrolls(&mut self) -> bool {
        let p = self.t.all_props(self.root);
        ["overflow-x", "overflow-y"].iter().any(|k| p.get(*k).is_some_and(|v| v != "visible"))
    }

    /// `position: absolute` and `fixed`: placed when the box they count from is known.
    fn place(&mut self, v: Waiting, cb: Rect, up: Option<Node>, fixed: bool) {
        let s = &v.style;
        let side = |k: &str, of: f64| s.get(k).and_then(|x| length(x, s.size, Some(of), self.view));
        let (l, r, t, b) = (side("left", cb.w), side("right", cb.w), side("top", cb.h), side("bottom", cb.h));
        let m = s.sides("margin", "", cb.w, self.view);
        let w = match (l, r) {
            (Some(l), Some(r)) if s.get("width").is_none_or(|w| w == "auto") && self.natural(v.el, s).is_none() => Some((cb.w - l - r - m[1] - m[3]).max(0.0)),
            _ => None,
        };
        let h = match (t, b) {
            (Some(t), Some(b)) if s.get("height").is_none_or(|h| h == "auto") && self.natural(v.el, s).is_none() => Some((cb.h - t - b - m[0] - m[2]).max(0.0)),
            _ => None,
        };
        let (first, run) = (self.out.len(), self.runs.len());
        let around = Around { up: if v.fixed { None } else { up }, fixed: v.fixed || fixed, order: v.around.order };
        let (bw, bh, ..) = self.block(v.el, s, (0.0, 0.0), cb.w, Some(cb.h), &around, Some((w, h)), true);
        let centre = |a: &str, b: &str, room: f64| if s.is(a, "auto") && s.is(b, "auto") { (room / 2.0).max(0.0) } else { 0.0 };
        let x = match (l, r) {
            (Some(l), Some(r)) => cb.x + l + centre("margin-left", "margin-right", cb.w - l - r - bw),
            (Some(l), _) => cb.x + l,
            (None, Some(r)) => cb.x + cb.w - r - bw - m[1] - m[3],
            _ => v.at.0,
        };
        let y = match (t, b) {
            (Some(t), Some(b)) => cb.y + t + m[0] + centre("margin-top", "margin-bottom", cb.h - t - b - bh),
            (Some(t), _) => cb.y + t + m[0],
            (None, Some(b)) => cb.y + cb.h - b - bh - m[2],
            _ => v.at.1 + m[0],
        };
        self.shift(first, run, x, y);
    }

    /// The content of a box: its height, and the margins that go through its top and its bottom.
    fn inside(&mut self, el: Node, s: &Style, at: (f64, f64), wide: f64, high: Option<f64>, around: &Around, open: (bool, bool)) -> (f64, f64, f64) {
        // (A flexible box or a grid with nothing but text is laid out as a block of text.)
        let only_text = matches!(s.display(), "flex" | "inline-flex" | "grid" | "inline-grid") && {
            let mut c = self.t.first_child(el);
            let mut letters = false;
            while let Some(x) = c {
                if self.t.kind(x) == Some(NodeKind::Element) {
                    letters = false;
                    break;
                }
                letters |= !self.t.data(x).trim().is_empty();
                c = self.t.next_sibling(x);
            }
            letters
        };
        match s.display() {
            _ if only_text => {}
            "flex" | "inline-flex" => return (self.row(el, s, at, wide, high, around), 0.0, 0.0),
            "grid" | "inline-grid" => return (self.grid(el, s, at, wide, around), 0.0, 0.0),
            "table" | "inline-table" => return (self.table(el, s, at, wide, around), 0.0, 0.0),
            _ => {}
        }
        let mut items = Vec::new();
        self.items(el, s, wide, high, around, &mut items, at);
        let mut y = at.1;
        // The margin that waits below the last box, the one that went through the top.
        let (mut margin, mut top, mut begun) = (0.0, 0.0, false);
        let mut line: Vec<Item> = Vec::new();
        let mut opened: Vec<(Node, Style)> = Vec::new();
        let mut floats: (f64, f64, f64) = (0.0, 0.0, 0.0);
        for it in items {
            let Item::Block(c, cs) = it else {
                match &it {
                    Item::Open(n, st, _) => opened.push((*n, st.clone())),
                    Item::Close(..) => {
                        opened.pop();
                    }
                    _ => {}
                }
                line.push(it);
                continue;
            };
            let has = line.iter().any(|i| !matches!(i, Item::Space { .. } | Item::Open(..) | Item::Close(..)));
            if has {
                y += margin;
                margin = 0.0;
                begun = true;
            }
            y += self.lines(core::mem::take(&mut line), s, (at.0, y), wide, around);
            if cs.away() {
                let fixed = cs.is("position", "fixed");
                let k = if fixed { 0 } else { self.waiting.len() - 1 };
                let v = Waiting { el: c, at: (at.0, y + margin), style: cs, around: around.clone(), fixed };
                self.waiting[k].push(v);
                continue;
            }
            if cs.get("float").is_some_and(|f| f == "left" || f == "right") {
                let (first, run) = (self.out.len(), self.runs.len());
                let mg = cs.sides("margin", "", wide, self.view);
                let (w, h, ..) = self.block(c, &cs, (0.0, 0.0), wide, high, around, None, true);
                let full = w + mg[1] + mg[3];
                if floats.0 + floats.1 + full > wide && floats.0 + floats.1 > 0.0 {
                    y += floats.2;
                    floats = (0.0, 0.0, 0.0);
                }
                let x = if cs.is("float", "left") { at.0 + floats.0 } else { at.0 + wide - floats.1 - full };
                self.shift(first, run, x, y + margin + mg[0]);
                if cs.is("float", "left") { floats.0 += full } else { floats.1 += full }
                floats.2 = floats.2.max(h + mg[0] + mg[2]);
                continue;
            }
            if cs.get("clear").is_some_and(|v| v != "none") && floats.2 > 0.0 {
                y += floats.2;
                floats = (0.0, 0.0, 0.0);
            }
            let (first, run) = (self.out.len(), self.runs.len());
            let waits: Vec<usize> = self.waiting.iter().map(Vec::len).collect();
            let (_, h, mt, mb) = self.block(c, &cs, (at.0, y), wide, high, around, None, false);
            let gap = joined(margin, mt);
            let edge = self.out.get(first).is_some_and(|q| q.1.border[0] + q.1.border[2] + q.1.padding[0] + q.1.padding[2] > 0.0);
            let down = if !begun && open.0 {
                top = joined(top, gap);
                0.0
            } else {
                gap
            };
            self.shift(first, run, 0.0, down);
            for (l, n) in self.waiting.iter_mut().zip(&waits) {
                for v in l.iter_mut().skip(*n) {
                    v.at.1 += down;
                }
            }
            if h == 0.0 && !edge {
                // An empty box: its margins join too.
                margin = if !begun && open.0 { 0.0 } else { joined(gap, mb) };
                if !begun && open.0 {
                    top = joined(top, mb);
                }
                continue;
            }
            begun = true;
            y += down + h;
            margin = mb;
        }
        let has = line.iter().any(|i| !matches!(i, Item::Space { .. } | Item::Open(..) | Item::Close(..)));
        if has {
            y += margin;
            margin = 0.0;
        }
        y += self.lines(line, s, (at.0, y), wide, around);
        // (The usual `::after { clear: both }` too.)
        if floats.2 > 0.0 && (!matches!(s.display(), "block" | "list-item") || s.scroller() || el == self.root || self.t.clears_after(el)) {
            y = y.max(at.1 + floats.2);
        }
        let h = y - at.1;
        if open.1 { (h, top, margin) } else { (h + margin.max(if h + margin < 0.0 { 0.0 } else { margin }), top, 0.0) }
    }

    /// The content as a row of words and boxes.
    #[allow(clippy::too_many_arguments)]
    fn items(&mut self, el: Node, s: &Style, wide: f64, high: Option<f64>, around: &Around, out: &mut Vec<Item>, at: (f64, f64)) {
        for c in self.children(el) {
            match self.t.kind(c) {
                Some(NodeKind::Text | NodeKind::CData) => {
                    let t = self.t.data(c).to_string();
                    let mut from = 0;
                    let mut word = (0usize, 0.0);
                    let mut k = 0;
                    let flush = |out: &mut Vec<Item>, word: &mut (usize, f64), k: usize| {
                        if k > word.0 {
                            out.push(Item::Word { node: c, from: word.0, to: k, w: word.1, style: s.clone() });
                        }
                        word.1 = 0.0;
                    };
                    for ch in t.chars() {
                        let n = ch.len_utf16();
                        if ch == '\n' && s.space >= 2 {
                            flush(out, &mut word, k);
                            out.push(Item::Break(c, s.clone()));
                            word.0 = k + n;
                        } else if SPACES.contains(&ch) && (s.space < 2 || s.space >= 3) {
                            flush(out, &mut word, k);
                            out.push(Item::Space { node: c, at: k, w: s.letter(' '), style: s.clone() });
                            word.0 = k + n;
                        } else {
                            word.1 += s.letter(ch);
                        }
                        k += n;
                        from = k;
                    }
                    flush(out, &mut word, from);
                }
                Some(NodeKind::Element) => {
                    let cs = self.style(c, s);
                    match cs.display() {
                        "none" => continue,
                        "contents" => {
                            self.items(c, &cs, wide, high, around, out, at);
                            continue;
                        }
                        _ => {}
                    }
                    if &*cs.name == "br" {
                        out.push(Item::Break(c, cs));
                        continue;
                    }
                    let replaced = self.natural(c, &cs).is_some();
                    let d = cs.display();
                    if cs.away() || cs.get("float").is_some_and(|f| f != "none") || !(d.starts_with("inline") || d == "ruby") {
                        out.push(Item::Block(c, cs));
                    } else if d == "inline" && !replaced {
                        let (b, p, m) = (cs.sides("border", "width", wide, self.view), cs.sides("padding", "", wide, self.view), cs.sides("margin", "", wide, self.view));
                        out.push(Item::Open(c, cs.clone(), m[3]));
                        let i = out.len();
                        out.push(Item::Word { node: c, from: 0, to: 0, w: b[3] + p[3], style: cs.clone() });
                        if b[3] + p[3] == 0.0 {
                            out.remove(i);
                        }
                        self.depth += 1;
                        if self.depth < 200 {
                            self.items(c, &cs, wide, high, around, out, at);
                        }
                        self.depth -= 1;
                        if b[1] + p[1] > 0.0 {
                            out.push(Item::Word { node: c, from: 0, to: 0, w: b[1] + p[1], style: cs.clone() });
                        }
                        out.push(Item::Close(m[1]));
                    } else {
                        let (first, first_run) = (self.out.len(), self.runs.len());
                        let m = cs.sides("margin", "", wide, self.view);
                        let (w, h, mt, mb) = self.block(c, &cs, (0.0, 0.0), wide, high, around, None, true);
                        self.shift(first, first_run, 0.0, mt);
                        let align = match cs.get("vertical-align") {
                            Some("top" | "text-top") => 1,
                            Some("bottom" | "text-bottom") => 2,
                            Some("middle") => 3,
                            _ => 0,
                        };
                        out.push(Item::Atom { first, first_run, last: self.out.len(), last_run: self.runs.len(), w: w + m[1] + m[3], h: h + mt + mb, align, style: cs });
                    }
                }
                _ => {}
            }
        }
    }

    /// Breaks a row of things into lines; gives their height.
    fn lines(&mut self, items: Vec<Item>, s: &Style, at: (f64, f64), wide: f64, around: &Around) -> f64 {
        if !items.iter().any(|i| !matches!(i, Item::Space { .. })) {
            return 0.0;
        }
        let mut y = at.1;
        // (element, its style, where its part of this line begins)
        let mut open: Vec<(Node, Style, f64)> = Vec::new();
        let mut line: Vec<(usize, f64)> = Vec::new();
        let (mut x, mut begun) = (0.0, false);
        let mut i = 0;
        let mut trailing = 0.0;
        while i <= items.len() {
            let it = items.get(i);
            let width = match it {
                Some(Item::Word { w, .. } | Item::Atom { w, .. }) => *w,
                _ => 0.0,
            };
            // A word is glued to what comes right after it.
            let mut rest = width;
            for next in items.get(i + 1..).unwrap_or_default() {
                match (it, next) {
                    (Some(Item::Word { .. }), Item::Word { w, .. }) => rest += w,
                    (_, Item::Open(..) | Item::Close(..)) => {}
                    _ => break,
                }
            }
            let soft = matches!(it, Some(Item::Word { style, .. } | Item::Atom { style, .. }) if style.space == 0 || style.space >= 3) && s.space != 1 && s.space != 2;
            let wrap = begun && soft && x + rest > wide + 0.01 && line.iter().any(|(k, _)| matches!(items[*k], Item::Space { .. } | Item::Atom { .. }));
            let end = it.is_none() || wrap || matches!(it, Some(Item::Break(..)));
            if end {
                if let Some(Item::Break(..)) = it {
                    line.push((i, x));
                }
                let h = self.line(&items, &line, &mut open, s, (at.0, y), wide, x - trailing, around, begun || matches!(it, Some(Item::Break(..))));
                y += h;
                line.clear();
                (x, begun, trailing) = (0.0, false, 0.0);
                if !wrap {
                    i += 1;
                }
                continue;
            }
            match it {
                Some(Item::Space { w, style, .. }) => {
                    let keep = style.space == 3;
                    if !begun && !keep || (trailing > 0.0 && !keep) {
                        i += 1;
                        continue;
                    }
                    line.push((i, x));
                    x += w;
                    trailing = if keep { 0.0 } else { *w };
                }
                Some(Item::Open(_, _, m)) => {
                    x += m;
                    line.push((i, x));
                }
                Some(Item::Close(m)) => {
                    line.push((i, x));
                    x += m;
                }
                Some(_) => {
                    line.push((i, x));
                    x += width;
                    (begun, trailing) = (true, 0.0);
                }
                None => {}
            }
            i += 1;
        }
        y - at.1
    }
    /// One line: where everything in it goes. Gives its height.
    #[allow(clippy::too_many_arguments)]
    fn line(&mut self, items: &[Item], line: &[(usize, f64)], open: &mut Vec<(Node, Style, f64)>, s: &Style, at: (f64, f64), wide: f64, used: f64, around: &Around, full: bool) -> f64 {
        let half = |st: &Style| (st.height() - st.ascent() - st.descent()) / 2.0;
        let (mut up, mut down) = if full { (s.ascent() + half(s), s.descent() + half(s)) } else { (0.0, 0.0) };
        let mut tall: f64 = 0.0;
        for (k, _) in line {
            match &items[*k] {
                Item::Word { style, .. } | Item::Break(_, style) => (up, down) = (up.max(style.ascent() + half(style)), down.max(style.descent() + half(style))),
                Item::Atom { h, align: 0, .. } => up = up.max(*h),
                Item::Atom { h, align: 3, style, .. } => (up, down) = (up.max(h / 2.0 + style.size / 4.0), down.max(h / 2.0 - style.size / 4.0)),
                Item::Atom { h, .. } => tall = tall.max(*h),
                _ => {}
            }
        }
        let height = (up + down).max(tall);
        let base = at.1 + up;
        let free = (wide - used).max(0.0);
        let left = at.0
            + match (s.align, s.rtl) {
                (1, _) => free / 2.0,
                (2, _) | (0, true) => free,
                _ => 0.0,
            };
        for o in open.iter_mut() {
            o.2 = left;
        }
        let mut done: Vec<(Node, Style, f64, f64)> = Vec::new();
        for (k, x) in line {
            let x = left + x;
            match &items[*k] {
                Item::Open(n, st, _) => open.push((*n, st.clone(), x)),
                Item::Close(..) => {
                    if let Some((n, st, from)) = open.pop() {
                        done.push((n, st, from, x));
                    }
                }
                Item::Word { node, from, to, w, style } if to > from => self.runs.push(Run { node: *node, from: *from, to: *to, at: Rect { x, y: base - style.ascent(), w: *w, h: style.ascent() + style.descent() } }),
                Item::Space { node, at: k, w, style } => self.runs.push(Run { node: *node, from: *k, to: *k + 1, at: Rect { x, y: base - style.ascent(), w: if x + w > left + used + 0.01 { 0.0 } else { *w }, h: style.ascent() + style.descent() } }),
                Item::Break(n, st) if self.t.kind(*n) == Some(NodeKind::Element) => done.push((*n, st.clone(), x, x)),
                Item::Atom { first, first_run, last, last_run, h, align, style, .. } => {
                    let y = match align {
                        1 => at.1,
                        2 => at.1 + height - h,
                        3 => base - h / 2.0 - style.size / 4.0,
                        _ => base - h,
                    };
                    for (_, p) in &mut self.out[*first..*last] {
                        for r in &mut p.rects {
                            r.x += x;
                            r.y += y;
                        }
                        if let Some(c) = &mut p.corners {
                            c.iter_mut().for_each(|q| *q = (q.0 + x, q.1 + y));
                        }
                    }
                    for r in &mut self.runs[*first_run..*last_run] {
                        r.at.x += x;
                        r.at.y += y;
                    }
                }
                _ => {}
            }
        }
        if !line.is_empty() {
            for o in open.iter() {
                done.push((o.0, o.1.clone(), o.2, left + used));
            }
        }
        for (n, st, from, to) in done {
            let (b, p) = (st.sides("border", "width", wide, self.view), st.sides("padding", "", wide, self.view));
            let r = Rect { x: from, y: base - st.ascent() - b[0] - p[0], w: (to - from).max(0.0), h: st.ascent() + st.descent() + b[0] + b[2] + p[0] + p[2] };
            match self.out.iter_mut().rev().find(|o| o.0 == n && o.1.inline) {
                Some((_, q)) => q.rects.push(r),
                None => {
                    self.count += 1;
                    let mut order = around.order.clone();
                    order.push((if st.positioned() { st.get("z-index").and_then(|z| z.parse::<i32>().ok()).map_or(1, |z| if z < 0 { z } else { z + 1 }) } else { 0 }, self.count));
                    self.push(n, Place { rects: alloc::vec![r], border: b, padding: p, up: around.up, fixed: around.fixed, inline: true, order, seen: st.seen, touched: st.touched, ..Place::default() });
                }
            }
        }
        height
    }

    fn boxes(&mut self, el: Node, s: &Style, at: (f64, f64), around: &Around) -> Vec<(Node, Style)> {
        let mut out = Vec::new();
        for c in self.children(el) {
            if self.t.kind(c) != Some(NodeKind::Element) {
                continue;
            }
            let cs = self.style(c, s);
            match cs.display() {
                "none" => {}
                "contents" => out.extend(self.boxes(c, &cs, at, around)),
                _ if cs.away() => {
                    let fixed = cs.is("position", "fixed");
                    let k = if fixed { 0 } else { self.waiting.len() - 1 };
                    self.waiting[k].push(Waiting { el: c, at, style: cs, around: around.clone(), fixed });
                }
                _ => out.push((c, cs)),
            }
        }
        out
    }

    /// A flexible box.
    fn row(&mut self, el: Node, s: &Style, at: (f64, f64), wide: f64, high: Option<f64>, around: &Around) -> f64 {
        let kids = self.boxes(el, s, at, around);
        let column = s.get("flex-direction").is_some_and(|d| d.starts_with("column"));
        let gap = s.get(if column { "row-gap" } else { "column-gap" }).and_then(|g| length(g, s.size, Some(wide), self.view)).unwrap_or(0.0);
        let cross_gap = s.get("row-gap").and_then(|g| length(g, s.size, Some(wide), self.view)).unwrap_or(0.0);
        let num = |st: &Style, k: &str, or: f64| st.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(or);
        if column {
            let mut y = at.1;
            let mut sizes = Vec::new();
            for (i, (c, cs)) in kids.iter().enumerate() {
                if i > 0 {
                    y += gap;
                }
                let (first, run) = (self.out.len(), self.runs.len());
                let m = cs.sides("margin", "", wide, self.view);
                let stretch = !matches!(s.get("align-items"), Some("center" | "start" | "end" | "flex-start" | "flex-end"));
                let (w, h, ..) = self.block(*c, cs, (at.0, 0.0), wide, high, around, if stretch && cs.get("width").is_none() { Some((Some((wide - m[1] - m[3]).max(0.0)), None)) } else { None }, !stretch);
                let dx = match s.get("align-items") {
                    Some("center") => (wide - w - m[1] - m[3]) / 2.0,
                    Some("end" | "flex-end") => wide - w - m[1] - m[3],
                    _ => 0.0,
                };
                self.shift(first, run, dx, y + m[0]);
                sizes.push((first, run));
                y += h + m[0] + m[2];
            }
            let used = y - at.1;
            let room = high.map_or(0.0, |h| h - used);
            let dy = match s.get("justify-content") {
                Some("center") => room / 2.0,
                Some("end" | "flex-end") => room,
                _ => 0.0,
            };
            if let Some((f, r)) = sizes.first() {
                self.shift(*f, *r, 0.0, dy);
            }
            return used;
        }
        let mut lines: Vec<Vec<(Node, Style, f64)>> = alloc::vec![Vec::new()];
        let wraps = s.get("flex-wrap").is_some_and(|w| w.starts_with("wrap"));
        let mut x = 0.0;
        for (c, cs) in kids {
            let m = cs.sides("margin", "", wide, self.view);
            let e = {
                let (b, p) = (cs.sides("border", "width", wide, self.view), cs.sides("padding", "", wide, self.view));
                if cs.is("box-sizing", "border-box") { 0.0 } else { b[1] + b[3] + p[1] + p[3] }
            };
            let basis = cs.get("flex-basis").filter(|v| *v != "auto").or(cs.get("width")).and_then(|v| length(v, cs.size, Some(wide), self.view)).map(|v| v + e);
            let w = basis.unwrap_or_else(|| self.outer_wish(c, &cs) - m[1] - m[3]) + m[1] + m[3];
            if wraps && x > 0.0 && x + w > wide + 0.01 {
                lines.push(Vec::new());
                x = 0.0;
            }
            x += w + gap;
            if let Some(l) = lines.last_mut() {
                l.push((c, cs, w));
            }
        }
        let mut y = at.1;
        let one = lines.len() == 1;
        for (i, l) in lines.into_iter().enumerate() {
            if i > 0 {
                y += cross_gap;
            }
            let total: f64 = l.iter().map(|x| x.2).sum::<f64>() + gap * l.len().saturating_sub(1) as f64;
            let free = wide - total;
            let grow: f64 = l.iter().map(|x| num(&x.1, "flex-grow", 0.0)).sum();
            let shrink: f64 = l.iter().map(|x| num(&x.1, "flex-shrink", 1.0) * x.2).sum();
            let mut laid = Vec::new();
            let mut cross: f64 = if one { high.unwrap_or(0.0) } else { 0.0 };
            let room = if grow > 0.0 && free > 0.0 || free < 0.0 { 0.0 } else { free };
            let n = l.len() as f64;
            let (mut x, between) = match s.get("justify-content") {
                Some("center") => (room / 2.0, gap),
                Some("end" | "flex-end") => (room, gap),
                Some("space-between") if n > 1.0 => (0.0, gap + room / (n - 1.0)),
                Some("space-around") => (room / n / 2.0, gap + room / n),
                Some("space-evenly") => (room / (n + 1.0), gap + room / (n + 1.0)),
                _ => (0.0, gap),
            };
            for (c, cs, w) in l {
                let w = if free > 0.0 && grow > 0.0 { w + free * num(&cs, "flex-grow", 0.0) / grow } else if free < 0.0 && shrink > 0.0 { (w + free * num(&cs, "flex-shrink", 1.0) * w / shrink).max(0.0) } else { w };
                let m = cs.sides("margin", "", wide, self.view);
                let (first, run) = (self.out.len(), self.runs.len());
                let (_, h, ..) = self.block(c, &cs, (at.0 + x, y), wide, high, around, Some((Some((w - m[1] - m[3]).max(0.0)), None)), false);
                cross = cross.max(h + m[0] + m[2]);
                laid.push((cs, h, first..self.out.len(), run..self.runs.len()));
                x += w + between;
            }
            // Those without a height of their own are as tall as the row.
            let stretch = s.get("align-items").is_none_or(|a| a == "stretch" || a == "normal");
            for (cs, h, boxes, runs) in laid {
                let m = cs.sides("margin", "", wide, self.view);
                let own = cs.get("align-self").filter(|a| *a != "auto");
                let room = cross - h - m[0] - m[2];
                let dy = m[0] + match own.or(s.get("align-items")) {
                    Some("center") => room / 2.0,
                    Some("end" | "flex-end") => room,
                    _ => 0.0,
                };
                if cs.get("height").is_none_or(|v| v == "auto") && own.map_or(stretch, |a| a == "stretch") {
                    if let Some((_, p)) = self.out.get_mut(boxes.start) {
                        p.rects[0].h = (cross - m[0] - m[2]).max(0.0);
                        p.extent.1 = p.extent.1.max(p.inner().h);
                    }
                }
                for o in &mut self.out[boxes] {
                    o.1.rects.iter_mut().for_each(|r| r.y += dy);
                    if let Some(c) = &mut o.1.corners {
                        c.iter_mut().for_each(|q| q.1 += dy);
                    }
                }
                for r in &mut self.runs[runs] {
                    r.at.y += dy;
                }
            }
            y += cross;
        }
        y - at.1
    }

    fn grid(&mut self, el: Node, s: &Style, at: (f64, f64), wide: f64, around: &Around) -> f64 {
        let kids = self.boxes(el, s, at, around);
        let gap = |k: &str| s.get(k).and_then(|g| length(g, s.size, Some(wide), self.view)).unwrap_or(0.0);
        let (gx, gy) = (gap("column-gap"), gap("row-gap"));
        let mut tracks: Vec<String> = Vec::new();
        let mut rest = s.get("grid-template-columns").unwrap_or("none").to_string();
        while let Some(i) = rest.find("repeat(") {
            let Some((head, tail)) = rest[i + 7..].split_once(')').map(|(a, b)| (a.to_string(), b.to_string())) else { break };
            let (n, what) = head.split_once(',').unwrap_or(("1", "auto"));
            let many = (0..n.trim().parse::<usize>().unwrap_or(1).min(100)).map(|_| what.trim()).collect::<Vec<_>>().join(" ");
            rest = alloc::format!("{}{many}{tail}", &rest[..i]);
        }
        tracks.extend(rest.split_ascii_whitespace().filter(|t| *t != "none").map(String::from));
        if tracks.is_empty() {
            tracks.push("1fr".into());
        }
        let fixed: f64 = tracks.iter().filter_map(|t| length(t, s.size, Some(wide), self.view)).sum::<f64>() + gx * (tracks.len() - 1) as f64;
        let part = |t: &String| t.strip_suffix("fr").and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
        let parts: f64 = tracks.iter().filter(|t| length(t, s.size, Some(wide), self.view).is_none()).map(part).sum();
        let widths: Vec<f64> = tracks.iter().map(|t| length(t, s.size, Some(wide), self.view).unwrap_or_else(|| (wide - fixed).max(0.0) * part(t) / parts.max(1e-9))).collect();
        let mut y = at.1;
        let rows: Vec<f64> = s.get("grid-template-rows").or(s.get("grid-auto-rows")).map(|r| r.split_ascii_whitespace().filter_map(|t| length(t, s.size, None, self.view)).collect()).unwrap_or_default();
        for (i, l) in kids.chunks(widths.len()).enumerate() {
            if i > 0 {
                y += gy;
            }
            let (mut x, mut tall) = (at.0, rows.get(i).copied().unwrap_or(0.0));
            for ((c, cs), w) in l.iter().zip(&widths) {
                let m = cs.sides("margin", "", *w, self.view);
                let (first, run) = (self.out.len(), self.runs.len());
                let given = if cs.get("width").is_none_or(|v| v == "auto") && self.natural(*c, cs).is_none() { Some((Some((w - m[1] - m[3]).max(0.0)), if rows.get(i).is_some() && cs.get("height").is_none() { Some(tall - m[0] - m[2]) } else { None })) } else { None };
                let (_, h, ..) = self.block(*c, cs, (x, y), *w, rows.get(i).copied(), around, given, false);
                self.shift(first, run, 0.0, m[0]);
                tall = tall.max(h + m[0] + m[2]);
                x += w + gx;
            }
            y += tall;
        }
        y - at.1
    }

    /// A table: the columns are as wide as the widest cell wants; what is left is shared.
    fn table(&mut self, el: Node, s: &Style, at: (f64, f64), wide: f64, around: &Around) -> f64 {
        let gap = if s.is("border-collapse", "collapse") { 0.0 } else { s.get("border-spacing").and_then(|g| length(g.split_ascii_whitespace().next()?, s.size, None, self.view)).unwrap_or(2.0) };
        let mut y = at.1;
        let mut rows: Vec<(Option<(Node, Style)>, Node, Style)> = Vec::new();
        for (c, cs) in self.boxes(el, s, at, around) {
            match cs.display() {
                "table-caption" => {
                    let (_, h, mt, mb) = self.block(c, &cs, (at.0, y), wide, None, around, None, false);
                    y += h + mt + mb;
                }
                "table-row" => rows.push((None, c, cs)),
                "table-row-group" | "table-header-group" | "table-footer-group" => {
                    for (r, rs) in self.boxes(c, &cs, at, around) {
                        rows.push((Some((c, cs.clone())), r, rs));
                    }
                }
                _ => {}
            }
        }
        let cells: Vec<Vec<(Node, Style)>> = rows.iter().map(|r| (r.1, r.2.clone())).collect::<Vec<_>>().into_iter().map(|(r, rs)| self.boxes(r, &rs, at, around)).collect();
        let n = cells.iter().map(Vec::len).max().unwrap_or(0);
        if n == 0 {
            return y - at.1;
        }
        let mut cols = alloc::vec![0.0f64; n];
        for l in &cells {
            for (i, (c, cs)) in l.iter().enumerate() {
                let w = self.outer_wish(*c, cs);
                cols[i] = cols[i].max(w);
            }
        }
        let total: f64 = cols.iter().sum::<f64>() + gap * (n + 1) as f64;
        let more = if s.get("width").is_some() { (wide - total).max(0.0) / n as f64 } else { 0.0 };
        cols.iter_mut().for_each(|c| *c += more);
        let all = cols.iter().sum::<f64>() + gap * (n - 1) as f64;
        let plain = |r: Rect, st: &Style, o: &Around, k: u32| Place { rects: alloc::vec![r], up: o.up, fixed: o.fixed, order: { let mut v = o.order.clone(); v.push((0, k)); v }, seen: st.seen, touched: st.touched, ..Place::default() };
        y += gap;
        for (l, (group, r, rs)) in cells.iter().zip(&rows) {
            self.count += 1;
            let k = self.push(*r, plain(Rect { x: at.0 + gap, y, w: all, h: 0.0 }, rs, around, self.count));
            let mut x = at.0 + gap;
            let mut tall = rs.get("height").and_then(|v| length(v, rs.size, None, self.view)).unwrap_or(0.0);
            let mut firsts = Vec::new();
            for ((c, cs), w) in l.iter().zip(&cols) {
                firsts.push(self.out.len());
                let (_, h, ..) = self.block(*c, cs, (x, y), *w, None, around, Some((Some(*w), None)), false);
                tall = tall.max(h);
                x += w + gap;
            }
            for f in firsts {
                if let Some((_, p)) = self.out.get_mut(f) {
                    p.rects[0].h = tall;
                }
            }
            self.out[k].1.rects[0].h = tall;
            if let Some((g, gs)) = group {
                let row = self.out[k].1.rects[0];
                match self.out.iter_mut().rev().find(|o| o.0 == *g) {
                    Some((_, p)) => p.rects[0].h = row.y + row.h - p.rects[0].y,
                    None => {
                        self.count += 1;
                        let p = plain(row, gs, around, self.count);
                        self.push(*g, p);
                    }
                }
            }
            y += tall + gap;
        }
        y - at.1
    }
}

/// How far `translate(…)` moves a box.
/// The flat matrix of a `transform` around its `transform-origin`, counted from the corner of the box; None = not flat
/// or not understood.
fn turned_by(t: &str, origin: Option<&str>, em: f64, size: (f64, f64), view: (f64, f64)) -> Option<[f64; 6]> {
    let mul = |a: [f64; 6], b: [f64; 6]| [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]];
    let angle = |v: &str| -> Option<f64> {
        let v = v.trim();
        let i = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e'))).unwrap_or(v.len());
        let n: f64 = v[..i].parse().ok()?;
        Some(match &v[i..] {
            "deg" => n.to_radians(),
            "rad" => n,
            "turn" => n * core::f64::consts::TAU,
            "grad" => n * core::f64::consts::PI / 200.0,
            "" if n == 0.0 => 0.0,
            _ => return None,
        })
    };
    let t = t.to_ascii_lowercase();
    let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for f in t.split(')') {
        let Some((name, args)) = f.trim().split_once('(') else { continue };
        let a: Vec<&str> = args.split([',']).map(str::trim).collect();
        let at = |i: usize, of: f64| a.get(i).and_then(|v| length(v, em, Some(of), view)).unwrap_or(0.0);
        let num = |i: usize| a.get(i).and_then(|v| if let Some(p) = v.strip_suffix('%') { p.parse::<f64>().ok().map(|x| x / 100.0) } else { v.parse::<f64>().ok() });
        let k = match name.trim() {
            "translate" | "translate3d" => [1.0, 0.0, 0.0, 1.0, at(0, size.0), at(1, size.1)],
            "translatex" => [1.0, 0.0, 0.0, 1.0, at(0, size.0), 0.0],
            "translatey" => [1.0, 0.0, 0.0, 1.0, 0.0, at(0, size.1)],
            "translatez" => continue,
            "scale" | "scale3d" => { let x = num(0)?; [x, 0.0, 0.0, num(1).unwrap_or(x), 0.0, 0.0] }
            "scalex" => [num(0)?, 0.0, 0.0, 1.0, 0.0, 0.0],
            "scaley" => [1.0, 0.0, 0.0, num(0)?, 0.0, 0.0],
            "rotate" | "rotatez" => { let r = angle(a.first()?)?; let (s, c) = (cyber_js::numbers::sin(r), cyber_js::numbers::cos(r)); [c, s, -s, c, 0.0, 0.0] }
            "skew" => [1.0, cyber_js::numbers::tan(angle(a.get(1).copied().unwrap_or("0"))?), cyber_js::numbers::tan(angle(a.first()?)?), 1.0, 0.0, 0.0],
            "skewx" => [1.0, 0.0, cyber_js::numbers::tan(angle(a.first()?)?), 1.0, 0.0, 0.0],
            "skewy" => [1.0, cyber_js::numbers::tan(angle(a.first()?)?), 0.0, 1.0, 0.0, 0.0],
            "matrix" if a.len() == 6 => { let v: Vec<f64> = a.iter().map(|x| x.parse().ok()).collect::<Option<_>>()?; [v[0], v[1], v[2], v[3], v[4], v[5]] }
            _ => return None,
        };
        m = mul(m, k);
    }
    // The origin: two lengths, percentages or words; the middle when nothing is said.
    let (mut ox, mut oy) = (size.0 / 2.0, size.1 / 2.0);
    if let Some(o) = origin {
        let words: Vec<&str> = o.split_whitespace().collect();
        let pick = |w: &str, of: f64| match w { "left" | "top" => Some(0.0), "center" => Some(of / 2.0), "right" | "bottom" => Some(of), _ => length(w, em, Some(of), view) };
        let swap = words.first().is_some_and(|w| *w == "top" || *w == "bottom") || words.get(1).is_some_and(|w| *w == "left" || *w == "right");
        let (wx, wy) = if swap { (words.get(1), words.first()) } else { (words.first(), words.get(1)) };
        if let Some(v) = wx.and_then(|w| pick(w, size.0)) { ox = v; }
        if let Some(v) = wy.and_then(|w| pick(w, size.1)) { oy = v; }
    }
    Some(mul(mul([1.0, 0.0, 0.0, 1.0, ox, oy], m), [1.0, 0.0, 0.0, 1.0, -ox, -oy]))
}

fn moved_by(t: &str, em: f64, size: (f64, f64), view: (f64, f64)) -> (f64, f64) {
    let (mut x, mut y) = (0.0, 0.0);
    let t = t.to_ascii_lowercase();
    for f in t.split(')') {
        let Some((name, args)) = f.trim().split_once('(') else { continue };
        let a: Vec<&str> = args.split([',']).map(str::trim).collect();
        let at = |i: usize, of: f64| a.get(i).and_then(|v| length(v, em, Some(of), view)).unwrap_or(0.0);
        match name.trim() {
            "translate" | "translate3d" => (x, y) = (x + at(0, size.0), y + at(1, size.1)),
            "translatex" => x += at(0, size.0),
            "translatey" => y += at(0, size.1),
            _ => {}
        }
    }
    (x, y)
}
