//! The pieces of the arbitrary substitution functions of CSS Values 5 that need no cascade: finding `var()`, `attr()`,
//! `if()` and `inherit()` in a value, reading the head of an `attr()`, the branches and conditions of an `if()`, the CSS
//! string an attribute becomes. The cascade (`stil.rs`) puts them together.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Fun {
    Var,
    Attr,
    If,
    Inherit,
    Env,
}

/// The next substitution function in `t`, outside strings: where its name starts, which one, and where its arguments
/// start (after the bracket).
pub(crate) fn next_function(t: &str) -> Option<(usize, Fun, usize)> {
    let b = t.as_bytes();
    let mut i = 0;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80;
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                continue;
            }
            b'\\' => {
                i += 2;
                continue;
            }
            c if c.is_ascii_alphabetic() && (i == 0 || !ident(b[i - 1])) => {
                let n = b[i..].iter().take_while(|c| ident(**c)).count();
                if b.get(i + n) == Some(&b'(') {
                    let name = &t[i..i + n];
                    let f = if name.eq_ignore_ascii_case("var") {
                        Some(Fun::Var)
                    } else if name.eq_ignore_ascii_case("attr") {
                        Some(Fun::Attr)
                    } else if name.eq_ignore_ascii_case("if") {
                        Some(Fun::If)
                    } else if name.eq_ignore_ascii_case("inherit") {
                        Some(Fun::Inherit)
                    } else if name.eq_ignore_ascii_case("env") {
                        Some(Fun::Env)
                    } else {
                        None
                    };
                    if let Some(f) = f {
                        return Some((i, f, i + n + 1));
                    }
                }
                i += n.max(1);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The environment variables of a window with no notch, keyboard or title bar (CSS Environment Variables 1): their value,
/// `None` = not known.
pub(crate) fn env_value(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let sides = ["top", "right", "bottom", "left"];
    let side = |p: &str| n.strip_prefix(p).is_some_and(|s| sides.contains(&s));
    if side("safe-area-inset-") || side("safe-area-max-inset-") || side("keyboard-inset-") || n == "keyboard-inset-width" || n == "keyboard-inset-height" {
        return Some("0px");
    }
    None
}

/// Does the value hold an arbitrary substitution function?
pub(crate) fn substitutes(t: &str) -> bool {
    t.contains('(') && next_function(t).is_some()
}

/// The value as a CSS string, written the way CSSOM serializes one.
pub(crate) fn css_string(v: &str) -> String {
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\0' => out.push('\u{fffd}'),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\{:x} ", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// How an attribute is read.
#[derive(Debug, PartialEq)]
pub(crate) enum Kind {
    /// No type, or `raw-string`: the text as a string.
    Raw(bool),
    Number,
    Unit(String),
    /// `type(<syntax>)`, the syntax without quotes.
    Syntax(String),
}

/// The head of an `attr()` (what comes before the comma, with its own substitutions done): (namespace prefix, local
/// name, kind). The prefix is `Some("")` for `|name`. `None` = not an `<attr-name> <attr-type>?`.
pub(crate) fn attr_head(t: &str) -> Option<(Option<String>, String, Kind)> {
    let t = t.trim_matches(|c: char| c.is_ascii_whitespace());
    let bare = t.strip_prefix('|');
    let n = name_len(bare.unwrap_or(t));
    if n == 0 {
        return None;
    }
    if let Some(r) = bare {
        let rest = &r[n..];
        return kind_of(rest).map(|k| (Some(String::new()), r[..n].to_string(), k));
    }
    let (mut prefix, mut local, mut rest) = (None, t[..n].to_string(), &t[n..]);
    if let Some(r) = rest.strip_prefix('|') {
        let m = name_len(r);
        if m == 0 {
            return None;
        }
        prefix = Some(local);
        local = r[..m].to_string();
        rest = &r[m..];
    }
    kind_of(rest).map(|k| (prefix, local, k))
}
/// The `<attr-type>?` after the name.
fn kind_of(rest: &str) -> Option<Kind> {
    if !rest.is_empty() && !rest.starts_with(|c: char| c.is_ascii_whitespace()) {
        return None;
    }
    let rest = rest.trim_matches(|c: char| c.is_ascii_whitespace());
    let low = rest.to_ascii_lowercase();
    let kind = if rest.is_empty() {
        Kind::Raw(false)
    } else if low == "raw-string" {
        Kind::Raw(true)
    } else if low == "number" {
        Kind::Number
    } else if rest == "%" {
        Kind::Unit("%".into())
    } else if let Some(inside) = low.strip_prefix("type(").and_then(|x| x.strip_suffix(')')) {
        let inside = rest[5..5 + inside.len()].trim_matches(|c: char| c.is_ascii_whitespace());
        let inside = match inside.as_bytes().first() {
            Some(q @ (b'"' | b'\'')) if inside.len() >= 2 && inside.as_bytes()[inside.len() - 1] == *q => &inside[1..inside.len() - 1],
            _ => inside,
        };
        Kind::Syntax(inside.to_string())
    } else if name_len(rest) == rest.len() && !rest.starts_with("--") {
        Kind::Unit(low)
    } else {
        return None;
    };
    Some(kind)
}

/// How long the identifier at the start of `t` is (0 = none).
fn name_len(t: &str) -> usize {
    let b = t.as_bytes();
    let ok = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80;
    let n = b.iter().take_while(|c| ok(**c)).count();
    let first = b.first().copied().unwrap_or(0);
    if n == 0 || first.is_ascii_digit() || (first == b'-' && b.get(1).is_some_and(u8::is_ascii_digit)) {
        return 0;
    }
    // (A name ends on a whole character.)
    let mut n = n;
    while n > 0 && !t.is_char_boundary(n) {
        n -= 1;
    }
    n
}

/// The units a number may take in `attr(x unit)` (CSS Values 4 and 5).
pub(crate) fn known_unit(u: &str) -> bool {
    const UNITS: &[&str] = &[
        "px", "cm", "mm", "q", "in", "pt", "pc", "em", "rem", "ex", "rex", "ch", "rch", "cap", "rcap", "ic", "ric", "lh", "rlh", "vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb",
        "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "deg", "grad", "rad", "turn", "s", "ms", "hz", "khz", "dpi", "dpcm", "dppx", "x", "fr", "%",
    ];
    UNITS.contains(&u)
}

/// The text is one `<number-token>` (after the spaces around it are taken away).
pub(crate) fn number_token(v: &str) -> Option<&str> {
    let t = v.trim_matches(|c: char| c.is_ascii_whitespace());
    let b = t.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > s
    };
    let whole = digits(&mut i);
    let part = if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits(&mut i)
    } else {
        false
    };
    if !whole && !part {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let j = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            i = j;
            digits(&mut i);
        }
    }
    (i == b.len()).then_some(t)
}

/// Is the text a `<declaration-value>` (or nothing): brackets that close, strings that end, no `;` or `!` at the top?
pub(crate) fn well_formed(v: &str) -> bool {
    let b = v.as_bytes();
    let (mut i, mut stack) = (0, Vec::new());
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    if b[i] == b'\n' {
                        return false;
                    }
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                if i >= b.len() {
                    return false;
                }
            }
            b'\\' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let Some(e) = v[i + 2..].find("*/") else { return false };
                i += e + 3;
            }
            c @ (b'(' | b'[' | b'{') => stack.push(match c { b'(' => b')', b'[' => b']', _ => b'}' }),
            c @ (b')' | b']' | b'}') => {
                if stack.pop() != Some(c) {
                    return false;
                }
            }
            b';' | b'!' if stack.is_empty() => return false,
            _ => {}
        }
        i += 1;
    }
    stack.is_empty()
}

/// The branches of an `if()`: (condition, value). `None` = not well formed (no colon in some branch).
pub(crate) fn branches(inside: &str) -> Option<Vec<(&str, &str)>> {
    let mut l = cut_top(inside, b';');
    if l.last().is_some_and(|x| x.trim().is_empty()) && l.len() > 1 {
        l.pop();
    }
    l.into_iter().map(|b| cut_top(b, b':').first().map(|c| c.len()).filter(|n| *n < b.len()).map(|n| (&b[..n], &b[n + 1..]))).collect()
}

/// Cut at `at` outside brackets and strings.
fn cut_top(t: &str, at: u8) -> Vec<&str> {
    let b = t.as_bytes();
    let (mut out, mut start, mut depth, mut i) = (Vec::new(), 0, 0i32, 0);
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'\\' => i += 1,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            c if c == at && depth <= 0 => {
                out.push(&t[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&t[start.min(t.len())..]);
    out
}

/// A condition of `if()`.
#[derive(Debug)]
pub(crate) enum Cond {
    Else,
    Not(Box<Cond>),
    And(Vec<Cond>),
    Or(Vec<Cond>),
    /// `style(…)`, `media(…)`, `supports(…)`: the name and what is inside.
    Test(&'static str, String),
    /// Well formed brackets that mean nothing known: false.
    Unknown,
}

/// Reads a condition of `if()`; `None` = not one.
pub(crate) fn condition(t: &str) -> Option<Cond> {
    let t = t.trim_matches(|c: char| c.is_ascii_whitespace());
    if t.eq_ignore_ascii_case("else") {
        return Some(Cond::Else);
    }
    expr(t, 0)
}
fn expr(t: &str, depth: u32) -> Option<Cond> {
    if depth > 32 {
        return None;
    }
    let t = t.trim_matches(|c: char| c.is_ascii_whitespace());
    let words = in_words(t)?;
    if words.is_empty() {
        return None;
    }
    if words[0].eq_ignore_ascii_case("not") {
        if words.len() != 2 {
            return None;
        }
        return Some(Cond::Not(Box::new(one(words[1], depth)?)));
    }
    if words.len() == 1 {
        return one(words[0], depth);
    }
    // `a and b and c` or `a or b or c`, never mixed.
    if words.len() % 2 == 0 {
        return None;
    }
    let op = words[1].to_ascii_lowercase();
    if op != "and" && op != "or" {
        return None;
    }
    let mut l = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if i % 2 == 1 {
            if !w.eq_ignore_ascii_case(&op) {
                return None;
            }
        } else {
            l.push(one(w, depth)?);
        }
    }
    Some(if op == "and" { Cond::And(l) } else { Cond::Or(l) })
}
/// One `<if-test>` or `( <boolean-expr> )`.
fn one(w: &str, depth: u32) -> Option<Cond> {
    if let Some(inside) = w.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        return Some(expr(inside, depth + 1).unwrap_or(Cond::Unknown));
    }
    let i = w.find('(')?;
    let name = w[..i].to_ascii_lowercase();
    let inside = w[i + 1..].strip_suffix(')')?;
    match name.as_str() {
        "style" => Some(Cond::Test("style", inside.to_string())),
        "media" => Some(Cond::Test("media", inside.to_string())),
        "supports" => Some(Cond::Test("supports", inside.to_string())),
        _ if name_len(&name) == name.len() && !name.is_empty() => Some(Cond::Unknown),
        _ => None,
    }
}
/// The text cut into words and bracketed groups (`style(x)`, `(…)`) at the top level; `None` = brackets that do not close.
fn in_words(t: &str) -> Option<Vec<&str>> {
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0i32;
        while i < b.len() {
            match b[i] {
                q @ (b'"' | b'\'') => {
                    i += 1;
                    while i < b.len() && b[i] != q {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth < 0 {
                        return None;
                    }
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                c if c.is_ascii_whitespace() && depth == 0 => break,
                _ => {}
            }
            i += 1;
        }
        if depth != 0 {
            return None;
        }
        out.push(&t[start..i.min(b.len())]);
    }
    Some(out)
}

/// The keywords of `display` (CSS Display 3 and 4).
const DISPLAY: &[&str] = &[
    "block", "inline", "run-in", "flow", "flow-root", "table", "flex", "grid", "ruby", "list-item", "table-row-group", "table-header-group", "table-footer-group", "table-row", "table-cell", "table-column-group", "table-column", "table-caption",
    "ruby-base", "ruby-text", "ruby-base-container", "ruby-text-container", "contents", "none", "inline-block", "inline-table", "inline-flex", "inline-grid", "math", "inline-list-item", "grid-lanes", "inline-grid-lanes",
];

/// `supports(…)` in `if()`, as far as the cascade here can tell: selectors are read, a declaration needs a property that
/// is known and, for `display`, one of its keywords. `known` says whether a property exists.
pub(crate) fn supports(inside: &str, known: &dyn Fn(&str) -> bool) -> bool {
    let t = inside.trim_matches(|c: char| c.is_ascii_whitespace());
    // `supports(name: value)` without brackets of its own.
    if let Some((k, v)) = declaration(t) {
        return declared(k, v, known);
    }
    supports_expr(t, known, 0).unwrap_or(false)
}
fn declaration(t: &str) -> Option<(&str, &str)> {
    let n = name_len(t);
    let rest = t[n..].trim_start_matches(|c: char| c.is_ascii_whitespace());
    (n > 0 && rest.starts_with(':')).then(|| (&t[..n], rest[1..].trim_matches(|c: char| c.is_ascii_whitespace())))
}
const FONT_KINDS: [&str; 7] = ["woff", "woff2", "truetype", "opentype", "features-opentype", "variations", "color-colrv0"];
const AT_RULES: [&str; 17] = ["import", "namespace", "media", "supports", "font-face", "keyframes", "page", "counter-style", "font-feature-values", "font-palette-values", "property", "layer", "container", "scope", "starting-style", "view-transition", "position-try"];
fn declared(k: &str, v: &str, known: &dyn Fn(&str) -> bool) -> bool {
    let k = k.to_ascii_lowercase();
    // `!important` may end the value (CSS Conditional 3, 6.1).
    let v = match v.rsplit_once('!') {
        Some((x, w)) if w.trim_matches(|c: char| c.is_ascii_whitespace()).eq_ignore_ascii_case("important") => x.trim_end_matches(|c: char| c.is_ascii_whitespace()),
        _ => v,
    };
    if v.is_empty() || !well_formed(v) {
        return false;
    }
    if k.starts_with("--") {
        return true;
    }
    if !known(&k) {
        return false;
    }
    let lv = v.to_ascii_lowercase();
    if crate::stil::is_wide_keyword(&lv) || substitutes(&lv) {
        return true;
    }
    if k == "display" {
        let w: Vec<&str> = lv.split_ascii_whitespace().collect();
        return !w.is_empty() && w.len() <= 3 && w.iter().all(|x| DISPLAY.contains(x));
    }
    true
}
fn supports_expr(t: &str, known: &dyn Fn(&str) -> bool, depth: u32) -> Option<bool> {
    if depth > 32 {
        return None;
    }
    let words = in_words(t)?;
    if words.is_empty() {
        return None;
    }
    let one = |w: &str| -> Option<bool> {
        if let Some(inside) = w.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            let inside = inside.trim_matches(|c: char| c.is_ascii_whitespace());
            if let Some((k, v)) = declaration(inside) {
                return Some(declared(k, v, known));
            }
            return Some(supports_expr(inside, known, depth + 1).unwrap_or(false));
        }
        let i = w.find('(')?;
        let name = w[..i].to_ascii_lowercase();
        let inside = w[i + 1..].strip_suffix(')')?;
        Some(match name.as_str() {
            "selector" => crate::selectors::read(inside, &crate::selectors::Namespaces::default(), false, false).is_ok(),
            // (The same ones that `CSS.supports` says yes to.)
            "font-tech" | "font-format" => FONT_KINDS.iter().any(|k| inside.trim_matches(|c: char| c.is_ascii_whitespace()).eq_ignore_ascii_case(k)),
            "at-rule" => inside.trim_matches(|c: char| c.is_ascii_whitespace()).strip_prefix('@').is_some_and(|n| AT_RULES.iter().any(|k| n.eq_ignore_ascii_case(k))),
            _ => false,
        })
    };
    if words[0].eq_ignore_ascii_case("not") {
        return (words.len() == 2).then(|| one(words[1]).map(|x| !x)).flatten();
    }
    if words.len() == 1 {
        return one(words[0]);
    }
    if words.len() % 2 == 0 {
        return None;
    }
    let op = words[1].to_ascii_lowercase();
    if op != "and" && op != "or" {
        return None;
    }
    let mut all = op == "and";
    for (i, w) in words.iter().enumerate() {
        if i % 2 == 1 {
            if !w.eq_ignore_ascii_case(&op) {
                return None;
            }
            continue;
        }
        let x = one(w)?;
        all = if op == "and" { all && x } else { all || x };
    }
    Some(all)
}

/// Around what an `attr()` gave, while the value is put together: it is "attr()-tainted" (CSS Values 5, 7.7.2).
pub(crate) const TAINT_IN: char = '\u{3}';
pub(crate) const TAINT_OUT: char = '\u{4}';

pub(crate) fn tainted(v: &str) -> bool {
    v.contains(TAINT_IN)
}
/// The value without the marks of the taint.
pub(crate) fn clean(v: &str) -> String {
    v.replace([TAINT_IN, TAINT_OUT], "")
}
/// The whole value tainted, if any of it is.
pub(crate) fn taint_whole(v: String) -> String {
    if !tainted(&v) {
        return v;
    }
    let mut out = String::new();
    out.push(TAINT_IN);
    out.push_str(&clean(&v));
    out.push(TAINT_OUT);
    out
}
/// Is something that came from an attribute used as an address, or to choose an image (CSS Values 5, 7.7.2)? Then the
/// declaration is invalid at computed-value time.
pub(crate) fn taint_in_url(property: &str, v: &str) -> bool {
    const IMAGES: &[&str] = &["background-image", "background", "list-style-image", "list-style", "border-image-source", "border-image", "mask-image", "mask", "-webkit-mask-image", "-webkit-mask", "cursor", "shape-outside", "content"];
    let b = v.as_bytes();
    // (Each open function: its name and how many commas came in it.)
    let mut stack: Vec<(String, u32)> = Vec::new();
    let (mut i, mut name_start) = (0, None::<usize>);
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() && b[i] != c {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                name_start = None;
            }
            b'\\' => i += 1,
            b'(' => {
                let name = name_start.map(|s| v[s..i].to_ascii_lowercase()).unwrap_or_default();
                stack.push((name, 0));
                name_start = None;
            }
            b')' => {
                stack.pop();
                name_start = None;
            }
            b',' => {
                if let Some(t) = stack.last_mut() {
                    t.1 += 1;
                }
                name_start = None;
            }
            0x03 => {
                let string = b.get(i + 1).is_some_and(|c| matches!(c, b'"' | b'\''));
                let mut verdict = None;
                for (name, commas) in stack.iter().rev() {
                    if name.ends_with("gradient") {
                        verdict = Some(false);
                        break;
                    }
                    if matches!(name.as_str(), "url" | "src" | "image-set" | "-webkit-image-set" | "cross-fade" | "-webkit-cross-fade") || (name == "image" && *commas == 0) {
                        verdict = Some(true);
                        break;
                    }
                }
                let top = stack.is_empty() && string && IMAGES.contains(&property) && property != "content";
                if verdict.unwrap_or(top) {
                    return true;
                }
            }
            c if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80 => {
                name_start.get_or_insert(i);
            }
            _ => name_start = None,
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found() {
        assert_eq!(next_function("1px VAR(--x)").map(|x| x.1), Some(Fun::Var));
        assert_eq!(next_function("\"attr(x)\" if(else: 1)").map(|x| x.0), Some(10));
        assert!(next_function("gif(1) my-attr(x)").is_none());
        assert_eq!(attr_head(" data-x  px "), Some((None, "data-x".into(), Kind::Unit("px".into()))));
        assert_eq!(attr_head("|x type(<length> | auto)"), Some((Some(String::new()), "x".into(), Kind::Syntax("<length> | auto".into()))));
        assert_eq!(attr_head("x y z"), None);
        assert_eq!(number_token(" -1.5e3 "), Some("-1.5e3"));
        assert_eq!(number_token("3px"), None);
        assert_eq!(css_string("a\"b\n"), "\"a\\\"b\\a \"");
        assert_eq!(branches("style(--x: 1): a; else: b;").map(|l| l.len()), Some(2));
        assert!(matches!(condition("style(--x) and media(width > 1px)"), Some(Cond::And(_))));
        assert!(condition("style(--x) and media(x) or style(y)").is_none());
        assert!(supports("(display: table-cell) and (not (display: invalid))", &|k| k == "display"));
        assert!(!supports("display", &|_| true));
    }
}
