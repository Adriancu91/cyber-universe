//! The smallest cascade that lets our own page tree (`arbore.rs`) answer `getComputedStyle` in tests: rules of the sheets
//! in the page and `style` attributes, by importance, specificity and order, with inheritance. No layout, few
//! shorthands, `@media` only for `screen` and `all`. The browser's real styles are those of the page engine.

use crate::selectors::{self, Ctx, List};
use crate::tree::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

pub(crate) type Decl = (String, String, bool);
struct Rule {
    on: List,
    /// `::before` …
    pseudo: String,
    decls: Vec<Decl>,
    /// Of `@starting-style`.
    starting: bool,
}
/// A rule that an element matches: how strongly, in which sheet, which one.
type Found = ((u32, u32, u32), Rc<Vec<Rule>>, usize);
/// (the sheet, its rules), the last ones used.
#[derive(Default, Clone)]
pub(crate) struct Styles {
    parsed: Vec<(String, Rc<Vec<Rule>>)>,
    /// The size of the window for which they were read.
    view: (f64, f64),
    /// Sheets given by the bridge: of a `<link>`, adopted ones (by document or shadow root), or of a `<style>` that a
    /// script has changed (with the text that the element had then).
    pub given: BTreeMap<Node, (String, String)>,
    /// `Pagina::forbid_style`
    pub forbidden: Vec<Node>,
    /// The element whose rules of `@starting-style` count now.
    pub starting: Option<Node>,
    /// `Pagina::set_animated_style`, for each element.
    pub animated: BTreeMap<Node, Vec<Decl>>,
    /// Nothing changes any more here: the rules of each element may be remembered.
    /// The sizes of the windows of frames, for their media queries.
    pub views: BTreeMap<Node, (f64, f64)>,
    /// `currentcolor` is said as it is written (`Moment::Said`).
    pub said: bool,
    pub still: bool,
    lists: BTreeMap<Node, Rc<Vec<Rc<Vec<Rule>>>>>,
    found: BTreeMap<Node, Rc<Vec<Found>>>,
    /// How many `var()` stand in one another now.
    deep: u32,
}

/// The sheets of each tree, while nothing changes.
#[derive(Default)]
pub(crate) struct Sheets(RefCell<BTreeMap<Node, Rc<Vec<Rc<Vec<Rule>>>>>>);

/// Cuts at `at` outside quotes, brackets and comments; with `blocks`, `{…}` counts as a bracket.
fn cut(t: &str, at: char) -> Vec<&str> {
    let (mut out, mut start, mut depth, mut quote, mut skip) = (Vec::new(), 0, 0i32, None, false);
    for (i, c) in t.char_indices() {
        if skip {
            skip = false;
            continue;
        }
        match (quote, c) {
            (_, '\\') => skip = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c == at && depth <= 0 => {
                out.push(&t[start..i]);
                start = i + c.len_utf8();
            }
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            _ => {}
        }
    }
    out.push(&t[start..]);
    out
}

fn without_comments(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |x| x.1);
    }
    out + rest
}

/// The longhands of `transition` or `animation`.
fn motion(transition: bool, v: &str) -> Vec<(&'static str, String)> {
    const TRANSITION: [(&str, &str); 5] = [("transition-property", "all"), ("transition-duration", "0s"), ("transition-timing-function", "ease"), ("transition-delay", "0s"), ("transition-behavior", "normal")];
    const ANIMATION: [(&str, &str); 8] = [
        ("animation-name", "none"), ("animation-duration", "0s"), ("animation-timing-function", "ease"), ("animation-delay", "0s"), ("animation-iteration-count", "1"), ("animation-direction", "normal"),
        ("animation-fill-mode", "none"), ("animation-play-state", "running"),
    ];
    let of: &[(&'static str, &str)] = if transition { &TRANSITION } else { &ANIMATION };
    if matches!(v, "inherit" | "initial" | "unset") {
        return of.iter().map(|x| (x.0, v.to_string())).collect();
    }
    // (Taken apart when the variables are known.)
    if v.contains("var(") {
        return of.iter().map(|x| (x.0, format!("\u{1}{v}"))).collect();
    }
    let mut out: Vec<Vec<String>> = of.iter().map(|_| Vec::new()).collect();
    for layer in cut(v, ',') {
        let mut l: Vec<Option<&str>> = of.iter().map(|_| None).collect();
        for w in cut(layer.trim(), ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
            let k = w.to_ascii_lowercase();
            let time = k.trim_end_matches('s').trim_end_matches('m').parse::<f64>().is_ok() && k.ends_with('s');
            let at = if time || k.starts_with("calc(") { if l[1].is_none() { 1 } else { 3 } }
                else if matches!(k.as_str(), "ease" | "linear" | "ease-in" | "ease-out" | "ease-in-out" | "step-start" | "step-end") && l[2].is_none() || k.starts_with("cubic-bezier(") || k.starts_with("steps(") || k.starts_with("linear(") { 2 }
                else if transition { if matches!(k.as_str(), "normal" | "allow-discrete") { 4 } else { 0 } }
                else if k == "infinite" || k.parse::<f64>().is_ok() { 4 }
                else if matches!(k.as_str(), "normal" | "reverse" | "alternate" | "alternate-reverse") && l[5].is_none() { 5 }
                else if matches!(k.as_str(), "forwards" | "backwards" | "both") && l[6].is_none() { 6 }
                else if matches!(k.as_str(), "running" | "paused") && l[7].is_none() { 7 }
                else { 0 };
            l[at] = Some(w);
        }
        for (i, x) in l.into_iter().enumerate() {
            out[i].push(x.unwrap_or(of[i].1).to_string());
        }
    }
    of.iter().zip(out).map(|(x, l)| (x.0, l.join(", "))).collect()
}

pub(crate) fn declarations(t: &str) -> Vec<Decl> {
    let mut out = Vec::new();
    for d in cut(t, ';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let k = k.trim();
        let k = if k.starts_with("--") { k.to_string() } else { k.to_ascii_lowercase() };
        let (v, important) = match v.rsplit_once('!') {
            Some((v, w)) if w.trim().eq_ignore_ascii_case("important") => (v.trim(), true),
            _ => (v.trim(), false),
        };
        if v.is_empty() || k.is_empty() || k.contains(|c: char| c.is_whitespace() || c == '{') {
            continue;
        }
        let mut add = |k: &str, v: &str| out.push((k.to_string(), v.to_string(), important));
        match k.as_str() {
            "margin" | "padding" => {
                let p: Vec<&str> = v.split_ascii_whitespace().collect();
                let at = |i: usize| p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }).or(p.first()).copied().unwrap_or("0");
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    add(&format!("{k}-{side}"), at(i));
                }
            }
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let (mut width, mut style, mut ink) = ("medium", "none", "currentcolor");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "hidden" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => style = w,
                        "thin" | "medium" | "thick" => width = w,
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => width = w,
                        _ => ink = w,
                    }
                }
                for side in ["top", "right", "bottom", "left"] {
                    if k == "border" || k.ends_with(side) {
                        add(&format!("border-{side}-width"), width);
                        add(&format!("border-{side}-style"), style);
                        add(&format!("border-{side}-color"), ink);
                    }
                }
            }
            "border-width" | "border-style" | "border-color" | "inset" | "scroll-margin" | "scroll-padding" => {
                let p: Vec<&str> = cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
                let at = |i: usize| p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }).or(p.first()).copied().unwrap_or("0");
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    match k.split_once('-') {
                        Some(("border", what)) => add(&format!("border-{side}-{what}"), at(i)),
                        Some(_) => add(&format!("{k}-{side}"), at(i)),
                        None => add(side, at(i)),
                    }
                }
            }
            "text-decoration" => {
                let (mut line, mut style, mut ink, mut thick) = (String::new(), "solid", "currentcolor", "auto");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "underline" | "overline" | "line-through" | "blink" => line = format!("{line}{}{w}", if line.is_empty() { "" } else { " " }),
                        "solid" | "double" | "dotted" | "dashed" | "wavy" => style = w,
                        "auto" | "from-font" => thick = w,
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => thick = w,
                        _ => ink = w,
                    }
                }
                add("text-decoration-line", if line.is_empty() { "none" } else { &line });
                add("text-decoration-style", style);
                add("text-decoration-color", ink);
                add("text-decoration-thickness", thick);
            }
            "overflow" | "gap" | "grid-gap" => {
                let (a, b) = v.split_once(char::is_whitespace).map_or((v, v), |(a, b)| (a, b.trim()));
                let names = if k == "overflow" { ("overflow-x", "overflow-y") } else { ("row-gap", "column-gap") };
                add(names.0, a);
                add(names.1, b);
            }
            "flex" => {
                let (mut grow, mut shrink, mut basis, mut n) = ("1", "1", "0px", 0);
                for w in v.split_ascii_whitespace() {
                    match (w, w.parse::<f64>().is_ok(), n) {
                        ("none", ..) => (grow, shrink, basis) = ("0", "0", "auto"),
                        ("auto", _, 0) => basis = "auto",
                        ("initial", ..) => (grow, shrink, basis) = ("0", "1", "auto"),
                        (w, true, 0) => (grow, n) = (w, 1),
                        (w, true, _) => (shrink, n) = (w, 2),
                        (w, ..) => basis = w,
                    }
                }
                add("flex-grow", grow);
                add("flex-shrink", shrink);
                add("flex-basis", basis);
            }
            "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block" => {
                let (a, b) = v.split_once(char::is_whitespace).map_or((v, v), |(a, b)| (a, b.trim()));
                let (what, axis) = k.split_once('-').unwrap_or((&k, ""));
                let sides = if axis == "inline" { ["left", "right"] } else { ["top", "bottom"] };
                for (side, v) in sides.iter().zip([a, b]) {
                    if what == "inset" { add(side, v) } else { add(&format!("{what}-{side}"), v) }
                }
            }
            "inline-size" => add("width", v),
            "block-size" => add("height", v),
            "margin-inline-start" | "padding-inline-start" | "margin-inline-end" | "padding-inline-end" | "margin-block-start" | "padding-block-start" | "margin-block-end" | "padding-block-end" => {
                let side = match &k[k.find('-').unwrap_or(0)..] {
                    "-inline-start" => "left",
                    "-inline-end" => "right",
                    "-block-start" => "top",
                    _ => "bottom",
                };
                add(&format!("{}-{side}", k.split('-').next().unwrap_or("")), v);
            }
            "transition" | "-webkit-transition" | "animation" | "-webkit-animation" => {
                for (name, v) in motion(k.ends_with("transition"), v) {
                    add(name, &v);
                }
            }
            "font" => {
                // style weight size/line-height family
                let mut rest = v;
                let sized = |w: &str| w.starts_with(|c: char| c.is_ascii_digit() || c == '.');
                let (mut style, mut weight) = ("normal", "400");
                while let Some((w, r)) = rest.split_once(char::is_whitespace) {
                    if sized(w) && !(w.len() == 3 && w.ends_with("00") && sized(r.trim_start())) {
                        let (size, line) = w.split_once('/').unwrap_or((w, "normal"));
                        add("font-size", size);
                        add("line-height", line);
                        add("font-family", r.trim());
                        break;
                    }
                    match w {
                        "italic" | "oblique" => style = w,
                        "bold" => weight = "700",
                        w if sized(w) => weight = w,
                        _ => {}
                    }
                    rest = r.trim_start();
                }
                add("font-style", style);
                add("font-weight", weight);
            }
            "background" => {
                let image = v.split_ascii_whitespace().find(|w| w.starts_with("url("));
                add("background-image", image.unwrap_or("none"));
                add("background-color", v.split_ascii_whitespace().find(|w| color(w).is_some()).unwrap_or("transparent"));
            }
            _ => {}
        }
        // A colour that is none is not a declaration.
        if !(matches!(k.as_str(), "color" | "background-color") && color(v).is_none() && !matches!(v.to_ascii_lowercase().as_str(), "inherit" | "initial" | "unset") && !v.contains('(')) {
            add(&k, v);
        }
    }
    out
}

/// The declarations of a block, and what is nested in it.
fn nested(body: &str) -> (String, String) {
    let (mut own, mut inside, mut rest) = (String::new(), String::new(), body);
    while let Some(open) = cut(rest, '{').first().map(|h| h.len()).filter(|n| *n < rest.len()) {
        let from = cut(&rest[..open], ';').split_last().map_or(0, |(last, _)| open - last.len());
        own.push_str(&rest[..from]);
        let len = cut(&rest[open + 1..], '}')[0].len();
        let end = (open + len + 2).min(rest.len());
        inside.push_str(&rest[from..end]);
        rest = &rest[end..];
    }
    own.push_str(rest);
    (own, inside)
}

/// Does a list of media queries count in a window of this size? (What is not known here does not.)
pub(crate) fn media(list: &str, view: (f64, f64)) -> bool {
    crate::medii::matches(list, &crate::medii::View::plain(view.0, view.1))
}

fn rules(t: &str, out: &mut Vec<Rule>, view: (f64, f64)) {
    rules_in(t, "", false, out, 0, view);
}
/// `above` = the selector of the rule around them.
fn rules_in(t: &str, above: &str, starting: bool, out: &mut Vec<Rule>, depth: u32, view: (f64, f64)) {
    if depth > 8 {
        return;
    }
    let mut rest = t;
    while let Some(open) = cut(rest, '{').first().map(|h| h.len()).filter(|n| *n < rest.len()) {
        let head = rest[..open].rsplit(';').next().unwrap_or("").trim();
        let inside = &rest[open + 1..];
        let body = cut(inside, '}')[0];
        rest = inside.get(body.len() + 1..).unwrap_or("");
        let start = head == "@starting-style";
        if start || head.starts_with("@layer") || head.strip_prefix("@media").is_some_and(|m| media(m, view)) {
            if above.is_empty() {
                rules_in(body, "", starting || start, out, depth + 1, view);
            } else {
                let mut t = String::from(above);
                t.push('{');
                t.push_str(body);
                t.push('}');
                rules_in(&t, "", starting || start, out, depth + 1, view);
            }
        } else if !head.starts_with('@') {
            let full;
            let head = if above.is_empty() {
                head
            } else {
                full = cut(head, ',').into_iter().map(|h| if h.contains('&') { h.replace('&', &format!(":is({above})")) } else { format!(":is({above}) {h}") }).collect::<Vec<_>>().join(",");
                &full
            };
            let (body, more) = if body.contains('{') { nested(body) } else { (body.to_string(), String::new()) };
            let body = body.as_str();
            if head.contains(':') {
                for one in cut(head, ',') {
                    let one = one.trim();
                    let old = [":before", ":after"].iter().find(|x| one.ends_with(**x)).map(|x| one.len() - x.len());
                    let Some(at) = one.rfind("::").or(old) else { continue };
                    let base = if at == 0 || one[..at].ends_with([' ', '>', '+', '~']) { format!("{}*", &one[..at]) } else { one[..at].to_string() };
                    if let Ok(on) = selectors::parse(&base) {
                        out.push(Rule { on, pseudo: format!("::{}", one[at..].trim_start_matches(':')), decls: declarations(body), starting });
                    }
                }
            }
            if let Ok(on) = selectors::parse(head) {
                out.push(Rule { on, pseudo: String::new(), decls: declarations(body), starting });
            }
            if !more.is_empty() {
                rules_in(&more, head, starting, out, depth + 1, view);
            }
        }
    }
}

/// Attributes of SVG elements that count as rules of no weight (SVG 2, 6.6).
const FROM_ATTRS: &[&str] = &[
    "clip-path", "clip-rule", "color", "color-interpolation", "cursor", "direction", "display", "dominant-baseline", "fill", "fill-opacity", "fill-rule", "filter", "flood-color",
    "flood-opacity", "font-family", "font-size", "font-style", "font-weight", "image-rendering", "letter-spacing", "lighting-color", "marker-end", "marker-mid", "marker-start", "mask",
    "opacity", "overflow", "paint-order", "pointer-events", "shape-rendering", "stop-color", "stop-opacity", "stroke", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap",
    "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stroke-width", "text-anchor", "text-decoration", "text-rendering", "unicode-bidi", "vector-effect", "visibility", "white-space",
    "word-spacing", "writing-mode",
];
const INHERITED: &[&str] = &[
    "clip-rule", "color-interpolation", "dominant-baseline", "fill", "fill-opacity", "fill-rule", "image-rendering", "marker-end", "marker-mid", "marker-start", "paint-order", "shape-rendering",
    "stroke", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stroke-width", "text-anchor", "text-rendering", "word-spacing", "writing-mode",
    "color", "visibility", "cursor", "direction", "font-family", "font-size", "font-style", "font-weight", "letter-spacing", "line-height", "list-style-type", "pointer-events", "text-align", "text-indent", "text-transform", "white-space", "word-spacing"];

impl Styles {
    fn sheet(&mut self, t: &str, view: (f64, f64)) -> Rc<Vec<Rule>> {
        if self.view != view {
            self.parsed.clear();
            self.view = view;
        }
        if let Some(x) = self.parsed.iter().find(|x| x.0 == t) {
            return x.1.clone();
        }
        let mut out = Vec::new();
        rules(&without_comments(t), &mut out, view);
        let out = Rc::new(out);
        if self.parsed.len() >= 64 {
            self.parsed.remove(0);
        }
        self.parsed.push((t.to_string(), out.clone()));
        out
    }

    /// The sheets of the tree with this root, in order.
    fn sheets<P: Pagina>(&mut self, p: &P, root: Node) -> Rc<Vec<Rc<Vec<Rule>>>> {
        if let Some(l) = self.lists.get(&root).filter(|_| self.still) {
            return l.clone();
        }
        let l = Rc::new(self.read_sheets(p, root));
        if self.still {
            self.lists.insert(root, l.clone());
        }
        l
    }
    /// The rules that an element matches, with `asked` only those that say something of that property.
    fn found<P: Pagina>(&mut self, p: &P, el: Node, asked: &str, sheets: &[Rc<Vec<Rule>>], cx: &Ctx) -> Rc<Vec<Found>> {
        if let Some(l) = self.found.get(&el).filter(|_| self.still) {
            return l.clone();
        }
        let mut l = Vec::new();
        for s in sheets {
            for (i, r) in s.iter().enumerate() {
                if !r.pseudo.is_empty() || (!self.still && !r.decls.iter().any(|d| d.0 == asked)) {
                    continue;
                }
                if let Some(w) = r.on.weight(p, el, cx) {
                    l.push((w, s.clone(), i));
                }
            }
        }
        let l = Rc::new(l);
        if self.still {
            self.found.insert(el, l.clone());
        }
        l
    }
    fn read_sheets<P: Pagina>(&mut self, p: &P, root: Node) -> Vec<Rc<Vec<Rule>>> {
        let doc = if p.kind(root) == Some(NodeKind::Document) { root } else { p.owner_document(root) };
        let view = self.views.get(&doc).copied().unwrap_or_else(|| p.viewport());
        let mut texts = Vec::new();
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            let counts = || !matches!(p.local_name(x), "style" | "link") || (attr(p, x, "media").is_none_or(|m| m.trim().is_empty() || media(&m, view)) && (p.local_name(x) == "link" || attr(p, x, "type").is_none_or(|t| t.is_empty() || t.eq_ignore_ascii_case("text/css"))));
            if p.kind(x) == Some(NodeKind::Element) && !self.forbidden.contains(&x) && counts() {
                let own = if p.local_name(x) == "style" { Some(text_of(p, x)) } else { None };
                match (self.given.get(&x), own) {
                    (Some((then, t)), Some(now)) => texts.push(if *then == now { t.clone() } else { now }),
                    (None, Some(now)) => texts.push(now),
                    (Some((_, t)), None) if p.local_name(x) == "link" && attr(p, x, "disabled").is_none() => texts.push(t.clone()),
                    _ => {}
                }
            }
            n = next_in_tree(p, x, root);
        }
        texts.extend(self.given.get(&root).map(|x| x.1.clone()));
        texts.iter().map(|t| self.sheet(t, view)).collect()
    }

    /// Everything that the sheets and the attributes say about an element, without inheritance.
    pub fn props<P: Pagina>(&mut self, p: &P, el: Node, sheets: &Sheets) -> BTreeMap<String, String> {
        let mut root = el;
        while let Some(up) = p.parent(root) {
            root = up;
        }
        let known = sheets.0.borrow().get(&root).cloned();
        let list = known.unwrap_or_else(|| {
            let l = self.sheets(p, root);
            sheets.0.borrow_mut().insert(root, l.clone());
            l
        });
        let cx = Ctx::new(None, None, &Rc::default());
        let mut best: BTreeMap<&str, ((bool, bool, (u32, u32, u32)), &str)> = BTreeMap::new();
        for r in list.iter().flat_map(|s| s.iter()).filter(|r| r.pseudo.is_empty() && !r.starting) {
            let Some(weight) = r.on.weight(p, el, &cx) else { continue };
            for d in &r.decls {
                let w = (d.2, false, weight);
                if best.get(d.0.as_str()).is_none_or(|b| w >= b.0) {
                    best.insert(&d.0, (w, &d.1));
                }
            }
        }
        let inline = if self.forbidden.contains(&el) { Vec::new() } else { attr(p, el, "style").map(|t| declarations(&without_comments(t))).unwrap_or_default() };
        for d in &inline {
            let w = (d.2, true, (0, 0, 0));
            if best.get(d.0.as_str()).is_none_or(|b| w >= b.0) {
                best.insert(&d.0, (w, &d.1));
            }
        }
        for d in self.animated.get(&el).into_iter().flatten() {
            if best.get(d.0.as_str()).is_none_or(|b| !b.0.0) {
                best.insert(&d.0, ((false, true, (0, 0, 1)), &d.1));
            }
        }
        let best: Vec<(String, String)> = best.into_iter().map(|(k, v)| (k.to_string(), v.1.to_string())).collect();
        let best = best.iter().map(|(k, v)| (k.as_str(), ((), v.as_str())));
        best.into_iter().map(|(k, v)| (k.to_string(), if v.1.contains("var(") { self.computed(p, el, k).unwrap_or_default() } else if k.starts_with("--") { v.1.to_string() } else { v.1.trim().to_ascii_lowercase() })).collect()
    }

    /// The style of a pseudo-element, `None` = no rule makes it.
    pub fn pseudo<P: Pagina>(&mut self, p: &P, el: Node, pseudo: &str, property: &str) -> Option<String> {
        let mut root = el;
        while let Some(up) = p.parent(root) {
            root = up;
        }
        let sheets = self.sheets(p, root);
        let cx = Ctx::new(None, None, &Rc::default());
        let (mut best, mut any): (Option<((bool, (u32, u32, u32)), &str)>, bool) = (None, false);
        for r in sheets.iter().flat_map(|s| s.iter()).filter(|r| r.pseudo == pseudo && (!r.starting || self.starting == Some(el))) {
            let Some(weight) = r.on.weight(p, el, &cx) else { continue };
            any = true;
            for d in r.decls.iter().filter(|d| d.0 == property) {
                if best.is_none_or(|b| (d.2, weight) >= b.0) {
                    best = Some(((d.2, weight), &d.1));
                }
            }
        }
        match best.map(|b| b.1) {
            Some(v) if v != "inherit" && v != "unset" => Some(value(property, v)),
            _ if !any => None,
            None if !INHERITED.contains(&property) && !property.starts_with("--") => if property == "display" { Some("inline".into()) } else { initial(p, el, property) },
            _ => self.computed(p, el, property),
        }
    }

    /// `var(--x, …)` as what it means for the element; `None` = it means nothing.
    fn with_variables<P: Pagina>(&mut self, p: &P, el: Node, v: &str) -> Option<String> {
        if self.deep > 12 {
            return None;
        }
        let (mut out, mut rest) = (String::new(), v);
        while let Some(i) = rest.find("var(") {
            out.push_str(&rest[..i]);
            let inside = cut(&rest[i + 4..], ')')[0];
            let parts = cut(inside, ',');
            let name = parts[0].trim();
            self.deep += 1;
            let x = self.look(p, el, name, false).or_else(|| parts.get(1).and_then(|_| self.with_variables(p, el, inside[parts[0].len() + 1..].trim())));
            self.deep -= 1;
            out.push_str(&x?);
            rest = rest[i + 4..].get(inside.len() + 1..).unwrap_or("");
        }
        out.push_str(rest);
        Some(out)
    }

    /// Does some rule of this tree set a property with such a name?
    pub fn any<P: Pagina>(&mut self, p: &P, root: Node, such: &dyn Fn(&str) -> bool) -> bool {
        self.sheets(p, root).iter().flat_map(|s| s.iter()).any(|r| r.decls.iter().any(|d| such(&d.0)))
    }

    /// Every property that something in this tree says, and whether any of it may move.
    pub fn names<P: Pagina>(&mut self, p: &P, root: Node, out: &mut BTreeSet<String>) {
        for r in self.sheets(p, root).iter().flat_map(|s| s.iter()) {
            out.extend(r.decls.iter().map(|d| d.0.clone()));
        }
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            if let Some(t) = attr(p, x, "style") {
                out.extend(declarations(&without_comments(t)).into_iter().map(|d| d.0));
            }
            n = next_in_tree(p, x, root);
        }
    }

    /// `em` and the like as `px`, by the size of the letters of the element.
    fn in_px<P: Pagina>(&mut self, p: &P, el: Node, v: &str) -> Option<String> {
        let b = v.as_bytes();
        let (mut out, mut from, mut i) = (String::new(), 0, 0);
        let sign = |i: usize| i > 0 && matches!(b[i - 1], b'-' | b'+') && (i < 2 || matches!(b[i - 2], b' ' | b'(' | b','));
        while i < b.len() {
            if !(b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) || (i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'#' || (b[i - 1] == b'-' && !sign(i) && i != 1))) {
                i += 1;
                continue;
            }
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let end = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            let k = match &v[end..i] {
                "em" => 1.0,
                "ex" | "ch" => 0.5,
                "rem" => -1.0,
                // (Always the same: written in the first unit of their kind.)
                u => {
                    let (k, to) = match u.to_ascii_lowercase().as_str() {
                        "cm" => (96.0 / 2.54, "px"),
                        "mm" => (9.6 / 2.54, "px"),
                        "q" => (2.4 / 2.54, "px"),
                        "in" => (96.0, "px"),
                        "pt" => (4.0 / 3.0, "px"),
                        "pc" => (16.0, "px"),
                        "grad" => (0.9, "deg"),
                        "rad" => (180.0 / core::f64::consts::PI, "deg"),
                        "turn" => (360.0, "deg"),
                        _ => continue,
                    };
                    let n: f64 = v[start..end].parse().ok()?;
                    out.push_str(&v[from..start]);
                    out.push_str(&format!("{}{to}", (n * k * 1e6 + 0.5) as i64 as f64 / 1e6));
                    from = i;
                    continue;
                }
            };
            let mut of = el;
            while let Some(up) = p.parent(of).filter(|u| k < 0.0 && p.kind(*u) == Some(NodeKind::Element)) {
                of = up;
            }
            let size: f64 = self.look(p, of, "font-size", false)?.trim_end_matches("px").parse().ok()?;
            let n: f64 = v[start..end].parse().ok()?;
            out.push_str(&v[from..start]);
            let px = n * size * f64::abs(k);
            out.push_str(&format!("{}px", (px * 10000.0 + 0.5) as i64 as f64 / 10000.0));
            from = i;
        }
        if from == 0 {
            return None;
        }
        out.push_str(&v[from..]);
        Some(out)
    }

    /// What an element has because of its own animations is left out, what those above it have is not.
    pub fn computed<P: Pagina>(&mut self, p: &P, el: Node, property: &str) -> Option<String> {
        self.look(p, el, property, true)
    }
    fn look<P: Pagina>(&mut self, p: &P, el: Node, property: &str, base: bool) -> Option<String> {
        let mut root = el;
        while let Some(up) = p.parent(root) {
            root = up;
        }
        let sheets = self.sheets(p, root);
        let cx = Ctx::new(None, None, &Rc::default());
        let mut at = Some(el);
        let mut asked = property.to_string();
        let mut above = false;
        while let Some(x) = at.filter(|x| p.kind(*x) == Some(NodeKind::Element)) {
            let given = if p.namespace(x) == SVG_NS && !matches!(p.local_name(x), "animate" | "set" | "animateTransform" | "animateMotion") && FROM_ATTRS.contains(&asked.as_str()) { attr(p, x, &asked).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) } else { None };
            let mut best: Option<((bool, bool, (u32, u32, u32)), &str)> = given.as_deref().map(|v| ((false, false, (0, 0, 0)), v));
            if !self.still && !self.animated.is_empty() && !(base && x == el && asked == property) {
                if let Some(d) = self.animated.get(&x).and_then(|l| l.iter().find(|d| d.0 == asked)) {
                    return Some(value(property, &d.1));
                }
            }
            let found = self.found(p, x, &asked, &sheets, &cx);
            for (weight, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
                if r.starting && self.starting != Some(x) {
                    continue;
                }
                for d in r.decls.iter().filter(|d| d.0 == asked) {
                    let w = (d.2, false, weight);
                    if best.as_ref().is_none_or(|b| w >= b.0) {
                        best = Some((w, &d.1));
                    }
                }
            }
            let inline = if self.forbidden.contains(&x) { Vec::new() } else { attr(p, x, "style").map(|t| declarations(&without_comments(t))).unwrap_or_default() };
            for d in inline.iter().filter(|d| d.0 == asked) {
                let w = (d.2, true, (0, 0, 0));
                if best.as_ref().is_none_or(|b| w >= b.0) {
                    best = Some((w, &d.1));
                }
            }
            let inherits = INHERITED.contains(&asked.as_str()) || asked.starts_with("--");
            let full = best.as_ref().filter(|b| b.1.contains("var(")).map(|b| b.1.to_string()).map(|v| self.with_variables(p, x, &v).unwrap_or_else(|| "unset".into()));
            let full = match full.as_deref().and_then(|v| v.strip_prefix('\u{1}')) {
                Some(v) => motion(asked.starts_with("transition"), v).into_iter().find(|m| m.0 == asked).map(|m| m.1),
                None => full,
            };
            match full.as_deref().or(best.map(|b| b.1)) {
                Some("initial") => return initial(p, x, property),
                Some("unset") if !inherits => return initial(p, x, property),
                Some(v) if v.eq_ignore_ascii_case("inherit") || (asked == "color" && v.eq_ignore_ascii_case("currentcolor")) || (inherits && v.eq_ignore_ascii_case("unset")) => {}
                Some(v) if self.said && v.eq_ignore_ascii_case("currentcolor") => return Some("currentcolor".into()),
                // (currentcolor)
                Some(v) if v.eq_ignore_ascii_case("currentcolor") && asked != "color" => {
                    asked = "color".into();
                    continue;
                }
                Some(v) if asked == "font-size" => {
                    let n = |s: &str| s.parse::<f64>().ok();
                    let v = match v.to_ascii_lowercase().as_str() {
                        "xx-small" => "9px", "x-small" => "10px", "small" => "13px", "medium" => "16px", "large" => "18px", "x-large" => "24px", "xx-large" => "32px", "xxx-large" => "48px", "larger" => "1.2em", "smaller" => "0.8333em",
                        _ => v,
                    };
                    let (k, rest) = match (v.strip_suffix("em").filter(|v| !v.ends_with('r')).and_then(n), v.strip_suffix('%').and_then(n)) {
                        (Some(k), _) => (k, true),
                        (_, Some(k)) => (k / 100.0, true),
                        _ => (1.0, false),
                    };
                    if !rest {
                        return Some(if let Some(k) = v.strip_suffix("rem").and_then(n) { format!("{}px", k * 16.0) } else if let Some(k) = n(v) { format!("{k}px") } else { value(property, v) });
                    }
                    let up = p.parent(x).filter(|u| p.kind(*u) == Some(NodeKind::Element)).and_then(|u| self.look(p, u, "font-size", false));
                    return Some(format!("{}px", k * up.and_then(|t| n(t.trim_end_matches("px"))).unwrap_or(16.0)));
                }
                // (Of the letters of what is above it, or a step up or down from its weight.)
                Some(v) if asked == "line-height" && v.ends_with('%') => {
                    let n: f64 = v.trim_end_matches('%').parse().ok()?;
                    let size: f64 = self.look(p, x, "font-size", false)?.trim_end_matches("px").parse().ok()?;
                    return Some(format!("{}px", (n * size * 100.0 + 0.5) as i64 as f64 / 10000.0));
                }
                Some(v) if asked == "font-weight" && (v == "bolder" || v == "lighter") => {
                    let up = p.parent(x).filter(|u| p.kind(*u) == Some(NodeKind::Element)).and_then(|u| self.look(p, u, "font-weight", false));
                    let w: u32 = match up.as_deref() { Some("bold") => 700, Some(t) => t.parse().unwrap_or(400), None => 400 };
                    let n = if v == "bolder" { if w < 350 { 400 } else if w < 550 { 700 } else { 900.max(w) } } else if w < 550 { 100.min(w) } else if w < 750 { 400 } else { 700 };
                    return Some(n.to_string());
                }
                Some(v) => {
                    let v = if asked.starts_with("--") { None } else { self.in_px(p, x, v) }.unwrap_or_else(|| v.to_string());
                    if property.ends_with("color") && v.len() > 12 && v.to_ascii_lowercase().contains("currentcolor") {
                        let up = if asked == "color" { p.parent(x).filter(|u| p.kind(*u) == Some(NodeKind::Element)) } else { Some(x) };
                        let c = up.and_then(|u| self.look(p, u, "color", false)).unwrap_or_else(|| "rgb(0, 0, 0)".into());
                        return Some(value(property, &v.to_ascii_lowercase().replace("currentcolor", &c)));
                    }
                    return Some(value(property, &v));
                }
                None if inherits => {}
                None if above => return initial(p, x, property),
                None => return initial(p, el, property),
            }
            at = p.parent(x);
            above = true;
        }
        initial(p, el, property)
    }
}

fn text_of<P: Pagina>(p: &P, el: Node) -> String {
    let mut t = String::new();
    let mut c = p.first_child(el);
    while let Some(x) = c {
        if matches!(p.kind(x), Some(NodeKind::Text | NodeKind::CData)) {
            t.push_str(p.data(x));
        }
        c = p.next_sibling(x);
    }
    t
}

fn value(property: &str, v: &str) -> String {
    if property.ends_with("color") || matches!(property, "fill" | "stroke") {
        if let Some(c) = color(v) {
            return c;
        }
    }
    if v == "0" && (property.starts_with("margin") || property.starts_with("padding") || matches!(property, "width" | "height" | "top" | "left")) {
        return "0px".into();
    }
    if let Some(u) = v.strip_prefix("url(").and_then(|u| u.strip_suffix(')')) {
        return format!("url(\"{}\")", u.trim_matches(['"', '\'']));
    }
    if property.starts_with("--") || matches!(property, "font-family" | "animation-name" | "transition-property") || v.contains(['"', '\'', '(']) { v.to_string() } else { v.to_ascii_lowercase() }
}

/// Without any rule: the first values, and what the browser's own sheet says of `display`.
pub(crate) fn initial<P: Pagina>(p: &P, el: Node, property: &str) -> Option<String> {
    let name = p.local_name(el);
    Some(
        match property {
            "color" => "rgb(0, 0, 0)",
            "background-color" => "rgba(0, 0, 0, 0)",
            "background-image" | "transform" | "float" => "none",
            "direction" => if selectors::right_to_left(p, el) { "rtl" } else { "ltr" },
            "visibility" => "visible",
            "position" => "static",
            "opacity" => "1",
            "z-index" => "auto",
            "font-size" => "16px",
            "display" if attr(p, el, "hidden").is_some() => "none",
            "display" => match name {
                "head" | "script" | "style" | "template" | "title" | "meta" | "link" | "base" | "noscript" | "datalist" => "none",
                "a" | "abbr" | "b" | "bdi" | "bdo" | "br" | "cite" | "code" | "em" | "font" | "i" | "iframe" | "img" | "label" | "mark" | "q" | "s" | "samp" | "small" | "span" | "strong" | "sub" | "sup" | "time" | "u" | "var" => "inline",
                "button" | "input" | "select" | "textarea" => "inline-block",
                "li" => "list-item",
                "table" => "table",
                "caption" => "table-caption",
                "tr" => "table-row",
                "td" | "th" => "table-cell",
                "thead" => "table-header-group",
                "tbody" => "table-row-group",
                "tfoot" => "table-footer-group",
                "col" => "table-column",
                "colgroup" => "table-column-group",
                "area" | "noembed" | "noframes" | "param" | "rp" => "none",
                "address" | "article" | "aside" | "blockquote" | "body" | "center" | "dd" | "details" | "dialog" | "dir" | "div" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                | "header" | "hgroup" | "hr" | "html" | "legend" | "listing" | "main" | "menu" | "nav" | "ol" | "optgroup" | "option" | "p" | "plaintext" | "pre" | "search" | "section" | "summary" | "ul" | "xmp" => "block",
                _ => "inline",
            },
            "fill" => "rgb(0, 0, 0)",
            "stroke" | "clip-path" | "mask" | "filter" | "marker-start" | "marker-mid" | "marker-end" | "stroke-dasharray" | "vector-effect" => "none",
            "fill-rule" | "clip-rule" => "nonzero",
            "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" => "1",
            "stroke-width" => "1px",
            "stroke-dashoffset" => "0px",
            "stroke-linecap" => "butt",
            "stroke-linejoin" => "miter",
            "stroke-miterlimit" => "4",
            "text-anchor" => "start",
            "pointer-events" => "auto",
            "stop-color" | "flood-color" => "rgb(0, 0, 0)",
            "lighting-color" => "rgb(255, 255, 255)",
            _ if property.starts_with("margin-") || property.starts_with("padding-") => "0px",
            _ => return None,
        }
        .into(),
    )
}

/// A colour as `getComputedStyle` writes it.
fn color(v: &str) -> Option<String> {
    crate::culoare::computed(v)
}
