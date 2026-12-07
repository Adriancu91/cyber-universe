//! `<color>` values, written from CSS Color Level 4 §4–§8: hex, named colors, `transparent`, `currentcolor`,
//! the system colors we need, and the functions rgb() / rgba() / hsl() / hsla() / hwb()
//! (both the legacy comma syntax and the modern space syntax with `none` and `/ alpha`).

use super::named_colors::NAMED;
use super::parser::{self, Cv};
use super::tokenizer::Token;
use alloc::vec::Vec;

/// sRGB with channels in 0..=255 (not rounded) and alpha in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

    pub fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r: r as f64, g: g as f64, b: b as f64, a: 1.0 }
    }

    /// 0xAARRGGBB with every channel rounded.
    pub fn to_argb(&self) -> u32 {
        let c = |v: f64| round(clamp(v, 0.0, 255.0)) as u32;
        (c(self.a * 255.0) << 24) | (c(self.r) << 16) | (c(self.g) << 8) | c(self.b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    Current,
    Rgba(Rgba),
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn floor(v: f64) -> f64 {
    let t = v as i64 as f64;
    if t > v { t - 1.0 } else { t }
}

fn round(v: f64) -> f64 {
    floor(v + 0.5)
}

/// Parses a color from text (one component value, whitespace around it allowed).
pub fn parse_str(s: &str) -> Option<Color> {
    parse(&parser::parse_component_value(s).ok()?)
}

pub fn parse(cv: &Cv) -> Option<Color> {
    match cv {
        Cv::Token(Token::Hash(h, _)) => hex(h).map(Color::Rgba),
        Cv::Token(Token::Ident(name)) => keyword(name),
        Cv::Function(name, args) => function(name, args).map(Color::Rgba),
        _ => None,
    }
}

fn hex(h: &str) -> Option<Rgba> {
    let d: Vec<u32> = h.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    let (r, g, b, a) = match d.len() {
        3 => (d[0] * 17, d[1] * 17, d[2] * 17, 255),
        4 => (d[0] * 17, d[1] * 17, d[2] * 17, d[3] * 17),
        6 => (d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], 255),
        8 => (d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], d[6] * 16 + d[7]),
        _ => return None,
    };
    Some(Rgba { r: r as f64, g: g as f64, b: b as f64, a: a as f64 / 255.0 })
}

/// The system colors (CSS Color 4 §6.2) with the values of a light theme.
const SYSTEM: &[(&str, [u8; 3])] = &[
    ("accentcolor", [0, 102, 204]),
    ("accentcolortext", [255, 255, 255]),
    ("activetext", [255, 0, 0]),
    ("buttonborder", [118, 118, 118]),
    ("buttonface", [239, 239, 239]),
    ("buttontext", [0, 0, 0]),
    ("canvas", [255, 255, 255]),
    ("canvastext", [0, 0, 0]),
    ("field", [255, 255, 255]),
    ("fieldtext", [0, 0, 0]),
    ("graytext", [109, 109, 109]),
    ("highlight", [181, 213, 255]),
    ("highlighttext", [0, 0, 0]),
    ("linktext", [0, 0, 238]),
    ("mark", [255, 255, 0]),
    ("marktext", [0, 0, 0]),
    ("selecteditem", [0, 102, 204]),
    ("selecteditemtext", [255, 255, 255]),
    ("threeddarkshadow", [118, 118, 118]),
    ("threedface", [240, 240, 240]),
    ("threedhighlight", [255, 255, 255]),
    ("threedlightshadow", [192, 192, 192]),
    ("threedshadow", [160, 160, 160]),
    ("visitedtext", [85, 26, 139]),
];

fn keyword(name: &str) -> Option<Color> {
    let mut buf = [0u8; 24];
    if name.len() > buf.len() || !name.is_ascii() {
        return None;
    }
    let low = &mut buf[..name.len()];
    low.copy_from_slice(name.as_bytes());
    low.make_ascii_lowercase();
    let low = core::str::from_utf8(low).ok()?;
    match low {
        "transparent" => return Some(Color::Rgba(Rgba::TRANSPARENT)),
        "currentcolor" => return Some(Color::Current),
        _ => {}
    }
    let find = |t: &[(&str, [u8; 3])]| t.binary_search_by(|(k, _)| k.cmp(&low)).ok().map(|i| t[i].1);
    let [r, g, b] = find(NAMED).or_else(|| find(SYSTEM))?;
    Some(Color::Rgba(Rgba::rgb(r, g, b)))
}

/// One argument of a color function.
#[derive(Clone, Copy, PartialEq)]
enum Arg {
    Num(f64),
    Pct(f64),
    /// An angle, in degrees.
    Deg(f64),
    None,
}

/// Splits the arguments: Ok((values, alpha, legacy)) with commas (legacy) or spaces and `/`.
fn args(list: &[Cv]) -> Option<(Vec<Arg>, Option<Arg>, bool)> {
    let mut vals = Vec::new();
    let mut alpha = None;
    let mut seen_slash = false;
    let mut commas = 0;
    let mut expect_value = true;
    let one = |c: &Cv| -> Option<Arg> {
        Some(match c {
            Cv::Token(Token::Number(n)) => Arg::Num(n.value),
            Cv::Token(Token::Percentage(n)) => Arg::Pct(n.value),
            Cv::Token(Token::Dimension(n, u)) => {
                let k = match u.to_ascii_lowercase().as_str() {
                    "deg" => 1.0,
                    "grad" => 0.9,
                    "rad" => 180.0 / core::f64::consts::PI,
                    "turn" => 360.0,
                    _ => return None,
                };
                Arg::Deg(n.value * k)
            }
            Cv::Token(Token::Ident(s)) if s.eq_ignore_ascii_case("none") => Arg::None,
            _ => return None,
        })
    };
    for c in list.iter().filter(|c| !c.is_ws()) {
        match c {
            Cv::Token(Token::Comma) => {
                if expect_value || seen_slash || (commas == 0 && vals.len() != 1) {
                    return None;
                }
                commas += 1;
                expect_value = true;
            }
            Cv::Token(Token::Delim('/')) => {
                if seen_slash || commas > 0 || vals.len() != 3 {
                    return None;
                }
                seen_slash = true;
                expect_value = true;
            }
            _ => {
                let a = one(c)?;
                if seen_slash {
                    if alpha.is_some() {
                        return None;
                    }
                    alpha = Some(a);
                } else {
                    if commas > 0 && !expect_value {
                        return None;
                    }
                    if commas > 0 && commas != vals.len() {
                        return None;
                    }
                    vals.push(a);
                }
                expect_value = false;
            }
        }
    }
    if expect_value && (seen_slash || commas > 0) {
        return None;
    }
    let legacy = commas > 0;
    if legacy {
        if vals.len() == 4 {
            alpha = vals.pop();
        }
        if vals.len() != 3 || vals.iter().chain(alpha.iter()).any(|a| *a == Arg::None) {
            return None;
        }
    } else if vals.len() != 3 {
        return None;
    }
    Some((vals, alpha, legacy))
}

fn alpha_of(a: Option<Arg>) -> Option<f64> {
    Some(clamp(
        match a {
            None => 1.0,
            Some(Arg::Num(v)) => v,
            Some(Arg::Pct(v)) => v / 100.0,
            Some(Arg::None) => 0.0,
            Some(Arg::Deg(_)) => return None,
        },
        0.0,
        1.0,
    ))
}

fn hue_of(a: Arg) -> Option<f64> {
    let h = match a {
        Arg::Num(v) | Arg::Deg(v) => v,
        Arg::None => 0.0,
        Arg::Pct(_) => return None,
    };
    Some(h - floor(h / 360.0) * 360.0)
}

/// sRGB channels 0..=1 of a hue (degrees) with saturation and lightness 0..=1 (CSS Color 4 §7.1).
fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let a = s * if l < 1.0 - l { l } else { 1.0 - l };
        let m = clamp(if k - 3.0 < 9.0 - k { k - 3.0 } else { 9.0 - k }, -1.0, 1.0);
        l - a * m
    };
    [f(0.0), f(8.0), f(4.0)]
}

fn function(name: &str, list: &[Cv]) -> Option<Rgba> {
    let name = name.to_ascii_lowercase();
    let (v, alpha, legacy) = args(list)?;
    let a = alpha_of(alpha)?;
    match name.as_str() {
        "rgb" | "rgba" => {
            // Legacy: all numbers or all percentages. Modern: each one either.
            if legacy && !(v.iter().all(|x| matches!(x, Arg::Num(_))) || v.iter().all(|x| matches!(x, Arg::Pct(_)))) {
                return None;
            }
            let mut ch = [0.0; 3];
            for (o, x) in ch.iter_mut().zip(&v) {
                *o = clamp(
                    match x {
                        Arg::Num(n) => *n,
                        Arg::Pct(p) => p * 255.0 / 100.0,
                        Arg::None => 0.0,
                        Arg::Deg(_) => return None,
                    },
                    0.0,
                    255.0,
                );
            }
            Some(Rgba { r: ch[0], g: ch[1], b: ch[2], a })
        }
        "hsl" | "hsla" => {
            let h = hue_of(v[0])?;
            let pct = |x: Arg| -> Option<f64> {
                match x {
                    Arg::Pct(p) => Some(p),
                    Arg::Num(n) if !legacy => Some(n),
                    Arg::None => Some(0.0),
                    _ => None,
                }
            };
            let s = clamp(pct(v[1])?, 0.0, 100.0) / 100.0;
            let l = clamp(pct(v[2])?, 0.0, 100.0) / 100.0;
            let [r, g, b] = hsl_to_rgb(h, s, l);
            Some(Rgba { r: r * 255.0, g: g * 255.0, b: b * 255.0, a })
        }
        "hwb" if !legacy => {
            let h = hue_of(v[0])?;
            let pct = |x: Arg| -> Option<f64> {
                match x {
                    Arg::Pct(p) | Arg::Num(p) => Some(clamp(p, 0.0, 100.0) / 100.0),
                    Arg::None => Some(0.0),
                    Arg::Deg(_) => None,
                }
            };
            let (w, bl) = (pct(v[1])?, pct(v[2])?);
            let ch = if w + bl >= 1.0 {
                let g = w / (w + bl);
                [g, g, g]
            } else {
                hsl_to_rgb(h, 1.0, 0.5).map(|c| c * (1.0 - w - bl) + w)
            };
            Some(Rgba { r: ch[0] * 255.0, g: ch[1] * 255.0, b: ch[2] * 255.0, a })
        }
        _ => None,
    }
}
