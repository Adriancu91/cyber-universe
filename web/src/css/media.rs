//! Media queries (Media Queries Level 4, the parts static pages use): media types, `not` / `only`, `and`,
//! the features width / height (min-, max- and the range syntax), orientation, aspect-ratio, resolution,
//! prefers-color-scheme / prefers-reduced-motion, hover / pointer. An unknown feature is false.

use super::parser::{Cv, parse_component_values};
use super::tokenizer::Token;
use super::values::{LenCx, length};
use alloc::vec::Vec;

/// The device the page is shown on.
#[derive(Clone, Copy, Debug)]
pub struct Device {
    pub width: f32,
    pub height: f32,
    pub print: bool,
}

pub fn eval_str(s: &str, d: &Device) -> bool {
    eval(&parse_component_values(s), d)
}

/// A media query list (comma = or); an empty list is true.
pub fn eval(cvs: &[Cv], d: &Device) -> bool {
    if cvs.iter().all(Cv::is_ws) {
        return true;
    }
    cvs.split(|c| matches!(c, Cv::Token(Token::Comma))).any(|q| query(q, d).unwrap_or(false))
}

fn query(q: &[Cv], d: &Device) -> Option<bool> {
    let v: Vec<&Cv> = q.iter().filter(|c| !c.is_ws()).collect();
    let mut i = 0;
    let mut negate = false;
    let first = v.first()?.ident().map(|s| s.to_ascii_lowercase());
    match first.as_deref() {
        Some("not") => {
            negate = true;
            i = 1;
        }
        Some("only") => i = 1,
        _ => {}
    }
    let mut result = true;
    // Optional media type.
    if let Some(t) = v.get(i).and_then(|c| c.ident()) {
        let t = t.to_ascii_lowercase();
        result = match t.as_str() {
            "all" => true,
            "screen" => !d.print,
            "print" => d.print,
            "and" | "or" | "not" | "only" => return None,
            _ => false,
        };
        i += 1;
        if i < v.len() {
            if !v[i].ident().is_some_and(|s| s.eq_ignore_ascii_case("and")) {
                return None;
            }
            i += 1;
            if i == v.len() {
                return None;
            }
        }
    } else if negate {
        // `not (cond)`: Level 4 allows it without a type.
    }
    if i < v.len() {
        result = result && condition(&v[i..], d)?;
    }
    Some(result != negate)
}

/// `(a) and (b)`, `(a) or (b)`, `not (a)`.
fn condition(v: &[&Cv], d: &Device) -> Option<bool> {
    if v.first()?.ident().is_some_and(|s| s.eq_ignore_ascii_case("not")) {
        return Some(!in_parens(v.get(1)?, d)?);
    }
    let mut result = in_parens(v[0], d)?;
    let mut op: Option<bool> = None;
    let mut i = 1;
    while i < v.len() {
        let word = v[i].ident()?.to_ascii_lowercase();
        let and = match word.as_str() {
            "and" => true,
            "or" => false,
            _ => return None,
        };
        if op.is_some_and(|o| o != and) {
            return None;
        }
        op = Some(and);
        let next = in_parens(v.get(i + 1)?, d)?;
        result = if and { result && next } else { result || next };
        i += 2;
    }
    Some(result)
}

fn in_parens(c: &Cv, d: &Device) -> Option<bool> {
    let Cv::Block('(', inner) = c else { return None };
    let v: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
    if matches!(v.first(), Some(Cv::Block('(', _))) || v.first().and_then(|c| c.ident()).is_some_and(|s| s.eq_ignore_ascii_case("not")) {
        return condition(&v, d);
    }
    Some(feature(&v, d).unwrap_or(false))
}

fn value_px(c: &Cv) -> Option<f32> {
    let cx = LenCx { font_size: 16.0, root_font_size: 16.0, vw: 0.0, vh: 0.0, ex: 0.5, ch: 0.5, lh: 19.2 };
    cx.px(&length(c, false)?)
}

#[derive(Clone, Copy, PartialEq)]
enum Cmp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

fn cmp_at(v: &[&Cv], i: usize) -> Option<(Cmp, usize)> {
    let d = |k: usize| match v.get(k) {
        Some(Cv::Token(Token::Delim(c))) => Some(*c),
        _ => None,
    };
    Some(match (d(i)?, d(i + 1)) {
        ('<', Some('=')) => (Cmp::Le, 2),
        ('>', Some('=')) => (Cmp::Ge, 2),
        ('<', _) => (Cmp::Lt, 1),
        ('>', _) => (Cmp::Gt, 1),
        ('=', _) => (Cmp::Eq, 1),
        _ => return None,
    })
}

fn test(a: f32, c: Cmp, b: f32) -> bool {
    match c {
        Cmp::Lt => a < b,
        Cmp::Le => a <= b,
        Cmp::Eq => a == b,
        Cmp::Ge => a >= b,
        Cmp::Gt => a > b,
    }
}

fn flip(c: Cmp) -> Cmp {
    match c {
        Cmp::Lt => Cmp::Gt,
        Cmp::Le => Cmp::Ge,
        Cmp::Gt => Cmp::Lt,
        Cmp::Ge => Cmp::Le,
        Cmp::Eq => Cmp::Eq,
    }
}

/// A numeric feature's value for the device.
fn numeric(name: &str, d: &Device) -> Option<f32> {
    Some(match name {
        "width" | "device-width" => d.width,
        "height" | "device-height" => d.height,
        "resolution" => 1.0,
        "aspect-ratio" | "device-aspect-ratio" => d.width / d.height,
        _ => return None,
    })
}

fn feature_value(name: &str, c: &[&Cv]) -> Option<f32> {
    if name.ends_with("aspect-ratio") {
        return match c {
            [a, Cv::Token(Token::Delim('/')), b] => Some(super::values::number(a)? / super::values::number(b)?),
            [a] => super::values::number(a),
            _ => None,
        };
    }
    if name == "resolution" {
        return match c {
            [Cv::Token(Token::Dimension(n, u))] => match u.to_ascii_lowercase().as_str() {
                "dppx" | "x" => Some(n.value as f32),
                "dpi" => Some(n.value as f32 / 96.0),
                "dpcm" => Some(n.value as f32 * 2.54 / 96.0),
                _ => None,
            },
            _ => None,
        };
    }
    match c {
        [x] => value_px(x),
        _ => None,
    }
}

fn feature(v: &[&Cv], d: &Device) -> Option<bool> {
    // (name), (name: value), (min-/max-name: value), or the range forms.
    if let [n] = v {
        let n = n.ident()?.to_ascii_lowercase();
        return Some(match n.as_str() {
            "color" | "hover" | "pointer" | "any-hover" | "any-pointer" => !d.print || n == "color",
            "width" | "height" => true,
            "grid" | "monochrome" | "prefers-reduced-motion" | "prefers-contrast" | "forced-colors" | "inverted-colors" => false,
            _ => return None,
        });
    }
    if let Some(name) = v[0].ident()
        && matches!(v.get(1), Some(Cv::Token(Token::Colon)))
    {
        let name = name.to_ascii_lowercase();
        let rest = &v[2..];
        let word = rest.first().and_then(|c| c.ident()).map(|s| s.to_ascii_lowercase());
        let word = word.as_deref();
        return Some(match name.as_str() {
            "orientation" => match word? {
                "portrait" => d.height >= d.width,
                "landscape" => d.width > d.height,
                _ => return None,
            },
            "prefers-color-scheme" => word? == "light",
            "prefers-reduced-motion" => word? == "no-preference",
            "prefers-contrast" | "forced-colors" | "inverted-colors" => word? == "no-preference" || word? == "none",
            "hover" | "any-hover" => (word? == "hover") != d.print,
            "pointer" | "any-pointer" => match word? {
                "fine" => !d.print,
                "none" => d.print,
                _ => false,
            },
            "display-mode" => word? == "browser",
            "scripting" => word? == "none",
            "update" => (word? == "fast") != d.print,
            _ => {
                let (base, c) = if let Some(b) = name.strip_prefix("min-") {
                    (b, Cmp::Ge)
                } else if let Some(b) = name.strip_prefix("max-") {
                    (b, Cmp::Le)
                } else {
                    (name.as_str(), Cmp::Eq)
                };
                test(numeric(base, d)?, c, feature_value(base, rest)?)
            }
        });
    }
    // Range syntax: (name op value), (value op name), (value op name op value).
    if let Some(name) = v[0].ident() {
        let name = name.to_ascii_lowercase();
        let (c, k) = cmp_at(v, 1)?;
        return Some(test(numeric(&name, d)?, c, feature_value(&name, &v[1 + k..])?));
    }
    let pos = v.iter().position(|c| c.ident().is_some())?;
    let name = v[pos].ident()?.to_ascii_lowercase();
    let actual = numeric(&name, d)?;
    // Left part: value op name.
    let two = pos >= 2 && matches!(v[pos - 2], Cv::Token(Token::Delim('<' | '>'))) && matches!(v[pos - 1], Cv::Token(Token::Delim('=')));
    let op_start = if two { pos - 2 } else { pos.checked_sub(1)? };
    let (c1, k1) = cmp_at(v, op_start)?;
    if op_start + k1 != pos {
        return None;
    }
    let lhs = feature_value(&name, &v[..op_start])?;
    let mut ok = test(actual, flip(c1), lhs);
    if pos + 1 < v.len() {
        let (c2, k2) = cmp_at(v, pos + 1)?;
        ok = ok && test(actual, c2, feature_value(&name, &v[pos + 1 + k2..])?);
    }
    Some(ok)
}
