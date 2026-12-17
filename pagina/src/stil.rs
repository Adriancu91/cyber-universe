//! The smallest cascade that lets our own page tree (`arbore.rs`) answer `getComputedStyle` in tests: rules of the sheets
//! in the page and `style` attributes, by importance, specificity and order, with inheritance. No layout, few
//! shorthands, `@media` only for `screen` and `all`. The browser's real styles are those of the page engine.

use crate::selectors::{self, Ctx, List};
use crate::tree::*;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

type Decl = (String, String, bool);
struct Rule {
    on: List,
    /// `::before` …
    pseudo: String,
    decls: Vec<Decl>,
}
/// (the sheet, its rules), the last ones used.
#[derive(Default)]
pub(crate) struct Styles {
    parsed: Vec<(String, Rc<Vec<Rule>>)>,
    /// Sheets given by the bridge: of a `<link>`, adopted ones (by document or shadow root), or of a `<style>` that a
    /// script has changed (with the text that the element had then).
    pub given: BTreeMap<Node, (String, String)>,
    /// `Pagina::forbid_style`
    pub forbidden: Vec<Node>,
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

fn declarations(t: &str) -> Vec<Decl> {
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

fn rules(t: &str, out: &mut Vec<Rule>, depth: u32) {
    let mut rest = t;
    while let Some(open) = cut(rest, '{').first().map(|h| h.len()).filter(|n| *n < rest.len()) {
        let head = rest[..open].rsplit(';').next().unwrap_or("").trim();
        let inside = &rest[open + 1..];
        let body = cut(inside, '}')[0];
        rest = inside.get(body.len() + 1..).unwrap_or("");
        if let Some(m) = head.strip_prefix("@media") {
            if depth < 8 && m.split(',').any(|q| matches!(q.trim(), "" | "all" | "screen")) {
                rules(body, out, depth + 1);
            }
        } else if !head.starts_with('@') {
            if head.contains(':') {
                for one in cut(head, ',') {
                    let one = one.trim();
                    let old = [":before", ":after"].iter().find(|x| one.ends_with(**x)).map(|x| one.len() - x.len());
                    let Some(at) = one.rfind("::").or(old) else { continue };
                    let base = if at == 0 || one[..at].ends_with([' ', '>', '+', '~']) { format!("{}*", &one[..at]) } else { one[..at].to_string() };
                    if let Ok(on) = selectors::parse(&base) {
                        out.push(Rule { on, pseudo: format!("::{}", one[at..].trim_start_matches(':')), decls: declarations(body) });
                    }
                }
            }
            if let Ok(on) = selectors::parse(head) {
                out.push(Rule { on, pseudo: String::new(), decls: declarations(body) });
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
    fn sheet(&mut self, t: &str) -> Rc<Vec<Rule>> {
        if let Some(x) = self.parsed.iter().find(|x| x.0 == t) {
            return x.1.clone();
        }
        let mut out = Vec::new();
        rules(&without_comments(t), &mut out, 0);
        let out = Rc::new(out);
        if self.parsed.len() >= 64 {
            self.parsed.remove(0);
        }
        self.parsed.push((t.to_string(), out.clone()));
        out
    }

    /// The sheets of the tree with this root, in order.
    fn sheets<P: Pagina>(&mut self, p: &P, root: Node) -> Vec<Rc<Vec<Rule>>> {
        let mut texts = Vec::new();
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            if p.kind(x) == Some(NodeKind::Element) && !self.forbidden.contains(&x) {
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
        texts.iter().map(|t| self.sheet(t)).collect()
    }

    /// Everything that the sheets and the attributes say about an element, without inheritance.
    pub fn props<P: Pagina>(&mut self, p: &P, el: Node, sheets: &Sheets) -> BTreeMap<String, String> {
        let mut root = el;
        while let Some(up) = p.parent(root) {
            root = up;
        }
        let known = sheets.0.borrow().get(&root).cloned();
        let list = known.unwrap_or_else(|| {
            let l = Rc::new(self.sheets(p, root));
            sheets.0.borrow_mut().insert(root, l.clone());
            l
        });
        let cx = Ctx::new(None, None, &Rc::default());
        let mut best: BTreeMap<&str, ((bool, bool, (u32, u32, u32)), &str)> = BTreeMap::new();
        for r in list.iter().flat_map(|s| s.iter()).filter(|r| r.pseudo.is_empty()) {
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
        for r in sheets.iter().flat_map(|s| s.iter()).filter(|r| r.pseudo == pseudo) {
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

    pub fn computed<P: Pagina>(&mut self, p: &P, el: Node, property: &str) -> Option<String> {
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
            for r in sheets.iter().flat_map(|s| s.iter()) {
                if !r.pseudo.is_empty() || !r.decls.iter().any(|d| d.0 == asked) {
                    continue;
                }
                let Some(weight) = r.on.weight(p, x, &cx) else { continue };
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
            match best.map(|b| b.1) {
                Some("initial") => return initial(p, x, property),
                Some(v) if v.eq_ignore_ascii_case("inherit") || (inherits && v.eq_ignore_ascii_case("unset")) => {}
                // (currentcolor)
                Some(v) if v.eq_ignore_ascii_case("currentcolor") && asked != "color" => {
                    asked = "color".into();
                    continue;
                }
                Some(v) if asked == "font-size" => {
                    let n = |s: &str| s.parse::<f64>().ok();
                    let (k, rest) = match (v.strip_suffix("em").filter(|v| !v.ends_with('r')).and_then(n), v.strip_suffix('%').and_then(n)) {
                        (Some(k), _) => (k, true),
                        (_, Some(k)) => (k / 100.0, true),
                        _ => (1.0, false),
                    };
                    if !rest {
                        return Some(if let Some(k) = v.strip_suffix("rem").and_then(n) { format!("{}px", k * 16.0) } else if let Some(k) = n(v) { format!("{k}px") } else { value(property, v) });
                    }
                    let up = p.parent(x).filter(|u| p.kind(*u) == Some(NodeKind::Element)).and_then(|u| self.computed(p, u, "font-size"));
                    return Some(format!("{}px", k * up.and_then(|t| n(t.trim_end_matches("px"))).unwrap_or(16.0)));
                }
                Some(v) => return Some(value(property, v)),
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
    if property.starts_with("--") || property == "font-family" || v.contains(['"', '\'', '(']) { v.to_string() } else { v.to_ascii_lowercase() }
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
