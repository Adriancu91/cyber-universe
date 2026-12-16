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

type Decl = (String, String, bool);
struct Rule {
    on: List,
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
            if let Ok(on) = selectors::parse(head) {
                out.push(Rule { on, decls: declarations(body) });
            }
        }
    }
}

const INHERITED: &[&str] = &["color", "visibility", "cursor", "direction", "font-family", "font-size", "font-style", "font-weight", "letter-spacing", "line-height", "list-style-type", "pointer-events", "text-align", "text-indent", "text-transform", "white-space", "word-spacing"];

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
            let mut best: Option<((bool, bool, (u32, u32, u32)), &str)> = None;
            for r in sheets.iter().flat_map(|s| s.iter()) {
                if !r.decls.iter().any(|d| d.0 == asked) {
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
    if property.ends_with("color") {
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
    if property.starts_with("--") || v.contains(['"', '\'', '(']) { v.to_string() } else { v.to_ascii_lowercase() }
}

/// Without any rule: the first values, and what the browser's own sheet says of `display`.
fn initial<P: Pagina>(p: &P, el: Node, property: &str) -> Option<String> {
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
            _ if property.starts_with("margin-") || property.starts_with("padding-") => "0px",
            _ => return None,
        }
        .into(),
    )
}

/// A colour as `getComputedStyle` writes it.
fn color(v: &str) -> Option<String> {
    let v = v.to_ascii_lowercase();
    if v == "transparent" {
        return Some("rgba(0, 0, 0, 0)".into());
    }
    let rgb = |n: u32| format!("rgb({}, {}, {})", n >> 16 & 255, n >> 8 & 255, n & 255);
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            3 => Some(rgb((n >> 8) * 0x110000 | (n >> 4 & 15) * 0x1100 | (n & 15) * 0x11)),
            6 => Some(rgb(n)),
            _ => None,
        };
    }
    if let Some(t) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")).and_then(|t| t.strip_suffix(')')) {
        let part: Vec<&str> = t.split([',', ' ', '/']).filter(|x| !x.is_empty()).collect();
        return match part.as_slice() {
            [a, b, c] | [a, b, c, "1"] => Some(format!("rgb({a}, {b}, {c})")),
            [a, b, c, d] => Some(format!("rgba({a}, {b}, {c}, {d})")),
            _ => None,
        };
    }
    NAMES.iter().find(|n| n.0 == v).map(|n| rgb(n.1))
}

/// CSS Color 4, "named colors": those that tests use.
const NAMES: &[(&str, u32)] = &[
    ("aqua", 0x00ffff), ("black", 0), ("blue", 0x0000ff), ("brown", 0xa52a2a), ("coral", 0xff7f50), ("crimson", 0xdc143c), ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkgreen", 0x006400), ("fuchsia", 0xff00ff), ("gold", 0xffd700),
    ("gray", 0x808080), ("green", 0x008000), ("grey", 0x808080), ("hotpink", 0xff69b4), ("indigo", 0x4b0082), ("lightblue", 0xadd8e6), ("lightgreen", 0x90ee90), ("lime", 0x00ff00), ("magenta", 0xff00ff), ("maroon", 0x800000), ("navy", 0x000080),
    ("olive", 0x808000), ("orange", 0xffa500), ("pink", 0xffc0cb), ("purple", 0x800080), ("red", 0xff0000), ("salmon", 0xfa8072), ("silver", 0xc0c0c0), ("tan", 0xd2b48c), ("teal", 0x008080), ("tomato", 0xff6347), ("violet", 0xee82ee),
    ("white", 0xffffff), ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];
