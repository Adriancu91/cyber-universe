//! CSS colours (CSS Color Module Level 4): names, `#…`, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`,
//! `color()`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_js::numbers::{cos, floor, pow, sin};

pub type Color = [f32; 4];

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Percent(f64),
    /// In degrees.
    Angle(f64),
    Word(String),
    Comma,
    Slash,
    Space,
}

/// The tokens inside the brackets; `None` = something that no colour has.
fn tokens(t: &str) -> Option<Vec<Token>> {
    let b = t.as_bytes();
    let (mut i, mut out) = (0, Vec::new());
    while i < b.len() {
        match b[i] {
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => {
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                out.push(Token::Space);
            }
            b',' => (i, _) = (i + 1, out.push(Token::Comma)),
            b'/' if b.get(i + 1) == Some(&b'*') => i = t[i + 2..].find("*/").map_or(b.len(), |k| i + k + 4),
            b'/' => (i, _) = (i + 1, out.push(Token::Slash)),
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let from = i;
                if matches!(b[i], b'+' | b'-') {
                    i += 1;
                }
                let digits = |mut i: usize| {
                    while b.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    i
                };
                let whole = digits(i);
                let mut end = whole;
                if b.get(whole) == Some(&b'.') && b.get(whole + 1).is_some_and(u8::is_ascii_digit) {
                    end = digits(whole + 1);
                }
                if end == i {
                    return None;
                }
                if matches!(b.get(end), Some(b'e' | b'E')) {
                    let k = end + 1 + matches!(b.get(end + 1), Some(b'+' | b'-')) as usize;
                    if b.get(k).is_some_and(u8::is_ascii_digit) {
                        end = digits(k);
                    }
                }
                let v: f64 = t[from..end].trim_start_matches('+').parse().ok()?;
                i = end;
                while b.get(i).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'%') {
                    i += 1;
                }
                out.push(match t[end..i].to_ascii_lowercase().as_str() {
                    "" => Token::Number(v),
                    "%" => Token::Percent(v),
                    "deg" => Token::Angle(v),
                    "grad" => Token::Angle(v * 0.9),
                    "rad" => Token::Angle(v.to_degrees()),
                    "turn" => Token::Angle(v * 360.0),
                    _ => return None,
                });
            }
            c if c.is_ascii_alphabetic() => {
                let from = i;
                while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-') {
                    i += 1;
                }
                out.push(Token::Word(t[from..i].to_ascii_lowercase()));
            }
            _ => return None,
        }
    }
    Some(out)
}

/// The three parts, the alpha, and whether they stood between commas.
fn parts(list: Vec<Token>) -> Option<(Vec<Token>, Option<Token>, bool)> {
    let commas = list.contains(&Token::Comma);
    let (mut main, mut alpha) = (Vec::new(), None);
    let mut sign = None;
    for t in list {
        match t {
            Token::Space => continue,
            Token::Comma | Token::Slash => {
                // Two signs without anything between them, one at the beginning, or the slash after commas.
                if sign.is_some() || main.is_empty() || (t == Token::Slash && (commas || main.len() != 3)) {
                    return None;
                }
                sign = Some(t);
                continue;
            }
            _ => {}
        }
        if commas && !main.is_empty() && sign.is_none() {
            return None;
        }
        if sign == Some(Token::Slash) || (commas && main.len() == 3) {
            if alpha.is_some() {
                return None;
            }
            alpha = Some(t);
        } else {
            main.push(t);
        }
        sign = None;
    }
    (sign.is_none() && main.len() == 3).then_some((main, alpha, commas))
}

/// A colour: its value and the text that scripts read back. `current` = what `currentcolor` is.
pub fn parse(text: &str, current: Color) -> Option<(Color, String)> {
    let t = text.trim_matches([' ', '\t', '\n', '\r', '\x0c']).to_ascii_lowercase();
    let old = |c: Color| Some((c, legacy(c)));
    if let Some(h) = t.strip_prefix('#') {
        if !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        let b = match h.len() {
            3 => [(n >> 8) * 17, (n >> 4 & 15) * 17, (n & 15) * 17, 255],
            4 => [(n >> 12) * 17, (n >> 8 & 15) * 17, (n >> 4 & 15) * 17, (n & 15) * 17],
            6 => [n >> 16, n >> 8 & 255, n & 255, 255],
            8 => [n >> 24, n >> 16 & 255, n >> 8 & 255, n & 255],
            _ => return None,
        };
        return old(b.map(|v| v as f32 / 255.0));
    }
    let Some(k) = t.find('(') else {
        return match t.as_str() {
            "transparent" => old([0.0; 4]),
            "currentcolor" => old(current),
            _ => NAMES.iter().chain(SYSTEM).find(|n| n.0 == t).and_then(|n| old([(n.1 >> 16) as f32 / 255.0, (n.1 >> 8 & 255) as f32 / 255.0, (n.1 & 255) as f32 / 255.0, 1.0])),
        };
    };
    let name = &t[..k];
    if name == "color-mix" {
        return mix(t[k + 1..].strip_suffix(')')?, current);
    }
    let inner = match t[k + 1..].find(')') {
        Some(e) if e + k + 2 == t.len() => &t[k + 1..k + 1 + e],
        Some(_) => return None,
        None => &t[k + 1..],
    };
    if let Some(rest) = t[k + 1..].trim_start().strip_prefix("from ") {
        return relative(name, rest.strip_suffix(')')?, current);
    }
    let mut list = tokens(inner)?;
    let mut space = String::new();
    if name == "color" {
        while list.first() == Some(&Token::Space) {
            list.remove(0);
        }
        match list.first()? {
            Token::Word(w) if w != "none" => space = w.clone(),
            _ => return None,
        }
        list.remove(0);
    }
    let (p, alpha, commas) = parts(list)?;
    let none = |t: &Token| !commas && matches!(t, Token::Word(w) if w == "none");
    let a = match &alpha {
        None => 1.0,
        Some(Token::Number(v)) => *v,
        Some(Token::Percent(v)) => v / 100.0,
        Some(t) if none(t) => 0.0,
        _ => return None,
    };
    let a = if a.is_nan() { 0.0 } else { a.clamp(0.0, 1.0) } as f32;
    let hue = |t: &Token| match t {
        Token::Number(v) | Token::Angle(v) => Some(*v - floor(*v / 360.0) * 360.0),
        t if none(t) => Some(0.0),
        _ => None,
    };
    // A number, or a share of `whole`.
    let part = |t: &Token, whole: f64| match t {
        Token::Number(v) => Some(*v),
        Token::Percent(v) => Some(v / 100.0 * whole),
        t if none(t) => Some(0.0),
        _ => None,
    };
    match name {
        "rgb" | "rgba" => {
            if commas && !(p.iter().all(|t| matches!(t, Token::Number(_))) || p.iter().all(|t| matches!(t, Token::Percent(_)))) {
                return None;
            }
            let v = |i: usize| part(&p[i], 255.0).map(|v| (v.clamp(0.0, 255.0) / 255.0) as f32);
            old([v(0)?, v(1)?, v(2)?, a])
        }
        "hsl" | "hsla" | "hwb" => {
            if commas && (name == "hwb" || !p[1..].iter().all(|t| matches!(t, Token::Percent(_)))) {
                return None;
            }
            let (h, x, y) = (hue(&p[0])?, part(&p[1], 100.0)? / 100.0, part(&p[2], 100.0)? / 100.0);
            let c = if name == "hwb" {
                let (w, b) = (x.max(0.0), y.max(0.0));
                if w + b >= 1.0 { [w / (w + b); 3] } else { hsl(h, 1.0, 0.5).map(|v| v * (1.0 - w - b) + w) }
            } else {
                hsl(h, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
            };
            old([c[0] as f32, c[1] as f32, c[2] as f32, a])
        }
        "lab" | "oklab" | "lch" | "oklch" if !commas => {
            let ok = name.starts_with("ok");
            let l = part(&p[0], if ok { 1.0 } else { 100.0 })?.clamp(0.0, if ok { 1.0 } else { 100.0 });
            let (x, y) = if name.ends_with("lch") {
                (part(&p[1], if ok { 0.4 } else { 150.0 })?.max(0.0), hue(&p[2])?)
            } else {
                let whole = if ok { 0.4 } else { 125.0 };
                (part(&p[1], whole)?, part(&p[2], whole)?)
            };
            let (m, n) = if name.ends_with("lch") { (x * cos(y.to_radians()), x * sin(y.to_radians())) } else { (x, y) };
            let c = if ok { from_oklab(l, m, n) } else { from_lab(l, m, n) };
            Some((shown(c, a), format!("{name}({} {} {}{})", show(l), show(x), show(y), slash(a))))
        }
        "color" if !commas => {
            let v = [part(&p[0], 1.0)?, part(&p[1], 1.0)?, part(&p[2], 1.0)?];
            let c = match space.as_str() {
                "srgb" => v.map(linear),
                "srgb-linear" => v,
                "display-p3" => times(&XYZ_TO_RGB, times(&P3_TO_XYZ, v.map(linear))),
                "display-p3-linear" => times(&XYZ_TO_RGB, times(&P3_TO_XYZ, v)),
                "xyz" | "xyz-d65" => times(&XYZ_TO_RGB, v),
                "xyz-d50" => times(&XYZ_TO_RGB, times(&D50_TO_D65, v)),
                _ => return None,
            };
            let space = if space == "xyz" { "xyz-d65".into() } else { space };
            Some((shown(c, a), format!("color({space} {} {} {}{})", show(v[0]), show(v[1]), show(v[2]), slash(a))))
        }
        _ => None,
    }
}

/// Cuts at the commas that are not inside brackets.
fn commas(t: &str) -> Vec<&str> {
    let (mut out, mut from, mut deep) = (Vec::new(), 0, 0);
    for (i, c) in t.char_indices() {
        match c {
            '(' => deep += 1,
            ')' => deep -= 1,
            ',' if deep == 0 => {
                out.push(t[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(t[from..].trim());
    out
}

/// `color-mix(in srgb, a 30%, b)` (CSS Color 5, 2), in the spaces without angles.
fn mix(inner: &str, current: Color) -> Option<(Color, String)> {
    let parts = commas(inner);
    let [space, a, b] = parts.as_slice() else { return None };
    let light = match space.strip_prefix("in")?.trim() {
        "srgb" => false,
        "srgb-linear" => true,
        _ => return None,
    };
    let one = |t: &str| -> Option<(Color, Option<f64>)> {
        let share = |w: &str| w.strip_suffix('%')?.parse::<f64>().ok().filter(|v| (0.0..=100.0).contains(v));
        if let Some((c, p)) = t.rsplit_once(' ').and_then(|(c, p)| Some((c, share(p)?))) {
            return Some((parse(c, current)?.0, Some(p)));
        }
        if let Some((p, c)) = t.split_once(' ').and_then(|(p, c)| Some((share(p)?, c))) {
            return Some((parse(c, current)?.0, Some(p)));
        }
        Some((parse(t, current)?.0, None))
    };
    let ((x, p), (y, q)) = (one(a)?, one(b)?);
    let (p, q) = match (p, q) {
        (None, None) => (50.0, 50.0),
        (Some(p), None) => (p, 100.0 - p),
        (None, Some(q)) => (100.0 - q, q),
        (Some(p), Some(q)) => (p, q),
    };
    if p + q == 0.0 {
        return None;
    }
    let (k, less) = (q / (p + q), ((p + q) / 100.0).min(1.0));
    let alpha = x[3] as f64 * (1.0 - k) + y[3] as f64 * k;
    let go = |v: f32| if light { linear(v as f64) } else { v as f64 };
    let v: [f64; 3] = core::array::from_fn(|i| if alpha > 0.0 { (go(x[i]) * x[3] as f64 * (1.0 - k) + go(y[i]) * y[3] as f64 * k) / alpha } else { 0.0 });
    let a = (alpha * less) as f32;
    let name = if light { "srgb-linear" } else { "srgb" };
    Some((shown(if light { v } else { v.map(linear) }, a), format!("color({name} {} {} {}{})", show(v[0]), show(v[1]), show(v[2]), slash(a))))
}

/// `rgb(from red g r b / alpha)` (CSS Color 5, 4): the parts of another colour by name, or numbers.
fn relative(name: &str, inner: &str, current: Color) -> Option<(Color, String)> {
    if !matches!(name, "rgb" | "rgba") {
        return None;
    }
    let mut deep = 0;
    let inner = inner.trim_start();
    let end = inner.find(|c: char| {
        deep += (c == '(') as i32 - (c == ')') as i32;
        c == ' ' && deep == 0
    })?;
    let from = parse(&inner[..end], current)?.0;
    let list = tokens(&inner[end..])?.into_iter().map(|t| match &t {
        Token::Word(w) => match w.as_str() {
            "r" => Token::Number(from[0] as f64 * 255.0),
            "g" => Token::Number(from[1] as f64 * 255.0),
            "b" => Token::Number(from[2] as f64 * 255.0),
            "alpha" => Token::Number(from[3] as f64),
            _ => t,
        },
        _ => t,
    });
    let (p, alpha, commas) = parts(list.collect())?;
    if commas {
        return None;
    }
    let part = |t: &Token, whole: f64| match t {
        Token::Number(v) => Some(*v / whole),
        Token::Percent(v) => Some(v / 100.0),
        Token::Word(w) if w == "none" => Some(0.0),
        _ => None,
    };
    let v = [part(&p[0], 255.0)?, part(&p[1], 255.0)?, part(&p[2], 255.0)?];
    let a = match alpha {
        Some(t) => part(&t, 1.0)?.clamp(0.0, 1.0) as f32,
        None => from[3],
    };
    Some((shown(v.map(linear), a), format!("color(srgb {} {} {}{})", show(v[0]), show(v[1]), show(v[2]), slash(a))))
}

fn slash(a: f32) -> String {
    if a < 1.0 { format!(" / {}", show(a as f64)) } else { String::new() }
}

fn show(v: f64) -> String {
    let k = 1e5;
    let v = floor(v * k + 0.5) / k;
    if v == 0.0 { "0".to_string() } else { format!("{v}") }
}

/// As `fillStyle` gives it back: `#rrggbb`, or `rgba(…)` when something shows through.
fn legacy(c: Color) -> String {
    let [r, g, b, a] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    if a == 255 {
        return format!("#{r:02x}{g:02x}{b:02x}");
    }
    format!("rgba({r}, {g}, {b}, {})", alpha_text(a))
}

/// The shortest text that means this alpha (two decimals if they are enough, else three).
fn alpha_text(a: u8) -> String {
    let v = a as f64 / 255.0;
    for k in [100.0, 1000.0] {
        let w = floor(v * k + 0.5) / k;
        if floor(w * 255.0 + 0.5) as u8 == a {
            return format!("{w}");
        }
    }
    format!("{v}")
}

/// As `getComputedStyle` gives it.
pub fn computed(text: &str) -> Option<String> {
    let (c, t) = parse(text, [0.0, 0.0, 0.0, 1.0])?;
    if !t.starts_with('#') {
        return Some(t);
    }
    let [r, g, b, _] = c.map(|v| (v * 255.0 + 0.5) as u8);
    Some(format!("rgb({r}, {g}, {b})"))
}

fn hsl(h: f64, s: f64, l: f64) -> [f64; 3] {
    let f = |n: f64| {
        let k = n + h / 30.0;
        let k = k - floor(k / 12.0) * 12.0;
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

type Three = [[f64; 3]; 3];

fn times(m: &Three, v: [f64; 3]) -> [f64; 3] {
    core::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn linear(v: f64) -> f64 {
    let a = v.abs();
    let l = if a <= 0.04045 { a / 12.92 } else { pow((a + 0.055) / 1.055, 2.4) };
    if v < 0.0 { -l } else { l }
}

/// Linear light → what a screen gets, cut to what it can show.
fn shown(c: [f64; 3], a: f32) -> Color {
    let g = |v: f64| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * pow(v, 1.0 / 2.4) - 0.055 }.clamp(0.0, 1.0) as f32;
    [g(c[0]), g(c[1]), g(c[2]), a]
}

// The matrices of CSS Color 4, "Sample code for color conversions".
const XYZ_TO_RGB: Three = [[3.240_969_941_904_522_6, -1.537_383_177_570_094, -0.498_610_760_293_003_4], [-0.969_243_636_280_879_6, 1.875_967_501_507_720_2, 0.041_555_057_407_175_59], [0.055_630_079_696_993_66, -0.203_976_958_888_976_52, 1.056_971_514_242_878_6]];
const P3_TO_XYZ: Three = [[0.486_570_948_648_216_2, 0.265_667_693_169_093_06, 0.198_217_285_234_362_5], [0.228_974_564_069_748_8, 0.691_738_521_836_506_4, 0.079_286_914_093_745], [0.0, 0.045_113_381_858_902_64, 1.043_944_368_900_976]];
const D50_TO_D65: Three = [[0.955_473_452_704_218_2, -0.023_098_536_874_261_423, 0.063_259_308_661_021_7], [-0.028_369_706_963_208_136, 1.009_995_458_005_822_6, 0.021_041_398_966_943_008], [0.012_314_001_688_319_899, -0.020_507_696_433_477_912, 1.330_365_936_608_075_3]];

fn from_lab(l: f64, a: f64, b: f64) -> [f64; 3] {
    let (k, e) = (24389.0 / 27.0, 216.0 / 24389.0);
    let y = (l + 16.0) / 116.0;
    let (x, z) = (a / 500.0 + y, y - b / 200.0);
    let f = |v: f64| if v * v * v > e { v * v * v } else { (116.0 * v - 16.0) / k };
    let yy = if l > k * e { y * y * y } else { l / k };
    times(&XYZ_TO_RGB, times(&D50_TO_D65, [f(x) * 0.964_295_676_429_567_7, yy, f(z) * 0.825_104_602_510_460_1]))
}

fn from_oklab(l: f64, a: f64, b: f64) -> [f64; 3] {
    let v = times(&[[1.0, 0.396_337_777_376_174_9, 0.215_803_757_309_913_6], [1.0, -0.105_561_345_815_658_6, -0.063_854_172_825_813_3], [1.0, -0.089_484_177_529_811_8, -1.291_485_548_019_409_2]], [l, a, b]).map(|v| v * v * v);
    times(&XYZ_TO_RGB, times(&[[1.226_879_875_845_924_3, -0.557_814_994_460_217_1, 0.281_391_045_665_964_7], [-0.040_575_745_214_800_8, 1.112_286_803_280_317, -0.071_711_058_065_516_4], [-0.076_372_936_674_660_1, -0.421_493_332_402_243_2, 1.586_924_019_836_781_6]], v))
}

/// CSS Color 4, "named colors".
#[rustfmt::skip]
pub const NAMES: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff), ("aquamarine", 0x7fffd4), ("azure", 0xf0ffff), ("beige", 0xf5f5dc), ("bisque", 0xffe4c4), ("black", 0x000000),
    ("blanchedalmond", 0xffebcd), ("blue", 0x0000ff), ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a), ("burlywood", 0xdeb887), ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00), ("chocolate", 0xd2691e),
    ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed), ("cornsilk", 0xfff8dc), ("crimson", 0xdc143c), ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkcyan", 0x008b8b), ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400), ("darkgrey", 0xa9a9a9), ("darkkhaki", 0xbdb76b), ("darkmagenta", 0x8b008b), ("darkolivegreen", 0x556b2f), ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000), ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f), ("darkslateblue", 0x483d8b), ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f), ("darkturquoise", 0x00ced1), ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493), ("deepskyblue", 0x00bfff), ("dimgray", 0x696969), ("dimgrey", 0x696969), ("dodgerblue", 0x1e90ff), ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0), ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc), ("ghostwhite", 0xf8f8ff), ("gold", 0xffd700), ("goldenrod", 0xdaa520), ("gray", 0x808080), ("green", 0x008000), ("greenyellow", 0xadff2f),
    ("grey", 0x808080), ("honeydew", 0xf0fff0), ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c), ("indigo", 0x4b0082), ("ivory", 0xfffff0), ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5), ("lawngreen", 0x7cfc00), ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6), ("lightcoral", 0xf08080), ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2), ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90), ("lightgrey", 0xd3d3d3), ("lightpink", 0xffb6c1), ("lightsalmon", 0xffa07a), ("lightseagreen", 0x20b2aa), ("lightskyblue", 0x87cefa), ("lightslategray", 0x778899), ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de), ("lightyellow", 0xffffe0), ("lime", 0x00ff00), ("limegreen", 0x32cd32), ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000), ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3), ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371), ("mediumslateblue", 0x7b68ee), ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc), ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1), ("moccasin", 0xffe4b5), ("navajowhite", 0xffdead), ("navy", 0x000080), ("oldlace", 0xfdf5e6), ("olive", 0x808000),
    ("olivedrab", 0x6b8e23), ("orange", 0xffa500), ("orangered", 0xff4500), ("orchid", 0xda70d6), ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98), ("paleturquoise", 0xafeeee), ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5), ("peachpuff", 0xffdab9), ("peru", 0xcd853f), ("pink", 0xffc0cb), ("plum", 0xdda0dd), ("powderblue", 0xb0e0e6), ("purple", 0x800080), ("rebeccapurple", 0x663399),
    ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1), ("saddlebrown", 0x8b4513), ("salmon", 0xfa8072), ("sandybrown", 0xf4a460), ("seagreen", 0x2e8b57), ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d), ("silver", 0xc0c0c0), ("skyblue", 0x87ceeb), ("slateblue", 0x6a5acd), ("slategray", 0x708090), ("slategrey", 0x708090), ("snow", 0xfffafa), ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4), ("tan", 0xd2b48c), ("teal", 0x008080), ("thistle", 0xd8bfd8), ("tomato", 0xff6347), ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3),
    ("white", 0xffffff), ("whitesmoke", 0xf5f5f5), ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];
/// "System colors" and the old names that now mean one of them: our own values.
#[rustfmt::skip]
const SYSTEM: &[(&str, u32)] = &[
    ("accentcolor", 0x1a73e8), ("accentcolortext", 0xffffff), ("activetext", 0xff0000), ("buttonborder", 0x767676), ("buttonface", 0xf0f0f0), ("buttontext", 0x000000), ("canvas", 0xffffff), ("canvastext", 0x000000),
    ("field", 0xffffff), ("fieldtext", 0x000000), ("graytext", 0x808080), ("highlight", 0x3390ff), ("highlighttext", 0xffffff), ("linktext", 0x0000ee), ("mark", 0xffff00), ("marktext", 0x000000),
    ("selecteditem", 0x3390ff), ("selecteditemtext", 0xffffff), ("visitedtext", 0x551a8b),
    ("activeborder", 0x767676), ("activecaption", 0xffffff), ("appworkspace", 0xffffff), ("background", 0xffffff), ("buttonhighlight", 0xf0f0f0), ("buttonshadow", 0xf0f0f0), ("captiontext", 0x000000), ("inactiveborder", 0x767676),
    ("inactivecaption", 0xffffff), ("inactivecaptiontext", 0x808080), ("infobackground", 0xffffff), ("infotext", 0x000000), ("menu", 0xffffff), ("menutext", 0x000000), ("scrollbar", 0xffffff), ("threeddarkshadow", 0x767676),
    ("threedface", 0xf0f0f0), ("threedhighlight", 0x767676), ("threedlightshadow", 0x767676), ("threedshadow", 0x767676), ("window", 0xffffff), ("windowframe", 0x767676), ("windowtext", 0x000000),
];
