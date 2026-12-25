//! Container queries (CSS Conditional Rules 5, section 7): the prelude of `@container` read, written back and answered for
//! an element. Size features (`width`, `inline-size`, `aspect-ratio` …), `style()` with custom properties (and ranges),
//! `scroll-state()` read (answered as for a box that is not scrolled, stuck or snapped). Whoever lays out the page answers the
//! questions about boxes and values through `Ask`; our own page tree (`stil.rs`) does, and the page engine can too.
//!
//! An answer has three values: yes, no and "unknown"; only yes counts. An element with no container that fits the query
//! gets "unknown".

use crate::medii::{each, name_end, parts, plain, starts_name, Part};
use crate::socoteli::{Kind, Sums, Val};
use crate::tree::Node;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// What the questions need to know, about the elements around the one asking.
pub trait Ask {
    /// The element whose box holds this one in the flat tree (a slot, a host, the parent); `None` at the top.
    fn up(&mut self, n: Node) -> Option<Node>;
    /// A computed value of an element: `container-type`, `container-name`, `writing-mode`, `font-size` (in px), custom properties.
    fn value(&mut self, n: Node, property: &str) -> Option<String>;
    /// The size of the content box of an element; `None` = it has no box (or the page is not laid out).
    fn size(&mut self, n: Node) -> Option<(f64, f64)>;
    /// A value with its `var()` worked out for an element.
    fn resolve(&mut self, n: Node, text: &str) -> Option<String>;
    /// How far a scroll container can still scroll: (top, right, bottom, left) in px; `None` = not known (or no box).
    fn scrolling(&mut self, _n: Node) -> Option<[f64; 4]> {
        None
    }
    /// Which way the last relative scroll of a scroll container went, on each axis: (x, y), -1 = left / up, 1 = right /
    /// down, 0 = it never went on that axis; `None` = never scrolled so.
    fn scrolled(&mut self, _n: Node) -> Option<[i8; 2]> {
        None
    }
    /// How a custom property is registered for the element's document: (syntax, initial value); `None` = it is not.
    fn registered(&mut self, _n: Node, _name: &str) -> Option<(String, Option<String>)> {
        None
    }
    /// Whether a registered custom property is inherited; `None` = not known (then `unset` is taken as `initial`).
    fn inherits(&mut self, _n: Node, _name: &str) -> Option<bool> {
        None
    }
    /// The small viewport of the element's document (for `vw` … and for `cq*` with no container above); `None` = not known.
    fn viewport(&mut self, _n: Node) -> Option<(f64, f64)> {
        None
    }
}

/// One `<container-condition>`: a name, a query, or both.
#[derive(Debug, Clone)]
pub struct Condition {
    pub name: String,
    query: Option<Q>,
    /// The query has units of the root's letters, of the containers above or of the window.
    needs: Needs,
}
#[derive(Debug, Clone, Copy, Default)]
struct Needs {
    root: bool,
    above: bool,
}
fn needs(q: &Option<Q>) -> Needs {
    let Some(q) = q else { return Needs::default() };
    let t = q.text().to_ascii_lowercase();
    let b = t.as_bytes();
    // (A unit follows a figure or a dot.)
    let after = |w: &str| t.match_indices(w).any(|(i, _)| i > 0 && (b[i - 1].is_ascii_digit() || b[i - 1] == b'.'));
    // (In `style()` the values of properties come in too, with any unit.)
    let styled = t.contains("style(");
    Needs {
        root: styled || ["rem", "rex", "rch", "ric", "rcap", "rlh"].iter().any(|w| after(w)),
        above: styled || ["cq", "v", "sv", "lv", "dv"].iter().any(|w| after(w)),
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Container,
    Style,
    Scroll,
}
#[derive(Debug, Clone)]
enum Q {
    Not(Box<Q>),
    And(Vec<Q>),
    Or(Vec<Q>),
    /// `( … )` around a query.
    Group(Box<Q>),
    Size(Feature),
    /// `style(…)` or `scroll-state(…)`; with `true` the feature stands alone inside, without brackets of its own.
    Call(Mode, Box<Q>, bool),
    /// A feature of `style()`.
    Style(StyleFeature),
    /// `(stuck: top)` …
    Scroll(String, Option<String>),
    /// Well formed ("general enclosed"), but nobody knows what it means.
    Unknown(String),
}
#[derive(Debug, Clone)]
struct Feature {
    name: String,
    /// `min-` / `max-` / "".
    side: &'static str,
    left: Option<(&'static str, String)>,
    right: Option<(&'static str, String)>,
    text: String,
}
#[derive(Debug, Clone)]
enum StyleFeature {
    Has(String),
    Is(String, String),
    /// Values and the operators between them.
    Range(Vec<String>, Vec<&'static str>),
}

/// The prelude of an `@container` rule: its conditions, or `None` if the rule is wrong.
pub fn read(prelude: &str) -> Option<Vec<Condition>> {
    let t = plain(prelude);
    if depth(&t) > DEEPEST {
        return None;
    }
    crate::medii::pieces(&t).into_iter().map(condition).collect()
}
/// `conditionText` and each condition as (name, query), written back; `None` = the rule is wrong.
pub fn texts(prelude: &str) -> Option<(String, Vec<(String, String)>)> {
    let l = read(prelude)?;
    let each: Vec<(String, String)> = l.iter().map(|c| (c.name.clone(), c.query.as_ref().map(Q::text).unwrap_or_default())).collect();
    let all = each.iter().map(|(n, q)| if n.is_empty() { q.clone() } else if q.is_empty() { n.clone() } else { format!("{n} {q}") }).collect::<Vec<_>>().join(", ");
    Some((all, each))
}

/// How many brackets may be one inside the other.
const DEEPEST: u32 = 60;
fn depth(t: &str) -> u32 {
    let (mut d, mut most) = (0u32, 0);
    each(t, |_, c| match c {
        '(' | '[' | '{' => {
            d += 1;
            most = most.max(d);
        }
        ')' | ']' | '}' => d = d.saturating_sub(1),
        _ => {}
    });
    most
}

fn is(p: &Part, w: &str) -> bool {
    matches!(p, Part::Word(x) if x.eq_ignore_ascii_case(w))
}
fn condition(t: &str) -> Option<Condition> {
    let l = parts(t.trim())?;
    let first = l.first()?;
    if let Part::Word(w) = first {
        if !w.eq_ignore_ascii_case("not") {
            if ["none", "and", "or", "initial", "inherit", "unset", "default", "revert", "revert-layer", "revert-rule"].iter().any(|k| w.eq_ignore_ascii_case(k)) {
                return None;
            }
            let query = if l.len() > 1 { Some(query(&l[1..], Mode::Container)?) } else { None };
            return Some(Condition { name: w.to_string(), needs: needs(&query), query });
        }
    }
    let query = Some(query(&l, Mode::Container)?);
    Some(Condition { name: String::new(), needs: needs(&query), query })
}
/// `not <in-parens>`, or `<in-parens>` joined by only `and` or only `or`.
fn query(l: &[Part], mode: Mode) -> Option<Q> {
    if l.first().is_some_and(|p| is(p, "not")) {
        return if l.len() == 2 { Some(Q::Not(Box::new(in_parens(&l[1], mode)?))) } else { None };
    }
    let mut all = alloc::vec![in_parens(l.first()?, mode)?];
    let Some(join) = l.get(1) else { return all.pop() };
    let word = if is(join, "and") { "and" } else if is(join, "or") { "or" } else { return None };
    for two in l[1..].chunks(2) {
        match two {
            [j, p] if is(j, word) => all.push(in_parens(p, mode)?),
            _ => return None,
        }
    }
    Some(if word == "and" { Q::And(all) } else { Q::Or(all) })
}
fn in_parens(p: &Part, mode: Mode) -> Option<Q> {
    match p {
        Part::Word(_) => None,
        Part::Call(t) => {
            let n = name_end(t);
            let inner = &t[n + 1..t.len() - 1];
            let name = t[..n].to_ascii_lowercase();
            let deep = match (mode, name.as_str()) {
                (Mode::Container, "style") => Some(Mode::Style),
                (Mode::Container, "scroll-state") => Some(Mode::Scroll),
                _ => None,
            };
            Some(deep.and_then(|m| whole(inner, m).map(|(q, bare)| Q::Call(m, Box::new(q), bare))).unwrap_or_else(|| Q::Unknown(t.to_string())))
        }
        Part::Group(raw) => {
            let t = raw.trim();
            if let Some(l) = parts(t).filter(|l| !l.is_empty() && !(l.len() == 1 && matches!(l[0], Part::Word(_)))) {
                if let Some(q) = query(&l, mode) {
                    return Some(Q::Group(Box::new(q)));
                }
            }
            Some(leaf(t, mode).unwrap_or_else(|| Q::Unknown(format!("({raw})"))))
        }
    }
}
/// What is inside `style(…)` or `scroll-state(…)`: a query of features, or one feature.
fn whole(t: &str, mode: Mode) -> Option<(Q, bool)> {
    let t = t.trim();
    if let Some(l) = parts(t).filter(|l| !l.is_empty() && !(l.len() == 1 && matches!(l[0], Part::Word(_)))) {
        if let Some(q) = query(&l, mode) {
            return Some((q, false));
        }
    }
    leaf(t, mode).map(|q| (q, true))
}
fn leaf(t: &str, mode: Mode) -> Option<Q> {
    match mode {
        Mode::Container => feature(t).map(Q::Size),
        Mode::Style => style_feature(t).map(Q::Style),
        Mode::Scroll => scroll_feature(t),
    }
}

/// One kind of spaces.
fn spaced(t: &str) -> String {
    t.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}
/// What the lengths of a query are measured by: the letters of the container and of the root, the sides of the containers
/// above it (for `cq*`) and of the window.
#[derive(Debug, Clone, Copy)]
struct Letters {
    em: f64,
    rem: f64,
    lh: f64,
    rlh: f64,
    /// Width and height for `cqw` / `cqh`.
    cq: (f64, f64),
    view: (f64, f64),
    /// The container is written top to bottom (its inline axis is the height).
    vertical: bool,
}
/// (To see whether a value is a length: a box of 16px.)
const PLAIN: Letters = Letters { em: 16.0, rem: 16.0, lh: 16.0 * 1.15, rlh: 16.0 * 1.15, cq: (100.0, 100.0), view: (100.0, 100.0), vertical: false };
/// Lengths in a query.
fn unit(u: &str, c: &Letters) -> Option<Val> {
    let px = |n: f64| Some(Val { n, k: Kind::Length });
    let (em, rem) = (c.em, c.rem);
    let (iw, ih) = if c.vertical { (c.cq.1, c.cq.0) } else { c.cq };
    let (vw, vh) = c.view;
    match u {
        "px" => px(1.0),
        // (The letters as the layout of our own page tree has them.)
        "em" => px(em),
        "rem" => px(rem),
        "ex" | "ch" => px(em / 2.0),
        "rex" | "rch" => px(rem / 2.0),
        // (No ideographs to measure: 1em.)
        "ic" => px(em),
        "ric" => px(rem),
        "cap" => px(em * 0.7),
        "rcap" => px(rem * 0.7),
        "lh" => px(c.lh),
        "rlh" => px(c.rlh),
        // (Of the containers above the one asked, in its writing mode: CSS Conditional 5, 7.6.)
        "cqw" => px(c.cq.0 / 100.0),
        "cqh" => px(c.cq.1 / 100.0),
        "cqi" => px(iw / 100.0),
        "cqb" => px(ih / 100.0),
        "cqmin" => px(c.cq.0.min(c.cq.1) / 100.0),
        "cqmax" => px(c.cq.0.max(c.cq.1) / 100.0),
        "vw" | "svw" | "lvw" | "dvw" => px(vw / 100.0),
        "vh" | "svh" | "lvh" | "dvh" => px(vh / 100.0),
        "vi" | "svi" | "lvi" | "dvi" => px(if c.vertical { vh } else { vw } / 100.0),
        "vb" | "svb" | "lvb" | "dvb" => px(if c.vertical { vw } else { vh } / 100.0),
        "vmin" | "svmin" | "lvmin" | "dvmin" => px(vw.min(vh) / 100.0),
        "vmax" | "svmax" | "lvmax" | "dvmax" => px(vw.max(vh) / 100.0),
        "in" => px(96.0),
        "cm" => px(96.0 / 2.54),
        "mm" => px(9.6 / 2.54),
        "q" => px(2.4 / 2.54),
        "pt" => px(4.0 / 3.0),
        "pc" => px(16.0),
        "deg" => Some(Val { n: 1.0, k: Kind::Angle }),
        "rad" => Some(Val { n: 180.0 / core::f64::consts::PI, k: Kind::Angle }),
        "turn" => Some(Val { n: 360.0, k: Kind::Angle }),
        "grad" => Some(Val { n: 0.9, k: Kind::Angle }),
        "%" => Some(Val { n: 1.0, k: Kind::Percent }),
        "s" => Some(Val { n: 1.0, k: Kind::Time }),
        "ms" => Some(Val { n: 0.001, k: Kind::Time }),
        "dppx" | "x" => Some(Val { n: 1.0, k: Kind::Density }),
        "dpi" => Some(Val { n: 1.0 / 96.0, k: Kind::Density }),
        "dpcm" => Some(Val { n: 2.54 / 96.0, k: Kind::Density }),
        _ => None,
    }
}
/// A number with its unit, or a calculation, worked out.
fn amount(t: &str, c: &Letters) -> Option<Val> {
    let t = t.trim();
    let u = |w: &str| unit(w, c);
    let mut p = Sums { t, i: 0, unit: &u, word: &|_| None, deep: 0 };
    let v = if t.ends_with(')') { p.one()? } else { p.plain()? };
    p.space();
    (p.i == t.len()).then_some(v)
}

const SIZES: &[&str] = &["width", "height", "inline-size", "block-size", "aspect-ratio", "orientation"];
fn ranged(name: &str) -> bool {
    SIZES.contains(&name) && name != "orientation"
}
fn value_fits(name: &str, v: &str) -> bool {
    let w = v.to_ascii_lowercase();
    match name {
        "orientation" => w == "portrait" || w == "landscape",
        "aspect-ratio" => ratio(&w).is_some() || w.contains("var("),
        // (Worked out on the container, when it is asked.)
        _ if w.contains("var(") => true,
        _ => match amount(&w, &PLAIN) {
            Some(Val { k: Kind::Length, .. }) => true,
            Some(Val { n, k: Kind::Number }) => n == 0.0 && !w.ends_with(')'),
            _ => false,
        },
    }
}
fn ratio(w: &str) -> Option<f64> {
    let mut cut = None;
    let mut d = 0u32;
    each(w, |i, c| match c {
        '(' => d += 1,
        ')' => d = d.saturating_sub(1),
        '/' if d == 0 => cut = Some(i),
        _ => {}
    });
    let one = |t: &str| match amount(t, &PLAIN)? {
        Val { n, k: Kind::Number } if n >= 0.0 || t.trim().ends_with(')') => Some(n.max(0.0)),
        _ => None,
    };
    let (a, b) = match cut {
        Some(i) => (one(&w[..i])?, one(&w[i + 1..])?),
        None => (one(w)?, 1.0),
    };
    Some(if b == 0.0 { if a == 0.0 { f64::NAN } else { f64::INFINITY } } else { a / b })
}
/// Cuts at `<`, `>`, `=` outside brackets: the pieces and the operators (`None` = two operators that do not go together).
fn ranges(t: &str) -> Option<(Vec<&str>, Vec<&'static str>)> {
    let (mut cuts, mut d) = (Vec::new(), 0u32);
    each(t, |i, c| match c {
        '(' | '[' | '{' => d += 1,
        ')' | ']' | '}' => d = d.saturating_sub(1),
        '<' | '>' | '=' if d == 0 => cuts.push(i),
        _ => {}
    });
    let (mut l, mut ops, mut from, mut i) = (Vec::new(), Vec::new(), 0, 0);
    while i < cuts.len() {
        let at = cuts[i];
        let two = cuts.get(i + 1) == Some(&(at + 1)) && t[at + 1..].starts_with('=') && !t[at..].starts_with('=');
        ops.push(match (&t[at..=at], two) {
            ("<", false) => "<",
            ("<", true) => "<=",
            (">", false) => ">",
            (">", true) => ">=",
            _ => "=",
        });
        l.push(t[from..at].trim());
        from = at + if two { 2 } else { 1 };
        i += if two { 2 } else { 1 };
    }
    l.push(t[from..].trim());
    // (Two operators must point the same way, and `=` stands alone.)
    let fine = match &ops[..] {
        [_] => true,
        [x, y] => *x != "=" && *y != "=" && x.as_bytes()[0] == y.as_bytes()[0],
        _ => false,
    };
    (fine && l.iter().all(|p| !p.is_empty())).then_some((l, ops))
}
fn turned(op: &'static str) -> &'static str {
    match op {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        op => op,
    }
}
fn feature(t: &str) -> Option<Feature> {
    let lower = |n: &str| n.to_ascii_lowercase();
    if starts_name(t) {
        let n = name_end(t);
        let (whole, rest) = (lower(&t[..n]), t[n..].trim_start());
        let (side, name) = match whole.strip_prefix("min-").or_else(|| whole.strip_prefix("max-")) {
            Some(n) if ranged(n) => (if whole.starts_with("min") { "min-" } else { "max-" }, n.to_string()),
            _ => ("", whole.clone()),
        };
        if rest.is_empty() {
            return (side.is_empty() && SIZES.contains(&name.as_str())).then(|| Feature { text: whole.clone(), name, side, left: None, right: None });
        }
        if let Some(v) = rest.strip_prefix(':') {
            let v = spaced(v);
            return (SIZES.contains(&name.as_str()) && value_fits(&name, &v)).then(|| Feature { text: format!("{whole}: {v}"), name, side, left: None, right: Some((":", v)) });
        }
    }
    let (l, ops) = ranges(t)?;
    let known = |n: &str| starts_name(n) && name_end(n) == n.len() && ranged(&lower(n));
    match (&l[..], &ops[..]) {
        ([n, v], [op]) if known(n) && value_fits(&lower(n), v) => {
            let (name, v) = (lower(n), spaced(v));
            Some(Feature { text: format!("{name} {op} {v}"), name, side: "", left: None, right: Some((op, v)) })
        }
        ([v, n], [op]) if known(n) && value_fits(&lower(n), v) => {
            let (name, v) = (lower(n), spaced(v));
            Some(Feature { text: format!("{v} {op} {name}"), name, side: "", left: None, right: Some((turned(op), v)) })
        }
        ([a, n, b], [x, y]) if known(n) && value_fits(&lower(n), a) && value_fits(&lower(n), b) => {
            let (name, a, b) = (lower(n), spaced(a), spaced(b));
            Some(Feature { text: format!("{a} {x} {name} {y} {b}"), name, side: "", left: Some((turned(x), a)), right: Some((y, b)) })
        }
        _ => None,
    }
}

/// A value of a declaration: no `;`, no `!` (but `!important` at its end), brackets that close.
fn declared(v: &str) -> Option<String> {
    let mut v = v.trim();
    let l = v.to_ascii_lowercase();
    if let Some(i) = l.rfind('!').filter(|i| l[i + 1..].trim() == "important") {
        v = v[..i].trim_end();
    }
    let mut bad = false;
    each(v, |_, c| bad |= c == ';' || c == '!');
    let mut open = 0i32;
    each(v, |_, c| match c {
        '(' | '[' | '{' => open += 1,
        ')' | ']' | '}' => {
            open -= 1;
            bad |= open < 0;
        }
        _ => {}
    });
    (!bad && open == 0).then(|| v.to_string())
}
fn style_feature(t: &str) -> Option<StyleFeature> {
    let t = t.trim();
    if t.starts_with("--") && starts_name(t) {
        let n = name_end(t);
        let rest = t[n..].trim_start();
        if rest.is_empty() {
            return Some(StyleFeature::Has(t[..n].to_string()));
        }
        if let Some(v) = rest.strip_prefix(':') {
            return Some(StyleFeature::Is(t[..n].to_string(), declared(v)?));
        }
    }
    let (l, ops) = ranges(t)?;
    if l.iter().any(|p| declared(p).is_none_or(|d| d.is_empty()) || p.contains(':')) {
        return None;
    }
    Some(StyleFeature::Range(l.into_iter().map(spaced).collect(), ops))

}
fn scroll_feature(t: &str) -> Option<Q> {
    let t = t.trim();
    let n = if starts_name(t) { name_end(t) } else { return None };
    let name = t[..n].to_ascii_lowercase();
    let sides: &[&str] = &["top", "right", "bottom", "left", "block-start", "inline-start", "block-end", "inline-end"];
    let words: Vec<&str> = match name.as_str() {
        "stuck" => sides.to_vec(),
        "snapped" => alloc::vec!["x", "y", "block", "inline", "both"],
        "scrollable" | "scrolled" => sides.iter().copied().chain(["x", "y", "block", "inline"]).collect(),
        _ => return None,
    };
    let rest = t[n..].trim_start();
    if rest.is_empty() {
        return Some(Q::Scroll(name, None));
    }
    let w = rest.strip_prefix(':')?.trim().to_ascii_lowercase();
    (w == "none" || words.contains(&w.as_str())).then(|| Q::Scroll(name, Some(w)))
}

impl Q {
    fn text(&self) -> String {
        let list = |l: &[Q], by: &str| l.iter().map(Q::text).collect::<Vec<_>>().join(by);
        match self {
            Q::Not(q) => format!("not {}", q.text()),
            Q::And(l) => list(l, " and "),
            Q::Or(l) => list(l, " or "),
            Q::Group(q) => format!("({})", q.text()),
            Q::Size(f) => format!("({})", f.text),
            Q::Call(m, q, bare) => {
                let inner = match &**q {
                    Q::Style(_) | Q::Scroll(..) if *bare => {
                        let t = q.text();
                        t.strip_prefix('(').and_then(|t| t.strip_suffix(')')).map_or(t.clone(), String::from)
                    }
                    q => q.text(),
                };
                format!("{}({inner})", if *m == Mode::Style { "style" } else { "scroll-state" })
            }
            Q::Style(StyleFeature::Has(n)) => format!("({n})"),
            Q::Style(StyleFeature::Is(n, v)) => format!("({n}: {v})"),
            Q::Style(StyleFeature::Range(l, ops)) => {
                let mut out = String::from("(");
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                        out.push_str(ops[i - 1]);
                        out.push(' ');
                    }
                    out.push_str(v);
                }
                out.push(')');
                out
            }
            Q::Scroll(n, None) => format!("({n})"),
            Q::Scroll(n, Some(w)) => format!("({n}: {w})"),
            Q::Unknown(t) => t.clone(),
        }
    }
    /// Is something in it unknown ("general enclosed")? Then it never holds (CSS Conditional 5, 7.2).
    fn unknown(&self) -> bool {
        match self {
            Q::Unknown(_) => true,
            Q::Not(q) | Q::Group(q) | Q::Call(_, q, _) => q.unknown(),
            Q::And(l) | Q::Or(l) => l.iter().any(Q::unknown),
            _ => false,
        }
    }
    /// Can an element whose `container-type` is this answer every feature of the query?
    fn fits(&self, size: (bool, bool), scroll: bool) -> bool {
        match self {
            Q::Not(q) | Q::Group(q) => q.fits(size, scroll),
            Q::And(l) | Q::Or(l) => l.iter().all(|q| q.fits(size, scroll)),
            Q::Size(f) => match f.name.as_str() {
                "width" | "inline-size" => size.0,
                "height" | "block-size" => size.1,
                _ => size.0 && size.1,
            },
            Q::Call(Mode::Scroll, ..) => scroll,
            _ => true,
        }
    }
    fn holds(&self, x: Node, a: &mut dyn Ask, c: &Box_) -> Option<bool> {
        match self {
            Q::Unknown(_) => None,
            Q::Not(q) => q.holds(x, a, c).map(|v| !v),
            Q::Group(q) | Q::Call(_, q, _) => q.holds(x, a, c),
            Q::And(l) => {
                let mut v = Some(true);
                for q in l {
                    match q.holds(x, a, c) {
                        Some(false) => return Some(false),
                        None => v = None,
                        _ => {}
                    }
                }
                v
            }
            Q::Or(l) => {
                let mut v = Some(false);
                for q in l {
                    match q.holds(x, a, c) {
                        Some(true) => return Some(true),
                        None => v = None,
                        _ => {}
                    }
                }
                v
            }
            Q::Size(f) => f.holds(x, a, c),
            Q::Style(s) => Some(s.holds(x, a, c)),
            Q::Scroll(name, w) if name == "scrollable" || name == "scrolled" => {
                // (Each side: top, right, bottom, left. `scrollable`: it can still go there; `scrolled`: the last relative
                // scroll on that axis went there.)
                let sides = if name == "scrollable" {
                    let Some(left) = a.scrolling(x) else { return Some(w.as_deref() == Some("none")) };
                    left.map(|v| v >= 0.5)
                } else {
                    let Some([h, v]) = a.scrolled(x) else { return Some(w.as_deref() == Some("none")) };
                    [v < 0, h > 0, v > 0, h < 0]
                };
                let can = |i: usize| sides[i];
                let any = (0..4).any(can);
                let Some(w) = w.as_deref() else { return Some(any) };
                let mode = a.value(x, "writing-mode").unwrap_or_default();
                let rtl = a.value(x, "direction").is_some_and(|d| d == "rtl");
                // (Logical sides as physical ones: 0 top, 1 right, 2 bottom, 3 left.)
                let (bs, be, is, ie) = match mode.as_str() {
                    "vertical-rl" | "sideways-rl" | "tb" | "tb-rl" => (1, 3, if rtl { 2 } else { 0 }, if rtl { 0 } else { 2 }),
                    "vertical-lr" => (3, 1, if rtl { 2 } else { 0 }, if rtl { 0 } else { 2 }),
                    "sideways-lr" => (3, 1, if rtl { 0 } else { 2 }, if rtl { 2 } else { 0 }),
                    _ => (0, 2, if rtl { 1 } else { 3 }, if rtl { 3 } else { 1 }),
                };
                Some(match w {
                    "none" => !any,
                    "top" => can(0),
                    "right" => can(1),
                    "bottom" => can(2),
                    "left" => can(3),
                    "x" => can(1) || can(3),
                    "y" => can(0) || can(2),
                    "block-start" => can(bs),
                    "block-end" => can(be),
                    "inline-start" => can(is),
                    "inline-end" => can(ie),
                    "block" => can(bs) || can(be),
                    "inline" => can(is) || can(ie),
                    _ => false,
                })
            }
            // (Nothing here sticks or snaps.)
            Q::Scroll(_, w) => Some(w.as_deref() == Some("none")),
        }
    }
}
/// What is known of the container being asked.
struct Box_ {
    /// Width and height of its content box.
    size: Option<(f64, f64)>,
    vertical: bool,
    letters: Letters,
}
impl Feature {
    fn holds(&self, x: Node, a: &mut dyn Ask, c: &Box_) -> Option<bool> {
        let (w, h) = c.size?;
        let (inline, block) = if c.vertical { (h, w) } else { (w, h) };
        let own = match self.name.as_str() {
            "width" => w,
            "height" => h,
            "inline-size" => inline,
            "block-size" => block,
            "aspect-ratio" => if h == 0.0 { if w == 0.0 { f64::NAN } else { f64::INFINITY } } else { w / h },
            _ => {
                let now = if h >= w { "portrait" } else { "landscape" };
                return Some(match &self.right {
                    Some((_, v)) => v.eq_ignore_ascii_case(now),
                    None => true,
                });
            }
        };
        if self.right.is_none() {
            return Some(own != 0.0 && !own.is_nan());
        }
        let near = |a: f64, b: f64| a == b || (a - b).abs() < 1e-9 * (1.0 + a.abs());
        let mut one = |(op, v): &(&'static str, String)| -> Option<bool> {
            let v = if crate::inlocuire::substitutes(v) { a.resolve(x, v)? } else { v.clone() };
            if self.name != "aspect-ratio" && !value_fits(&self.name, &v) {
                return None;
            }
            let n = if self.name == "aspect-ratio" { ratio(&v.to_ascii_lowercase())? } else { amount(&v.to_ascii_lowercase(), &c.letters)?.n };
            Some(match match (*op, self.side) { (":", "min-") => ">=", (":", "max-") => "<=", (op, _) => op } {
                "<" => own < n && !near(own, n),
                "<=" => own <= n || near(own, n),
                ">" => own > n && !near(own, n),
                ">=" => own >= n || near(own, n),
                _ => near(own, n),
            })
        };
        let l = match &self.left { Some(v) => one(v)?, None => true };
        let r = match &self.right { Some(v) => one(v)?, None => true };
        Some(l && r)
    }
}
/// Two values of a registered custom property, the same once computed for the container?
fn same(syntax: &str, x: &str, y: &str, c: &Box_) -> bool {
    let s = syntax.to_ascii_lowercase();
    let numeric = ["<length", "<number", "<integer", "<percentage", "<angle", "<time", "<resolution"].iter().any(|k| s.contains(k));
    if numeric {
        if let (Some(p), Some(q)) = (amount(&x.to_ascii_lowercase(), &c.letters), amount(&y.to_ascii_lowercase(), &c.letters)) {
            let zero = |v: &Val| v.k == Kind::Number && v.n == 0.0;
            let kinds = p.k == q.k || (zero(&p) && q.k == Kind::Length) || (zero(&q) && p.k == Kind::Length);
            return kinds && (p.n == q.n || (p.n - q.n).abs() < 1e-6 * (1.0 + p.n.abs()));
        }
    }
    if s.contains("<color>") {
        let black = [0.0, 0.0, 0.0, 1.0];
        if let (Some((p, _)), Some((q, _))) = (crate::culoare::oklab(x, black), crate::culoare::oklab(y, black)) {
            return p.iter().zip(q.iter()).all(|(a, b)| (a - b).abs() < 1e-5);
        }
    }
    spaced(x) == spaced(y)
}
impl StyleFeature {
    fn holds(&self, x: Node, a: &mut dyn Ask, c: &Box_) -> bool {
        match self {
            StyleFeature::Has(n) => match a.registered(x, n) {
                // (A registered property is there when it is not its initial value.)
                Some((syntax, initial)) => match (a.value(x, n), initial) {
                    (Some(o), Some(i)) => !same(&syntax, &o, &i, c),
                    (o, i) => o.is_some() != i.is_some(),
                },
                None => a.value(x, n).is_some(),
            },
            StyleFeature::Is(n, v) if a.registered(x, n).is_some() => {
                // Compared as computed values, in the syntax of the registration (CSS Conditional 5, 7.4).
                let Some((syntax, initial)) = a.registered(x, n) else { return false };
                let own = a.value(x, n).or_else(|| initial.clone());
                let want = match v.trim().to_ascii_lowercase().as_str() {
                    "initial" => initial,
                    "inherit" => a.up(x).and_then(|u| a.value(u, n)),
                    "unset" if a.inherits(x, n) == Some(true) => a.up(x).and_then(|u| a.value(u, n)).or_else(|| initial.clone()),
                    "unset" => initial,
                    _ if crate::inlocuire::substitutes(v) => a.resolve(x, v),
                    _ => Some(v.clone()),
                };
                match (own, want) {
                    (Some(o), Some(w)) => same(&syntax, &o, &w, c),
                    (None, None) => true,
                    _ => false,
                }
            }
            StyleFeature::Is(n, v) => {
                // (The text as it is: spaces inside are not collapsed.)
                let own = a.value(x, n).map(|v| v.trim().to_string());
                // (The words of the cascade: what the container has from them.)
                match v.trim().to_ascii_lowercase().as_str() {
                    "initial" => return own.is_none(),
                    "inherit" | "unset" => {
                        let up = a.up(x).and_then(|u| a.value(u, n)).map(|v| v.trim().to_string());
                        return own == up;
                    }
                    _ => {}
                }
                let want = if crate::inlocuire::substitutes(v) { a.resolve(x, v).map(|v| v.trim().to_string()) } else { Some(v.trim().to_string()) };
                match (own, want) {
                    (Some(o), Some(w)) => o == w,
                    (None, Some(w)) => w.is_empty(),
                    (None, None) => true,
                    _ => false,
                }
            }
            StyleFeature::Range(l, ops) => {
                let mut vals = Vec::new();
                for v in l {
                    let t = if v.starts_with("--") && name_end(v) == v.len() { a.value(x, v) } else if crate::inlocuire::substitutes(v) { a.resolve(x, v) } else { Some(v.clone()) };
                    let Some(n) = t.and_then(|t| amount(&t.to_ascii_lowercase(), &c.letters)) else { return false };
                    vals.push(n);
                }
                // (A zero without a unit goes with a length: `0 = 0px`.)
                let zero = |v: &Val| v.k == Kind::Number && v.n == 0.0;
                if vals.windows(2).any(|w| w[0].k != w[1].k && !(zero(&w[0]) && w[1].k == Kind::Length) && !(zero(&w[1]) && w[0].k == Kind::Length)) {
                    return false;
                }
                ops.iter().enumerate().all(|(i, op)| {
                    let (p, q) = (vals[i].n, vals[i + 1].n);
                    match *op {
                        "<" => p < q,
                        "<=" => p <= q,
                        ">" => p > q,
                        ">=" => p >= q,
                        _ => p == q,
                    }
                })
            }
        }
    }
}

impl Condition {
    /// Does it hold for `el` (`itself` = `el` may be its own container: it is the element of a pseudo-element)?
    pub fn holds(&self, el: Node, itself: bool, a: &mut dyn Ask) -> bool {
        if self.query.as_ref().is_some_and(Q::unknown) {
            return false;
        }
        let mut at = if itself { Some(el) } else { a.up(el) };
        while let Some(x) = at {
            let kind = a.value(x, "container-type").unwrap_or_default().to_ascii_lowercase();
            let size = (kind.contains("size"), kind.split_ascii_whitespace().any(|w| w == "size"));
            let scroll = kind.contains("scroll-state");
            let named = self.name.is_empty() || a.value(x, "container-name").is_some_and(|n| n.split_ascii_whitespace().any(|w| w == self.name));
            let mut vertical = || a.value(x, "writing-mode").is_some_and(|w| w.starts_with("vertical") || w.starts_with("sideways") || w.starts_with("tb"));
            let v = size.0 && vertical();
            let axes = if v { (size.1, true) } else { size };
            if named && self.query.as_ref().is_none_or(|q| q.fits(axes, scroll)) {
                let Some(q) = &self.query else { return true };
                // (`vi`, `cqi` … in the writing mode of the container, whatever kind it is.)
                let down = v || (!size.0 && a.value(x, "writing-mode").is_some_and(|w| w.starts_with("vertical") || w.starts_with("sideways") || w.starts_with("tb")));
                let letters = self.letters(x, down, a);
                let c = Box_ { size: if size.0 { a.size(x) } else { None }, vertical: v, letters };
                return q.holds(x, a, &c) == Some(true);
            }
            at = a.up(x);
        }
        false
    }
}
impl Condition {
    /// What the lengths of the query are measured by, for the container `x`.
    fn letters(&self, x: Node, vertical: bool, a: &mut dyn Ask) -> Letters {
        let em = px(a.value(x, "font-size")).unwrap_or(16.0);
        let lh = line(a, x, em);
        let mut c = Letters { em, rem: 16.0, lh, rlh: 16.0 * 1.15, cq: (f64::NAN, f64::NAN), view: (f64::NAN, f64::NAN), vertical };
        if self.needs.root {
            let (mut root, mut n) = (x, 0);
            while let Some(u) = a.up(root).filter(|_| n < 4000) {
                root = u;
                n += 1;
            }
            c.rem = px(a.value(root, "font-size")).unwrap_or(16.0);
            c.rlh = line(a, root, c.rem);
        }
        if self.needs.above {
            let view = a.viewport(x).unwrap_or((f64::NAN, f64::NAN));
            c.view = view;
            let (mut w, mut h) = (None, None);
            let (mut at, mut n) = (a.up(x), 0);
            while let Some(y) = at.filter(|_| n < 4000 && (w.is_none() || h.is_none())) {
                n += 1;
                let kind = a.value(y, "container-type").unwrap_or_default().to_ascii_lowercase();
                let both = kind.split_ascii_whitespace().any(|k| k == "size");
                if both || kind.split_ascii_whitespace().any(|k| k == "inline-size") {
                    let down = !both && a.value(y, "writing-mode").is_some_and(|m| m.starts_with("vertical") || m.starts_with("sideways") || m.starts_with("tb"));
                    if let Some(s) = a.size(y) {
                        if w.is_none() && (both || !down) {
                            w = Some(s.0);
                        }
                        if h.is_none() && (both || down) {
                            h = Some(s.1);
                        }
                    }
                }
                at = a.up(y);
            }
            c.cq = (w.unwrap_or(view.0), h.unwrap_or(view.1));
        }
        c
    }
}
fn px(v: Option<String>) -> Option<f64> {
    v?.trim().strip_suffix("px")?.parse().ok()
}
/// The height of a line of an element, in px.
fn line(a: &mut dyn Ask, n: Node, em: f64) -> f64 {
    let v = a.value(n, "line-height").unwrap_or_default();
    let v = v.trim();
    if let Some(p) = v.strip_suffix("px").and_then(|t| t.parse::<f64>().ok()) {
        return p;
    }
    if let Some(p) = v.strip_suffix('%').and_then(|t| t.parse::<f64>().ok()) {
        return p * em / 100.0;
    }
    match v.parse::<f64>() {
        Ok(k) => k * em,
        _ => em * 1.15,
    }
}
/// A `style(…)` test of `if()` (what is inside its brackets), answered for the element itself: CSS Values 5, 7.3.
/// `None` = not a style query.
pub fn style_holds(inside: &str, el: Node, a: &mut dyn Ask) -> Option<bool> {
    let c = read(&format!("style({inside})"))?.into_iter().next()?;
    let q = c.query.as_ref()?;
    if q.unknown() {
        return Some(false);
    }
    let letters = c.letters(el, false, a);
    let b = Box_ { size: None, vertical: false, letters };
    Some(q.holds(el, a, &b) == Some(true))
}
/// All of a list (the conditions of one rule) and those of the rules around it.
#[derive(Debug)]
pub struct When {
    pub conditions: Vec<Condition>,
    pub above: Option<alloc::rc::Rc<When>>,
}
impl When {
    pub fn holds(&self, el: Node, itself: bool, a: &mut dyn Ask) -> bool {
        self.conditions.iter().any(|c| c.holds(el, itself, a)) && self.above.as_ref().is_none_or(|w| w.holds(el, itself, a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_back() {
        for (q, t) in [
            ("(  wiDTh  )", "(width)"), ("(width:100px)", "(width: 100px)"), ("(   MAX-WIDTH:100px  )", "(max-width: 100px)"), ("(100px>WIDTH>10px)", "(100px > width > 10px)"),
            ("(calc(1em + 1px) >= width >= max(10em, 10px))", "(calc(1em + 1px) >= width >= max(10em, 10px))"), ("(width),(height) ,--foo ,--bar", "(width), (height), --foo, --bar"),
            ("NAMe   (inline-sizE  < 1300px )", "NAMe (inline-size < 1300px)"), ("STYLE(--foo: bar)", "style(--foo: bar)"), ("(width=100px)", "(width = 100px)"),
            ("style(--x > 0)", "style(--x > 0)"), ("(scroll-state(stuck: top))", "(scroll-state(stuck: top))"), ("not (width <= 500px)", "not (width <= 500px)"),
        ] {
            assert_eq!(texts(q).map(|x| x.0).as_deref(), Some(t), "{q}");
        }
        for bad in ["", "(width),", ",(width)", "name screen", "foo foo not (width)", "1px not (width)", "none not (width)", "and", "name (width) and", "\"foo\" (width)"] {
            assert!(read(bad).is_none(), "{bad}");
        }
    }
}
