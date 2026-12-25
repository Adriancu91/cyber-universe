//! Media queries (Media Queries 5, 3 "Syntax" and 2.4 "Evaluating"): read, written back and answered. For `matchMedia`,
//! `@media` and `media="…"`; whoever draws the page can use it for its sheets too.
//!
//! An answer has three values: yes, no and "unknown" (a feature or a value that nobody knows), and only yes counts.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::socoteli::{Kind as Measure, Sums, Val};

/// What the questions are about.
pub struct View<'a> {
    pub width: f64,
    pub height: f64,
    /// Of the whole screen.
    pub device: (f64, f64),
    /// Points of the screen in one `px`.
    pub density: f64,
    /// The page is being printed: `print` holds, `screen` does not.
    pub paper: bool,
    /// The word that answers a feature (`prefers-color-scheme` → `dark`); `None` = the usual one.
    pub word: &'a dyn Fn(&str) -> Option<String>,
}

impl View<'_> {
    pub fn plain(width: f64, height: f64) -> View<'static> {
        View { width, height, device: (width, height), density: 1.0, paper: false, word: &|_| None }
    }
}

enum Cond {
    Not(Box<Cond>),
    And(Vec<Cond>),
    Or(Vec<Cond>),
    Feature(Feature),
    /// Well formed, but nobody knows what it means.
    Unknown(String),
}
struct Feature {
    name: String,
    /// `min-` or `max-` in front of it.
    side: &'static str,
    /// `value op name`.
    left: Option<(&'static str, Value)>,
    /// `name op value`, where `:` is an op.
    right: Option<(&'static str, Value)>,
    text: String,
}
#[derive(Clone)]
enum Value {
    Word(String),
    Px(f64),
    Number(f64),
    Dppx(f64),
}
struct Query {
    modifier: &'static str,
    kind: Option<String>,
    cond: Option<Cond>,
}

/// Does the list of queries hold? An empty one does.
pub fn matches(list: &str, view: &View) -> bool {
    let list = plain(list);
    if list.trim().is_empty() {
        return true;
    }
    let list = in_view(&list, view);
    pieces(&list).iter().any(|q| query(q).is_some_and(|q| q.holds(view)))
}

/// The units of the window (`vw`, `svh`, `vmin` …) and of the container (`cqw` …, which here are those of the small
/// viewport: CSS Conditional 5, 7.6) written in px, by the size of the view the query is asked for.
fn in_view(t: &str, view: &View) -> String {
    let b = t.as_bytes();
    let (mut out, mut from, mut i) = (String::new(), 0, 0);
    while i < b.len() {
        let starts = (b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'.' || b[i - 1] == b'_'));
        if !starts {
            i += 1;
            continue;
        }
        let a = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || ((b[i] == b'e' || b[i] == b'E') && b.get(i + 1).is_some_and(|c| c.is_ascii_digit() || *c == b'-' || *c == b'+'))) {
            i += if b[i] == b'e' || b[i] == b'E' { 2 } else { 1 };
        }
        let u = i;
        while i < b.len() && b[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = t[u..i].to_ascii_lowercase();
        let unit = unit.strip_prefix(['s', 'l', 'd']).filter(|r| r.starts_with('v')).unwrap_or(&unit);
        let (w, h) = (view.width / 100.0, view.height / 100.0);
        let k = match unit {
            "vw" | "vi" | "cqw" | "cqi" => Some(w),
            "vh" | "vb" | "cqh" | "cqb" => Some(h),
            "vmin" | "cqmin" => Some(w.min(h)),
            "vmax" | "cqmax" => Some(w.max(h)),
            _ => None,
        };
        if let (Some(k), Ok(n)) = (k, t[a..u].parse::<f64>()) {
            out.push_str(&t[from..a]);
            out.push_str(&format!("{}px", short(n * k)));
            from = i;
        }
    }
    out.push_str(&t[from..]);
    out
}

/// Every query of a list as it is written back; a wrong one is `not all`.
pub fn texts(list: &str) -> Vec<String> {
    let list = plain(list);
    if list.trim().is_empty() {
        return Vec::new();
    }
    pieces(&list).iter().map(|q| query(q).map_or_else(|| "not all".into(), |q| q.text())).collect()
}

/// Without comments; what was left open is closed.
pub(crate) fn plain(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        out.push(' ');
        rest = rest[i + 2..].find("*/").map_or("", |e| &rest[i + 2 + e + 2..]);
    }
    out.push_str(rest);
    let mut open = Vec::new();
    each(&out, |_, c| match c {
        '(' => open.push(')'),
        '[' => open.push(']'),
        '{' => open.push('}'),
        ')' | ']' | '}' if open.last() == Some(&c) => {
            open.pop();
        }
        _ => {}
    });
    out.extend(open.into_iter().rev());
    out
}

/// Calls `f` for every character outside quotes and escapes.
pub(crate) fn each(t: &str, mut f: impl FnMut(usize, char)) {
    let (mut quote, mut skip) = (None, false);
    for (i, c) in t.char_indices() {
        if skip {
            skip = false;
        } else if c == '\\' {
            skip = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else {
            f(i, c);
        }
    }
}

/// Cuts at the commas outside brackets.
pub(crate) fn pieces(t: &str) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (Vec::new(), 0u32, 0);
    each(t, |i, c| match c {
        '(' | '[' | '{' => depth += 1,
        ')' | ']' | '}' => depth = depth.saturating_sub(1),
        ',' if depth == 0 => {
            out.push(&t[from..i]);
            from = i + 1;
        }
        _ => {}
    });
    out.push(&t[from..]);
    out
}

/// The end of the bracket that opens at the start of `t`.
pub(crate) fn closed(t: &str) -> Option<usize> {
    let (mut open, mut end, mut bad) = (Vec::new(), None, false);
    each(t, |i, c| {
        if end.is_some() || bad {
            return;
        }
        match c {
            '(' => open.push(')'),
            '[' => open.push(']'),
            '{' => open.push('}'),
            ')' | ']' | '}' => {
                bad = open.pop() != Some(c);
                if !bad && open.is_empty() {
                    end = Some(i);
                }
            }
            _ => {}
        }
    });
    end
}

pub(crate) enum Part<'a> {
    Word(&'a str),
    /// What is between its parentheses.
    Group(&'a str),
    /// A function: whole.
    Call(&'a str),
}
pub(crate) fn name_end(t: &str) -> usize {
    let mut skip = false;
    for (i, c) in t.char_indices() {
        if skip {
            skip = false;
        } else if c == '\\' {
            skip = true;
        } else if !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c as u32 >= 0x80) {
            return i;
        }
    }
    t.len()
}
pub(crate) fn starts_name(t: &str) -> bool {
    let b = t.trim_start_matches('-');
    b.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '\\' || c as u32 >= 0x80) || (t.starts_with("--") && name_end(t) > 1)
}
/// Cuts a condition into its words and brackets; `None` = something else is there.
pub(crate) fn parts(t: &str) -> Option<Vec<Part<'_>>> {
    let (mut out, mut rest) = (Vec::new(), t.trim());
    while !rest.is_empty() {
        let used = if rest.starts_with('(') {
            let e = closed(rest)?;
            out.push(Part::Group(&rest[1..e]));
            e + 1
        } else if starts_name(rest) {
            let n = name_end(rest);
            if rest[n..].starts_with('(') {
                let e = n + closed(&rest[n..])?;
                out.push(Part::Call(&rest[..=e]));
                e + 1
            } else {
                out.push(Part::Word(&rest[..n]));
                n
            }
        } else {
            return None;
        };
        rest = rest[used..].trim_start();
    }
    Some(out)
}

/// How many brackets may be one inside the other: more is no query (and the host's stack stays small).
const DEEPEST: u32 = 60;

fn query(t: &str) -> Option<Query> {
    let (mut depth, mut most) = (0u32, 0);
    each(t, |_, c| match c {
        '(' | '[' | '{' => {
            depth += 1;
            most = most.max(depth);
        }
        ')' | ']' | '}' => depth = depth.saturating_sub(1),
        _ => {}
    });
    if most > DEEPEST {
        return None;
    }
    let l = parts(t)?;
    let (mut i, mut modifier) = (0, "");
    let word = |i: usize| match l.get(i) {
        Some(Part::Word(w)) => Some(w.to_ascii_lowercase()),
        _ => None,
    };
    match word(0).as_deref() {
        None => return Some(Query { modifier: "", kind: None, cond: Some(condition(&l, true)?) }),
        Some("not") if word(1).is_none() => return Some(Query { modifier: "", kind: None, cond: Some(condition(&l, true)?) }),
        Some("not") => (modifier, i) = ("not", 1),
        Some("only") => (modifier, i) = ("only", 1),
        _ => {}
    }
    let kind = word(i).filter(|k| !matches!(k.as_str(), "not" | "only" | "and" | "or" | "layer"))?;
    let cond = match l.get(i + 1) {
        None => None,
        Some(_) if word(i + 1).as_deref() == Some("and") => Some(condition(&l[i + 2..], false)?),
        _ => return None,
    };
    Some(Query { modifier, kind: Some(kind), cond })
}

/// `or` = it may stand here (not after a type).
fn condition(l: &[Part], or: bool) -> Option<Cond> {
    let is = |p: &Part, w: &str| matches!(p, Part::Word(x) if x.eq_ignore_ascii_case(w));
    if l.first().is_some_and(|p| is(p, "not")) {
        return if l.len() == 2 { Some(Cond::Not(Box::new(inside(&l[1])?))) } else { None };
    }
    let mut all = alloc::vec![inside(l.first()?)?];
    let Some(join) = l.get(1) else { return all.pop() };
    let word = if is(join, "and") { "and" } else if or && is(join, "or") { "or" } else { return None };
    for two in l[1..].chunks(2) {
        match two {
            [j, p] if is(j, word) => all.push(inside(p)?),
            _ => return None,
        }
    }
    Some(if word == "and" { Cond::And(all) } else { Cond::Or(all) })
}
fn inside(p: &Part) -> Option<Cond> {
    let t = match p {
        Part::Word(_) => return None,
        Part::Call(t) => return Some(Cond::Unknown(t.to_string())),
        Part::Group(t) => t.trim(),
    };
    if t.is_empty() {
        return None;
    }
    let deep = parts(t);
    if let Some(l) = deep.as_ref().filter(|l| !(l.len() == 1 && matches!(l[0], Part::Word(_)))) {
        if let Some(c) = condition(l, true) {
            return Some(match c {
                Cond::Feature(_) | Cond::Unknown(_) => Cond::And(alloc::vec![c]),
                c => c,
            });
        }
    }
    Some(feature(t).map_or_else(|| Cond::Unknown(format!("({})", spaced(t))), Cond::Feature))
}

/// One kind of spaces, `name: value`.
fn spaced(t: &str) -> String {
    let mut out = String::new();
    for w in t.split_ascii_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    let n = if starts_name(&out) { name_end(&out) } else { 0 };
    if n > 0 && out[n..].trim_start().starts_with(':') {
        let (name, value) = (&out[..n], out[n..].trim_start()[1..].trim());
        let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
        return format!("{name}: {value}");
    }
    out
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Length,
    Ratio,
    Density,
    Number,
    Integer,
}
fn range(name: &str) -> Option<Kind> {
    Some(match name {
        "width" | "height" | "device-width" | "device-height" => Kind::Length,
        "aspect-ratio" | "device-aspect-ratio" => Kind::Ratio,
        "resolution" => Kind::Density,
        "-webkit-device-pixel-ratio" => Kind::Number,
        "color" | "color-index" | "monochrome" => Kind::Integer,
        _ => return None,
    })
}
/// The words that a feature may have; the first one is the usual answer.
fn words(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "orientation" => &["landscape", "portrait"],
        "scan" => &["none", "progressive", "interlace"],
        "update" => &["fast", "slow", "none"],
        "overflow-block" => &["scroll", "none", "paged"],
        "overflow-inline" => &["scroll", "none"],
        "color-gamut" => &["srgb", "p3", "rec2020"],
        "dynamic-range" | "video-dynamic-range" => &["standard", "high"],
        "pointer" | "any-pointer" => &["fine", "none", "coarse"],
        "hover" | "any-hover" => &["hover", "none"],
        "display-mode" => &["browser", "fullscreen", "standalone", "minimal-ui", "window-controls-overlay", "tabbed", "picture-in-picture", "unframed"],
        "display-state" => &["normal", "minimized", "maximized", "fullscreen"],
        "resizable" => &["true", "false"],
        "inverted-colors" => &["none", "inverted"],
        "forced-colors" => &["none", "active"],
        "prefers-color-scheme" => &["light", "dark"],
        "prefers-reduced-motion" | "prefers-reduced-transparency" | "prefers-reduced-data" => &["no-preference", "reduce"],
        "prefers-contrast" => &["no-preference", "more", "less", "custom"],
        "scripting" => &["enabled", "none", "initial-only"],
        "environment-blending" => &["opaque", "additive", "subtractive"],
        "nav-controls" => &["none", "back"],
        "navigation-controls" => &["none", "back-button"],
        "prefers-bold-text" => &["no-preference", "bold"],
        _ => return None,
    })
}

fn feature(t: &str) -> Option<Feature> {
    let lower = |n: &str| n.to_ascii_lowercase();
    // `name` or `name: value`
    if starts_name(t) {
        let n = name_end(t);
        let (whole, rest) = (lower(&t[..n]), t[n..].trim_start());
        let (side, name) = side_of(&whole);
        if rest.is_empty() {
            let grid = name == "grid";
            return (side.is_empty() && (grid || range(&name).is_some() || words(&name).is_some())).then(|| Feature { text: whole.clone(), name, side, left: None, right: None });
        }
        if let Some(v) = rest.strip_prefix(':') {
            let (value, said) = value_of(&name, v.trim(), side.is_empty())?;
            return Some(Feature { text: format!("{whole}: {said}"), name, side, left: None, right: Some((":", value)) });
        }
    }
    // `name < value`, `value < name`, `value < name < value`
    let (mut cuts, mut depth) = (Vec::new(), 0u32);
    each(t, |i, c| match c {
        '(' => depth += 1,
        ')' => depth = depth.saturating_sub(1),
        '<' | '>' | '=' if depth == 0 => cuts.push(i),
        _ => {}
    });
    let mut l: Vec<&str> = Vec::new();
    let mut ops: Vec<&'static str> = Vec::new();
    let (mut from, mut i) = (0, 0);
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
    let known = |n: &str| starts_name(n) && name_end(n) == n.len() && range(&lower(n)).is_some();
    let turned = |op: &'static str| match op {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        op => op,
    };
    match (&l[..], &ops[..]) {
        ([n, v], [op]) if known(n) => {
            let name = lower(n);
            let (value, said) = value_of(&name, v, true)?;
            Some(Feature { text: format!("{name} {op} {said}"), name, side: "", left: None, right: Some((op, value)) })
        }
        ([v, n], [op]) if known(n) => {
            let name = lower(n);
            let (value, said) = value_of(&name, v, true)?;
            Some(Feature { text: format!("{said} {op} {name}"), name, side: "", left: None, right: Some((turned(op), value)) })
        }
        ([a, n, b], [x, y]) if known(n) && x.as_bytes()[0] == y.as_bytes()[0] && *x != "=" => {
            let name = lower(n);
            let (one, first) = value_of(&name, a, true)?;
            let (two, second) = value_of(&name, b, true)?;
            Some(Feature { text: format!("{first} {x} {name} {y} {second}"), name, side: "", left: Some((turned(x), one)), right: Some((y, two)) })
        }
        _ => None,
    }
}
/// `min-width` → ("min-", "width"); only features with sizes have sides.
fn side_of(whole: &str) -> (&'static str, String) {
    for (p, side, web) in [("min-", "min-", ""), ("max-", "max-", ""), ("-webkit-min-", "min-", "-webkit-"), ("-webkit-max-", "max-", "-webkit-")] {
        if let Some(n) = whole.strip_prefix(p) {
            let n = format!("{web}{n}");
            if range(&n).is_some() {
                return (side, n);
            }
        }
    }
    ("", whole.to_string())
}

/// Reads a value for a feature, with its text; `None` = it is not one for it.
fn value_of(name: &str, t: &str, alone: bool) -> Option<(Value, String)> {
    let w = t.to_ascii_lowercase();
    if name == "grid" {
        return (alone && (w == "0" || w == "1")).then(|| (Value::Word(w.clone()), w));
    }
    let Some(kind) = range(name) else {
        let l = words(name)?;
        // (`none` is only what `scan` says here, not a word of it.)
        return (alone && l.contains(&w.as_str()) && !(name == "scan" && w == "none")).then(|| (Value::Word(w.clone()), w));
    };
    if kind == Kind::Ratio {
        let mut cut = None;
        let mut depth = 0u32;
        each(&w, |i, c| match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '/' if depth == 0 => cut = Some(i),
            _ => {}
        });
        let one = |t: &str| match number(t.trim())? {
            (Value::Number(n), said, math) if n >= 0.0 || math => Some((if n < 0.0 { 0.0 } else { n }, said)),
            _ => None,
        };
        let (a, b) = match cut {
            Some(i) => (one(&w[..i])?, one(&w[i + 1..])?),
            None => (one(&w)?, (1.0, String::new())),
        };
        let said = if cut.is_some() { format!("{} / {}", a.1, b.1) } else { a.1 };
        return Some((Value::Number(if b.0 == 0.0 { if a.0 == 0.0 { f64::NAN } else { f64::INFINITY } } else { a.0 / b.0 }), said));
    }
    let (v, said, math) = number(&w)?;
    let fits = match (&v, kind) {
        (Value::Px(_), Kind::Length) => true,
        (Value::Number(n), Kind::Length) => *n == 0.0 && !math,
        (Value::Dppx(n), Kind::Density) => *n >= 0.0 || math,
        (Value::Number(_), Kind::Number) => true,
        (Value::Number(_), Kind::Integer) => math || !w.contains(['.', 'e']),
        _ => false,
    };
    fits.then_some((v, said))
}

/// A number with its unit, or a calculation: its value in the first unit, its text, and whether it was a calculation.
fn number(t: &str) -> Option<(Value, String, bool)> {
    let math = t.ends_with(')');
    // (Letters are those of the first style of the page: 16px.)
    let unit = |u: &str| {
        let px = |n: f64| Some(Val { n, k: Measure::Length });
        match u {
            "px" => px(1.0),
            "em" | "rem" | "ic" | "ric" | "pc" => px(16.0),
            "ex" | "ch" | "rex" | "rch" => px(8.0),
            "cap" | "rcap" => px(11.0),
            "lh" | "rlh" => px(18.0),
            "in" => px(96.0),
            "cm" => px(96.0 / 2.54),
            "mm" => px(9.6 / 2.54),
            "q" => px(2.4 / 2.54),
            "pt" => px(4.0 / 3.0),
            "dppx" | "x" => Some(Val { n: 1.0, k: Measure::Density }),
            "dpi" => Some(Val { n: 1.0 / 96.0, k: Measure::Density }),
            "dpcm" => Some(Val { n: 2.54 / 96.0, k: Measure::Density }),
            _ => None,
        }
    };
    let mut p = Sums { t, i: 0, unit: &unit, word: &|_| None, deep: 0 };
    let v = if math { p.one()? } else { p.plain()? };
    p.space();
    if p.i < t.len() {
        return None;
    }
    let (value, of) = match v.k {
        Measure::Length => (Value::Px(v.n), "px"),
        Measure::Density => (Value::Dppx(v.n), "dppx"),
        Measure::Number => (Value::Number(v.n), ""),
        _ => return None,
    };
    let said = if math { format!("calc({}{of})", short(v.n)) } else { t.to_string() };
    Some((value, said, math))
}
fn short(n: f64) -> String {
    let r = (n.abs() * 1e6 + 0.5) as u64 as f64 / 1e6;
    if n.abs() > 1e12 { format!("{n}") } else { format!("{}", if n < 0.0 { -r } else { r }) }
}
fn raw(v: &Value) -> Option<f64> {
    match v {
        Value::Px(n) | Value::Number(n) | Value::Dppx(n) => Some(*n),
        Value::Word(_) => None,
    }
}

impl Query {
    fn holds(&self, view: &View) -> bool {
        let kind = self.kind.as_deref().is_none_or(|k| k == "all" || k == if view.paper { "print" } else { "screen" });
        let cond = self.cond.as_ref().map_or(Some(true), |c| c.holds(view));
        match self.modifier {
            "not" => if kind { cond == Some(false) } else { true },
            _ => kind && cond == Some(true),
        }
    }
    fn text(&self) -> String {
        let cond = self.cond.as_ref().map(|c| c.text(true));
        let mut out = String::from(self.modifier);
        if !out.is_empty() {
            out.push(' ');
        }
        match (&self.kind, cond) {
            (None, c) => c.unwrap_or_default(),
            (Some(k), Some(c)) if k == "all" && self.modifier.is_empty() => c,
            (Some(k), Some(c)) => format!("{out}{k} and {c}"),
            (Some(k), None) => format!("{out}{k}"),
        }
    }
}

impl Cond {
    fn text(&self, top: bool) -> String {
        let list = |l: &[Cond], by: &str| l.iter().map(|c| c.text(false)).collect::<Vec<_>>().join(by);
        let t = match self {
            Cond::Feature(f) => return format!("({})", f.text),
            Cond::Unknown(t) => return t.clone(),
            Cond::Not(c) => format!("not {}", c.text(false)),
            Cond::And(l) => list(l, " and "),
            Cond::Or(l) => list(l, " or "),
        };
        if top { t } else { format!("({t})") }
    }
    fn holds(&self, view: &View) -> Option<bool> {
        match self {
            Cond::Unknown(_) => None,
            Cond::Not(c) => c.holds(view).map(|v| !v),
            Cond::And(l) => {
                let v: Vec<_> = l.iter().map(|c| c.holds(view)).collect();
                if v.contains(&Some(false)) { Some(false) } else if v.contains(&None) { None } else { Some(true) }
            }
            Cond::Or(l) => {
                let v: Vec<_> = l.iter().map(|c| c.holds(view)).collect();
                if v.contains(&Some(true)) { Some(true) } else if v.contains(&None) { None } else { Some(false) }
            }
            Cond::Feature(f) => Some(f.holds(view)),
        }
    }
}

impl Feature {
    fn holds(&self, view: &View) -> bool {
        let ratio = |w: f64, h: f64| if h == 0.0 { if w == 0.0 { f64::NAN } else { f64::INFINITY } } else { w / h };
        let own = match self.name.as_str() {
            "width" => view.width,
            "height" => view.height,
            "device-width" => view.device.0,
            "device-height" => view.device.1,
            "aspect-ratio" => ratio(view.width, view.height),
            "device-aspect-ratio" => ratio(view.device.0, view.device.1),
            "resolution" | "-webkit-device-pixel-ratio" => view.density,
            "color" => 8.0,
            "color-index" | "monochrome" => 0.0,
            "grid" => return matches!(&self.right, Some((_, Value::Word(w))) if w == "0"),
            name => return self.says(name, view),
        };
        if self.right.is_none() {
            return own != 0.0 && !own.is_nan();
        }
        let near = |a: f64, b: f64| a == b || (a - b).abs() < 1e-9 * (1.0 + a.abs());
        let holds = |op: &str, v: f64| match op {
            "<" => own < v && !near(own, v),
            "<=" => own <= v || near(own, v),
            ">" => own > v && !near(own, v),
            ">=" => own >= v || near(own, v),
            _ => near(own, v),
        };
        let one = |(op, v): &(&'static str, Value)| {
            let Some(n) = raw(v) else { return false };
            holds(match (*op, self.side) { (":", "min-") => ">=", (":", "max-") => "<=", (op, _) => op }, n)
        };
        self.left.as_ref().is_none_or(one) && self.right.as_ref().is_none_or(one)
    }
    fn says(&self, name: &str, view: &View) -> bool {
        let Some(l) = words(name) else { return false };
        let usual = || if name == "orientation" && view.height >= view.width { "portrait".to_string() } else { l[0].to_string() };
        let now = (view.word)(name).unwrap_or_else(usual);
        match &self.right {
            Some((_, Value::Word(w))) => match name {
                // A better screen shows what a lesser one does.
                "color-gamut" => l.iter().position(|x| x == w) <= l.iter().position(|x| *x == now),
                "dynamic-range" | "video-dynamic-range" => *w == "standard" || *w == now,
                _ => *w == now,
            },
            _ => now != "none" && now != "no-preference" && now != "false",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        let v = View::plain(800.0, 600.0);
        for (q, yes) in [
            ("", true), ("screen and (min-width: 600px)", true), ("(width >= 600px) and (width < 700px)", false), ("(400px <= width <= 50em)", true), ("print, (orientation: landscape)", true), ("not print", true),
            ("not all and (nu-exista)", false), ("(nu-exista)", false), ("(nu-exista) or (color)", true), ("not (width: 1deg)", false), ("(aspect-ratio: 4/3)", true), ("(min-aspect-ratio: calc(1)/2)", true),
            ("(width: calc(100px * 8))", true), ("(orientation", true), ("all and (color) or (hover)", false), ("(prefers-color-scheme: dark)", false), ("(prefers-reduced-motion)", false), ("((hover) and (not (grid)))", true),
        ] {
            assert_eq!(matches(q, &v), yes, "{q}");
        }
        let dark = View { word: &|n| (n == "prefers-color-scheme").then(|| "dark".into()), ..View::plain(1.0, 1.0) };
        assert!(matches("(prefers-color-scheme: dark)", &dark));
    }

    #[test]
    fn deep_brackets_do_no_harm() {
        let deep = "(".repeat(200_000);
        assert_eq!(texts(&deep), ["not all"]);
        assert!(!matches(&format!("(width: {}1px{})", "calc(".repeat(50_000), ")".repeat(50_000)), &View::plain(1.0, 1.0)));
    }

    #[test]
    fn written_back() {
        for (q, t) in [
            ("ALL,  Screen AND ( Color )", "all, screen and (color)"), ("( color", "(color)"), ("color)", "not all"), (",", "not all, not all"), ("all and (width:1PX)", "(width: 1px)"), ("(aspect-ratio: 1/3)", "(aspect-ratio: 1 / 3)"),
            ("(resolution: calc(1x + 2x))", "(resolution: calc(3dppx))"), ("(--FOO:bar)", "(--FOO: bar)"), ("only (color)", "not all"), ("(width>=1px)", "(width >= 1px)"), ("not all and (color)", "not all and (color)"), ("(\u{1F600}", "(\u{1F600})"),
        ] {
            assert_eq!(texts(q).join(", "), t, "{q}");
        }
    }
}
