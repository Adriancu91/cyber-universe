//! CSS colours (CSS Color Module Level 4 and 5): names, `#…`, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`,
//! `oklch()`, `color()`, `color-mix()`, colours made from others (`rgb(from red r g b)`), `alpha()`, `contrast-color()`,
//! `light-dark()`.

use crate::socoteli::{Kind, Sums, Val};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_js::numbers::{atan2, cos, floor, pow, sin, sqrt};

pub type Color = [f32; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Space {
    Rgb,
    /// The same numbers, written with `color()`.
    Srgb,
    Hsl,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
    SrgbLinear,
    P3,
    P3Linear,
    A98,
    Prophoto,
    Rec2020,
    XyzD50,
    Xyz,
}
use Space::*;

/// A colour before it is cut to what a screen shows.
#[derive(Clone, Copy, Debug)]
struct Ink {
    space: Space,
    /// `rgb` and the spaces of `color()`: 0–1; angles in degrees; `hsl`, `hwb`, `lab`, `lch` in percent.
    v: [f64; 3],
    /// Parts that are `none`.
    none: [bool; 3],
    /// `None` = the alpha is `none`.
    a: Option<f64>,
    /// Written in one of the old ways: it is read back as `rgb()`.
    old: bool,
}

/// How deep colours may be made one from another.
const DEEPEST: u32 = 24;

/// A colour: its value and the text that scripts read back. `current` = what `currentcolor` is.
#[inline(never)]
pub fn parse(text: &str, current: Color) -> Option<(Color, String)> {
    let mut t = text.to_ascii_lowercase();
    while let Some(i) = t.find("/*") {
        let e = t[i + 2..].find("*/").map_or(t.len(), |e| i + e + 4);
        t.replace_range(i..e, " ");
    }
    let t = t.trim_matches([' ', '\t', '\n', '\r', '\x0c']);
    let ink = read(t, current, 0)?;
    Some((ink.shown(), ink.text()))
}

/// A colour in Oklab (`[l, a, b, alpha]`, `none` as 0) and whether it was written in one of the old ways
/// (`rgb()`, `hsl()`, `hwb()`, names, `#…`): CSS Color 4, 12.1, mixes those in sRGB and the others in Oklab.
#[inline(never)]
pub fn oklab(text: &str, current: Color) -> Option<([f64; 4], bool)> {
    let t = text.to_ascii_lowercase();
    let t = t.trim_matches([' ', '\t', '\n', '\r', '\x0c']);
    let ink = read(t, current, 0)?;
    let k = ink.to(Oklab);
    let v: [f64; 3] = core::array::from_fn(|i| if k.none[i] { 0.0 } else { k.v[i] });
    Some(([v[0], v[1], v[2], ink.a.unwrap_or(0.0)], ink.old))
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

fn old(v: [f64; 3], a: f64) -> Ink {
    Ink { space: Rgb, v, none: [false; 3], a: Some(a), old: true }
}

fn read(t: &str, current: Color, deep: u32) -> Option<Ink> {
    if deep > DEEPEST {
        return None;
    }
    let of = |c: Color| old([c[0] as f64, c[1] as f64, c[2] as f64], c[3] as f64);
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
        let v = b.map(|v| v as f64 / 255.0);
        return Some(old([v[0], v[1], v[2]], v[3]));
    }
    let Some(k) = t.find('(') else {
        return match t {
            "transparent" => Some(old([0.0; 3], 0.0)),
            "currentcolor" => Some(of(current)),
            _ => NAMES.iter().chain(SYSTEM).find(|n| n.0 == t).map(|n| old([n.1 >> 16, n.1 >> 8 & 255, n.1 & 255].map(|v| v as f64 / 255.0), 1.0)),
        };
    };
    let name = &t[..k];
    // (The last bracket may be missing.)
    let inner = match closing(&t[k..]) {
        Some(e) if k + e + 1 == t.len() => &t[k + 1..k + e],
        Some(_) => return None,
        None => &t[k + 1..],
    };
    let inner = inner.trim();
    match name {
        "color-mix" => return mix(inner, current, deep),
        "light-dark" => {
            // (Our pages are light.)
            let l = cut(inner, ',');
            let [a, b] = l.as_slice() else { return None };
            read(b.trim(), current, deep + 1)?;
            return read(a.trim(), current, deep + 1);
        }
        "contrast-color" => {
            let c = read(inner, current, deep + 1)?.to(SrgbLinear).v.map(|v| v.clamp(0.0, 1.0));
            let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            return Some(old([if (y + 0.05) / 0.05 > 1.05 / (y + 0.05) { 0.0 } else { 1.0 }; 3], 1.0));
        }
        _ => {}
    }
    let (from, mut rest) = match inner.strip_prefix("from").filter(|r| r.starts_with(|c: char| c.is_ascii_whitespace())) {
        Some(r) => {
            let r = r.trim_start();
            let e = word_end(r);
            (Some(read(&r[..e], current, deep + 1)?), r[e..].trim_start())
        }
        None => (None, inner),
    };
    if name == "alpha" {
        let mut c = from?;
        let words = Words { space: c.space, from: Some(c) };
        if !rest.is_empty() {
            let (l, commas) = parts(rest.strip_prefix('/')?, &words)?;
            let [p] = l.as_slice() else { return None };
            if commas {
                return None;
            }
            c.a = alpha(Some(p))?;
        }
        c.old = false;
        return Some(c);
    }
    let space = match name {
        "rgb" | "rgba" => Rgb,
        "hsl" | "hsla" => Hsl,
        "hwb" => Hwb,
        "lab" => Lab,
        "lch" => Lch,
        "oklab" => Oklab,
        "oklch" => Oklch,
        "color" => {
            let e = word_end(rest);
            let s = named(&rest[..e])?;
            if matches!(s, Hsl | Hwb | Lab | Lch | Oklab | Oklch) {
                return None;
            }
            rest = rest[e..].trim_start();
            s
        }
        _ => return None,
    };
    let from = from.map(|c| c.to(space));
    let (main, after) = match cut(rest, '/').as_slice() {
        [a] => (*a, None),
        [a, b] => (*a, Some(*b)),
        _ => return None,
    };
    let words = Words { space, from };
    let (mut l, commas) = parts(main, &words)?;
    if commas && (from.is_some() || after.is_some() || !matches!(name, "rgb" | "rgba" | "hsl" | "hsla")) {
        return None;
    }
    let mut last = None;
    if let Some(t) = after {
        let (a, sep) = parts(t, &words)?;
        if a.len() != 1 || sep {
            return None;
        }
        last = a.first().copied();
    } else if commas && l.len() == 4 {
        last = l.pop();
    }
    let l: [Part; 3] = l.try_into().ok()?;
    if commas {
        let kinds = match name {
            "rgb" | "rgba" => l.iter().all(|p| matches!(p, Part::Num(v) if v.k == Kind::Number)) || l.iter().all(|p| matches!(p, Part::Num(v) if v.k == Kind::Percent)),
            _ => l[1..].iter().all(|p| matches!(p, Part::Num(v) if v.k == Kind::Percent)),
        };
        if !kinds || l.contains(&Part::None) || last == Some(Part::None) {
            return None;
        }
    }
    let a = match last {
        None => from.map_or(Some(1.0), |c| c.a),
        p => alpha(p.as_ref())?,
    };
    let (mut v, mut none) = ([0.0; 3], [false; 3]);
    for i in 0..3 {
        // (A part that is missing in the other colour stays missing where it is only named.)
        match l[i] {
            Part::None => none[i] = true,
            Part::Num(x) => v[i] = scaled(space, i, x)?,
        }
    }
    if name == "color" && from.is_none() {
        return Some(Ink { space, v, none, a, old: false });
    }
    match space {
        Rgb if from.is_none() => v = v.map(|v| v.clamp(0.0, 1.0)),
        Hsl => {
            v[1] = v[1].max(0.0);
            if from.is_none() {
                (v[1], v[2]) = (v[1].min(100.0), v[2].clamp(0.0, 100.0));
            }
        }
        Hwb if from.is_none() => (v[1], v[2]) = (v[1].max(0.0), v[2].max(0.0)),
        Lab | Lch => v[0] = v[0].clamp(0.0, 100.0),
        Oklab | Oklch => v[0] = v[0].clamp(0.0, 1.0),
        _ => {}
    }
    if matches!(space, Lch | Oklch) {
        v[1] = v[1].max(0.0);
    }
    Some(Ink { space, v, none, a, old: from.is_none() && matches!(space, Rgb | Hsl | Hwb) })
}

/// The bracket that closes the first one.
fn closing(t: &str) -> Option<usize> {
    let mut deep = 0;
    for (i, c) in t.char_indices() {
        match c {
            '(' => deep += 1,
            ')' => {
                deep -= 1;
                if deep == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
/// Cuts at a sign that is not inside brackets.
fn cut(t: &str, at: char) -> Vec<&str> {
    let (mut out, mut from, mut deep) = (Vec::new(), 0, 0);
    for (i, c) in t.char_indices() {
        match c {
            '(' => deep += 1,
            ')' => deep -= 1,
            c if c == at && deep == 0 => {
                out.push(&t[from..i]);
                from = i + at.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&t[from..]);
    out
}
/// Where the first value ends: a word or a function.
fn word_end(t: &str) -> usize {
    let mut deep = 0;
    for (i, c) in t.char_indices() {
        match c {
            '(' => deep += 1,
            ')' => {
                deep -= 1;
                if deep == 0 {
                    return i + 1;
                }
            }
            c if deep == 0 && (c.is_ascii_whitespace() || c == '/' || c == ',') => return i,
            _ => {}
        }
    }
    t.len()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    None,
    Num(Val),
}
/// What the names of parts mean in `rgb(from red r g b)`.
struct Words {
    space: Space,
    from: Option<Ink>,
}
impl Words {
    /// (As the numbers are written in that function.)
    fn part(&self, w: &str) -> Option<Part> {
        let c = self.from?;
        if w == "alpha" {
            return Some(c.a.map_or(Part::None, |n| Part::Num(Val { n, k: Kind::Number })));
        }
        let names = match self.space {
            Hsl => ["h", "s", "l"],
            Hwb => ["h", "w", "b"],
            Lab | Oklab => ["l", "a", "b"],
            Lch | Oklch => ["l", "c", "h"],
            Xyz | XyzD50 => ["x", "y", "z"],
            _ => ["r", "g", "b"],
        };
        let i = names.iter().position(|n| *n == w)?;
        let n = if self.space == Rgb { c.v[i] * 255.0 } else { c.v[i] };
        Some(if c.none[i] { Part::None } else { Part::Num(Val { n, k: Kind::Number }) })
    }
}
/// The parts of a colour, and whether commas stood between them.
fn parts(t: &str, words: &Words) -> Option<(Vec<Part>, bool)> {
    let unit = |u: &str| {
        Some(match u {
            "%" => Val { n: 1.0, k: Kind::Percent },
            "deg" => Val { n: 1.0, k: Kind::Angle },
            "grad" => Val { n: 0.9, k: Kind::Angle },
            "rad" => Val { n: 180.0 / core::f64::consts::PI, k: Kind::Angle },
            "turn" => Val { n: 360.0, k: Kind::Angle },
            _ => return None,
        })
    };
    let word = |w: &str| match words.part(w)? {
        Part::None => Some(0.0),
        Part::Num(v) => Some(v.n),
    };
    let mut p = Sums { t, i: 0, unit: &unit, word: &word, deep: 0 };
    let (mut out, mut commas, mut gaps) = (Vec::new(), 0, 0);
    p.space();
    while p.i < t.len() {
        if p.t[p.i..].starts_with("/*") {
            p.i = t[p.i + 2..].find("*/").map_or(t.len(), |e| p.i + e + 4);
            p.space();
            continue;
        }
        let w = p.name().to_string();
        if w == "none" {
            p.i += 4;
            out.push(Part::None);
        } else if let Some(x) = if p.t[p.i + w.len()..].starts_with('(') { None } else { words.part(&w) } {
            p.i += w.len();
            out.push(x);
        } else if !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit() || c == '-') && !p.t[p.i + w.len()..].starts_with('(') {
            return None;
        } else {
            out.push(Part::Num(p.one()?));
        }
        p.space();
        if p.eat(',') {
            commas += 1;
            p.space();
            if p.i == t.len() {
                return None;
            }
        } else if p.i < t.len() {
            gaps += 1;
        }
    }
    (commas == 0 || gaps == 0).then_some((out, commas > 0))
}
fn alpha(p: Option<&Part>) -> Option<Option<f64>> {
    Some(match p? {
        Part::None => None,
        Part::Num(v) => {
            let n = match v.k {
                Kind::Number => v.n,
                Kind::Percent => v.n / 100.0,
                _ => return None,
            };
            Some(if n.is_nan() { 0.0 } else { n.clamp(0.0, 1.0) })
        }
    })
}
/// A written number as a part of a colour.
fn scaled(space: Space, i: usize, x: Val) -> Option<f64> {
    let hue = matches!((space, i), (Hsl | Hwb, 0) | (Lch | Oklch, 2));
    let n = if x.n.is_nan() { 0.0 } else { x.n.clamp(-1e30, 1e30) };
    if hue {
        return match x.k {
            Kind::Number | Kind::Angle => Some(n - floor(n / 360.0) * 360.0),
            _ => None,
        };
    }
    // What 100 % is, and how the numbers are kept.
    let (whole, unit) = match (space, i) {
        (Rgb, _) => (1.0, 1.0 / 255.0),
        (Hsl | Hwb, _) | (Lab | Lch, 0) => (100.0, 1.0),
        (Lab, _) => (125.0, 1.0),
        (Lch, _) => (150.0, 1.0),
        (Oklab | Oklch, 0) => (1.0, 1.0),
        (Oklab | Oklch, _) => (0.4, 1.0),
        _ => (1.0, 1.0),
    };
    match x.k {
        Kind::Number => Some(n * unit),
        Kind::Percent => Some(n / 100.0 * whole),
        _ => None,
    }
}
fn named(t: &str) -> Option<Space> {
    Some(match t {
        "srgb" => Srgb,
        "srgb-linear" => SrgbLinear,
        "display-p3" => P3,
        "display-p3-linear" => P3Linear,
        "a98-rgb" => A98,
        "prophoto-rgb" => Prophoto,
        "rec2020" => Rec2020,
        "xyz" | "xyz-d65" => Xyz,
        "xyz-d50" => XyzD50,
        "hsl" => Hsl,
        "hwb" => Hwb,
        "lab" => Lab,
        "lch" => Lch,
        "oklab" => Oklab,
        "oklch" => Oklch,
        _ => return None,
    })
}

// ---- from one space to another

/// What each part is a kind of: a missing one stays missing when the other space has the same.
fn senses(s: Space) -> [char; 3] {
    match s {
        Hsl => ['h', 'c', 'l'],
        Hwb => ['h', '1', '2'],
        Lab | Oklab => ['l', 'a', 'b'],
        Lch | Oklch => ['l', 'c', 'h'],
        _ => ['R', 'G', 'B'],
    }
}
fn rgb_like(s: Space) -> bool {
    matches!(s, Rgb | Srgb | Hsl | Hwb)
}

impl Ink {
    /// The same colour in another space.
    fn to(self, space: Space) -> Ink {
        if space == self.space || (matches!(space, Rgb | Srgb) && matches!(self.space, Rgb | Srgb)) {
            return Ink { space, ..self };
        }
        let v = if rgb_like(space) && rgb_like(self.space) { from_srgb(space, to_srgb(self.space, self.v)) } else { from_xyz(space, to_xyz(self.space, self.v)) };
        let mut c = Ink { space, v, none: [false; 3], a: self.a, old: self.old };
        // Without colour, there is no hue.
        let grey = match space {
            Hsl => c.v[1].abs() <= 0.0010001,
            Hwb => c.v[1] + c.v[2] >= 99.99899,
            Lch => c.v[1] <= 0.0015001,
            Oklch => c.v[1] <= 0.000_004,
            _ => false,
        };
        if grey {
            let (h, s) = if matches!(space, Hsl | Hwb) { (0, 1) } else { (2, 1) };
            c.none[h] = true;
            c.v[h] = 0.0;
            if space != Hwb {
                c.v[s] = 0.0;
            }
        }
        let (mine, its) = (senses(self.space), senses(space));
        let gone = |w: char| mine.iter().position(|m| *m == w).is_some_and(|i| self.none[i]);
        for i in 0..3 {
            let pair = (its[i] == 'c' || its[i] == 'h') && gone('a') && gone('b');
            if gone(its[i]) || pair || self.none == [true; 3] {
                c.none[i] = true;
                c.v[i] = 0.0;
            }
        }
        c
    }

    /// What a screen shows.
    fn shown(&self) -> Color {
        let a = self.a.unwrap_or(0.0) as f32;
        let v = if rgb_like(self.space) { to_srgb(self.space, self.v) } else { times(&XYZ_TO_RGB, to_xyz(self.space, self.v)).map(curved) };
        let c = v.map(|v| v.clamp(0.0, 1.0) as f32);
        [c[0], c[1], c[2], a]
    }

    fn text(&self) -> String {
        let part = |i: usize, unit: &str| if self.none[i] { "none".to_string() } else { format!("{}{unit}", show(self.v[i])) };
        let a = match self.a {
            None => " / none".to_string(),
            Some(a) => slash(a),
        };
        let missing = self.none.contains(&true);
        let name = match self.space {
            Hsl | Hwb if missing || (self.a.is_none() && self.old) => return format!("{}({} {} {}{a})", if self.space == Hsl { "hsl" } else { "hwb" }, part(0, ""), part(1, "%"), part(2, "%")),
            Rgb | Srgb | Hsl | Hwb if !missing => {
                if self.old && self.a.is_some() {
                    return legacy(self.shown());
                }
                let v = to_srgb(self.space, self.v);
                return format!("color(srgb {} {} {}{a})", show(v[0]), show(v[1]), show(v[2]));
            }
            Lab => "lab(",
            Lch => "lch(",
            Oklab => "oklab(",
            Oklch => "oklch(",
            SrgbLinear => "color(srgb-linear ",
            P3 => "color(display-p3 ",
            P3Linear => "color(display-p3-linear ",
            A98 => "color(a98-rgb ",
            Prophoto => "color(prophoto-rgb ",
            Rec2020 => "color(rec2020 ",
            XyzD50 => "color(xyz-d50 ",
            Xyz => "color(xyz-d65 ",
            _ => "color(srgb ",
        };
        format!("{name}{} {} {}{a})", part(0, ""), part(1, ""), part(2, ""))
    }
}

/// `srgb`, `hsl` or `hwb` → the numbers of sRGB.
fn to_srgb(s: Space, v: [f64; 3]) -> [f64; 3] {
    match s {
        Hsl => hsl(v[0], v[1] / 100.0, v[2] / 100.0),
        Hwb => {
            let (w, b) = (v[1] / 100.0, v[2] / 100.0);
            if w + b >= 1.0 { [w / (w + b); 3] } else { hsl(v[0], 1.0, 0.5).map(|v| v * (1.0 - w - b) + w) }
        }
        _ => v,
    }
}
fn from_srgb(s: Space, c: [f64; 3]) -> [f64; 3] {
    if !matches!(s, Hsl | Hwb) {
        return c;
    }
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let (d, l) = (max - min, (max + min) / 2.0);
    let mut h = if d == 0.0 {
        0.0
    } else if max == c[0] {
        (c[1] - c[2]) / d + if c[1] < c[2] { 6.0 } else { 0.0 }
    } else if max == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    } * 60.0;
    if s == Hwb {
        return [h, min * 100.0, (1.0 - max) * 100.0];
    }
    let mut k = if d == 0.0 || l == 0.0 || l == 1.0 { 0.0 } else { (max - l) / l.min(1.0 - l) };
    // Far outside what a screen shows, the other side of the wheel says the same.
    if k < 0.0 {
        h += 180.0;
        k = -k;
    }
    [h - floor(h / 360.0) * 360.0, k * 100.0, l * 100.0]
}

/// → XYZ with the white of D65.
fn to_xyz(s: Space, v: [f64; 3]) -> [f64; 3] {
    let rgb = |v: [f64; 3]| times(&turned(&XYZ_TO_RGB), v);
    match s {
        Rgb | Srgb | Hsl | Hwb => rgb(to_srgb(s, v).map(linear)),
        SrgbLinear => rgb(v),
        P3 => times(&P3_TO_XYZ, v.map(linear)),
        P3Linear => times(&P3_TO_XYZ, v),
        A98 => times(&primaries(&A98_RGB, D65), v.map(|x| signed(x, |x| pow(x, 563.0 / 256.0)))),
        Prophoto => times(&D50_TO_D65, times(&primaries(&PROPHOTO_RGB, D50), v.map(|x| signed(x, |x| if x < 16.0 / 512.0 { x / 16.0 } else { pow(x, 1.8) })))),
        Rec2020 => times(&primaries(&REC2020_RGB, D65), v.map(|x| signed(x, |x| pow(x, 2.4)))),
        Xyz => v,
        XyzD50 => times(&D50_TO_D65, v),
        Lab => from_lab(v),
        Lch => from_lab(flat(v)),
        Oklab => from_oklab(v),
        Oklch => from_oklab(flat(v)),
    }
}
fn from_xyz(s: Space, v: [f64; 3]) -> [f64; 3] {
    match s {
        Rgb | Srgb | Hsl | Hwb => from_srgb(s, times(&XYZ_TO_RGB, v).map(curved)),
        SrgbLinear => times(&XYZ_TO_RGB, v),
        P3 => times(&turned(&P3_TO_XYZ), v).map(curved),
        P3Linear => times(&turned(&P3_TO_XYZ), v),
        A98 => times(&turned(&primaries(&A98_RGB, D65)), v).map(|x| signed(x, |x| pow(x, 256.0 / 563.0))),
        Prophoto => times(&turned(&primaries(&PROPHOTO_RGB, D50)), times(&turned(&D50_TO_D65), v)).map(|x| signed(x, |x| if x < 1.0 / 512.0 { x * 16.0 } else { pow(x, 1.0 / 1.8) })),
        Rec2020 => times(&turned(&primaries(&REC2020_RGB, D65)), v).map(|x| signed(x, |x| pow(x, 1.0 / 2.4))),
        Xyz => v,
        XyzD50 => times(&turned(&D50_TO_D65), v),
        Lab => to_lab(v),
        Lch => polar(to_lab(v)),
        Oklab => to_oklab(v),
        Oklch => polar(to_oklab(v)),
    }
}
fn signed(x: f64, f: impl Fn(f64) -> f64) -> f64 {
    if x < 0.0 { -f(-x) } else { f(x) }
}
/// `lch` → `lab`.
fn flat(v: [f64; 3]) -> [f64; 3] {
    let h = v[2].to_radians();
    [v[0], v[1] * cos(h), v[1] * sin(h)]
}
fn polar(v: [f64; 3]) -> [f64; 3] {
    let h = atan2(v[2], v[1]).to_degrees();
    [v[0], sqrt(v[1] * v[1] + v[2] * v[2]), if h < 0.0 { h + 360.0 } else { h }]
}

// ---- color-mix()

/// `color-mix(in oklch longer hue, a 30%, b, …)` (CSS Color 5, 3).
fn mix(inner: &str, current: Color, deep: u32) -> Option<Ink> {
    let mut l: Vec<&str> = cut(inner, ',').into_iter().map(str::trim).collect();
    let (mut space, mut way) = (Oklab, "shorter");
    if let Some(m) = l.first()?.strip_prefix("in").filter(|m| m.starts_with(|c: char| c.is_ascii_whitespace())) {
        let w: Vec<&str> = m.split_ascii_whitespace().collect();
        space = named(w.first()?)?;
        match w[1..] {
            [] => {}
            [to, "hue"] if matches!(to, "shorter" | "longer" | "increasing" | "decreasing") && matches!(space, Hsl | Hwb | Lch | Oklch) => way = to,
            _ => return None,
        }
        l.remove(0);
    }
    if l.is_empty() || l.len() > 1000 {
        return None;
    }
    let unit = |u: &str| (u == "%").then_some(Val { n: 1.0, k: Kind::Percent });
    let share = |t: &str| -> Option<f64> {
        let math = t.ends_with(')');
        let mut p = Sums { t, i: 0, unit: &unit, word: &|_| None, deep: 0 };
        let v = if math { p.one()? } else { p.plain()? };
        (p.i == t.len() && v.k == Kind::Percent && (math || (0.0..=100.0).contains(&v.n))).then(|| v.n.clamp(0.0, 100.0))
    };
    let mut all: Vec<(Ink, Option<f64>)> = Vec::new();
    for t in l {
        let e = word_end(t);
        let (a, b) = (t[..e].trim(), t[e..].trim());
        let (c, p) = if b.is_empty() {
            (a, None)
        } else if let Some(p) = share(a) {
            (b, Some(p))
        } else {
            (a, Some(share(b)?))
        };
        all.push((read(c, current, deep + 1)?.to(space), p));
    }
    let given: f64 = all.iter().filter_map(|x| x.1).sum();
    let open = all.iter().filter(|x| x.1.is_none()).count();
    let each = if open > 0 { (100.0 - given).max(0.0) / open as f64 } else { 0.0 };
    let total = given + each * open as f64;
    let mut it = all.into_iter().map(|(c, p)| (c, p.unwrap_or(each)));
    let (mut acc, mut sum) = it.next()?;
    for (c, p) in it {
        let k = if sum + p == 0.0 { 0.5 } else { p / (sum + p) };
        acc = between(acc, c, k, way);
        sum += p;
    }
    let less = (total / 100.0).min(1.0);
    acc.old = false;
    if less < 1.0 {
        acc.a = acc.a.map(|a| a * less);
    }
    Some(acc)
}
/// A colour `k` of the way from one to the other, both in the same space ("interpolating with premultiplied alpha").
fn between(mut x: Ink, mut y: Ink, k: f64, way: &str) -> Ink {
    let mut none = [false; 3];
    for i in 0..3 {
        match (x.none[i], y.none[i]) {
            (true, true) => none[i] = true,
            (true, false) => x.v[i] = y.v[i],
            (false, true) => y.v[i] = x.v[i],
            _ => {}
        }
    }
    let a = match (x.a, y.a) {
        (None, None) => None,
        (p, q) => Some((p.or(q).unwrap_or(1.0), q.or(p).unwrap_or(1.0))),
    };
    let (p, q) = a.unwrap_or((1.0, 1.0));
    let alpha = p * (1.0 - k) + q * k;
    let hue = match x.space {
        Hsl | Hwb => 0,
        Lch | Oklch => 2,
        _ => 9,
    };
    let mut v = [0.0; 3];
    for i in 0..3 {
        if i == hue {
            let (mut s, mut e) = (x.v[i], y.v[i]);
            let d = e - s;
            match way {
                "longer" if d > 0.0 && d < 180.0 => s += 360.0,
                "longer" if d > -180.0 && d <= 0.0 => e += 360.0,
                "increasing" if e < s => e += 360.0,
                "decreasing" if s < e => s += 360.0,
                "shorter" if d > 180.0 => s += 360.0,
                "shorter" if d < -180.0 => e += 360.0,
                _ => {}
            }
            let h = s * (1.0 - k) + e * k;
            v[i] = h - floor(h / 360.0) * 360.0;
        } else {
            let m = x.v[i] * p * (1.0 - k) + y.v[i] * q * k;
            v[i] = if alpha == 0.0 { m } else { m / alpha };
        }
    }
    Ink { space: x.space, v, none, a: a.map(|_| alpha), old: false }
}

fn slash(a: f64) -> String {
    if a < 1.0 { format!(" / {}", show(a)) } else { String::new() }
}

fn show(v: f64) -> String {
    let k = 1e5;
    let r = floor(v * k + 0.5) / k;
    if r == 0.0 { "0".to_string() } else { format!("{}", if v.abs() > 1e9 { v } else { r }) }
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
/// The matrix that goes back.
fn turned(m: &Three) -> Three {
    let c = |a: usize, b: usize, i: usize, j: usize| m[a][i] * m[b][j] - m[a][j] * m[b][i];
    let d = m[0][0] * c(1, 2, 1, 2) - m[0][1] * c(1, 2, 0, 2) + m[0][2] * c(1, 2, 0, 1);
    [[c(1, 2, 1, 2) / d, -c(0, 2, 1, 2) / d, c(0, 1, 1, 2) / d], [-c(1, 2, 0, 2) / d, c(0, 2, 0, 2) / d, -c(0, 1, 0, 2) / d], [c(1, 2, 0, 1) / d, -c(0, 2, 0, 1) / d, c(0, 1, 0, 1) / d]]
}
/// The matrix to XYZ of a space given by its three colours and its white (x, y).
fn primaries(p: &[[f64; 2]; 3], white: [f64; 2]) -> Three {
    let xyz = |c: [f64; 2]| [c[0] / c[1], 1.0, (1.0 - c[0] - c[1]) / c[1]];
    let c = p.map(xyz);
    let m: Three = core::array::from_fn(|i| [c[0][i], c[1][i], c[2][i]]);
    let s = times(&turned(&m), xyz(white));
    core::array::from_fn(|i| [m[i][0] * s[0], m[i][1] * s[1], m[i][2] * s[2]])
}
const D65: [f64; 2] = [0.3127, 0.3290];
const D50: [f64; 2] = [0.3457, 0.3585];
const A98_RGB: [[f64; 2]; 3] = [[0.64, 0.33], [0.21, 0.71], [0.15, 0.06]];
const PROPHOTO_RGB: [[f64; 2]; 3] = [[0.734_699, 0.265_301], [0.159_597, 0.840_403], [0.036_598, 0.000_105]];
const REC2020_RGB: [[f64; 2]; 3] = [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]];

fn linear(v: f64) -> f64 {
    signed(v, |a| if a <= 0.04045 { a / 12.92 } else { pow((a + 0.055) / 1.055, 2.4) })
}
fn curved(v: f64) -> f64 {
    signed(v, |v| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * pow(v, 1.0 / 2.4) - 0.055 })
}

// The matrices of CSS Color 4, "Sample code for color conversions".
const XYZ_TO_RGB: Three = [[3.240_969_941_904_522_6, -1.537_383_177_570_094, -0.498_610_760_293_003_4], [-0.969_243_636_280_879_6, 1.875_967_501_507_720_2, 0.041_555_057_407_175_59], [0.055_630_079_696_993_66, -0.203_976_958_888_976_52, 1.056_971_514_242_878_6]];
const P3_TO_XYZ: Three = [[0.486_570_948_648_216_2, 0.265_667_693_169_093_06, 0.198_217_285_234_362_5], [0.228_974_564_069_748_8, 0.691_738_521_836_506_4, 0.079_286_914_093_745], [0.0, 0.045_113_381_858_902_64, 1.043_944_368_900_976]];
const D50_TO_D65: Three = [[0.955_473_452_704_218_2, -0.023_098_536_874_261_423, 0.063_259_308_661_021_7], [-0.028_369_706_963_208_136, 1.009_995_458_005_822_6, 0.021_041_398_966_943_008], [0.012_314_001_688_319_899, -0.020_507_696_433_477_912, 1.330_365_936_608_075_3]];
const LMS_TO_LAB: Three = [[1.0, 0.396_337_777_376_174_9, 0.215_803_757_309_913_6], [1.0, -0.105_561_345_815_658_6, -0.063_854_172_825_813_3], [1.0, -0.089_484_177_529_811_8, -1.291_485_548_019_409_2]];
const LMS_TO_XYZ: Three = [[1.226_879_875_845_924_3, -0.557_814_994_460_217_1, 0.281_391_045_665_964_7], [-0.040_575_745_214_800_8, 1.112_286_803_280_317, -0.071_711_058_065_516_4], [-0.076_372_936_674_660_1, -0.421_493_332_402_243_2, 1.586_924_019_836_781_6]];
const WHITE: [f64; 3] = [0.964_295_676_429_567_7, 1.0, 0.825_104_602_510_460_1];

fn from_lab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let (k, e) = (24389.0 / 27.0, 216.0 / 24389.0);
    let y = (l + 16.0) / 116.0;
    let (x, z) = (a / 500.0 + y, y - b / 200.0);
    let f = |v: f64| if v * v * v > e { v * v * v } else { (116.0 * v - 16.0) / k };
    let yy = if l > k * e { y * y * y } else { l / k };
    times(&D50_TO_D65, [f(x) * WHITE[0], yy, f(z) * WHITE[2]])
}
fn root(v: f64) -> f64 {
    signed(v, |v| if v == 0.0 { 0.0 } else { pow(v, 1.0 / 3.0) })
}
fn to_lab(v: [f64; 3]) -> [f64; 3] {
    let (k, e) = (24389.0 / 27.0, 216.0 / 24389.0);
    let v = times(&turned(&D50_TO_D65), v);
    let f: [f64; 3] = core::array::from_fn(|i| {
        let v = v[i] / WHITE[i];
        if v > e { root(v) } else { (k * v + 16.0) / 116.0 }
    });
    [116.0 * f[1] - 16.0, 500.0 * (f[0] - f[1]), 200.0 * (f[1] - f[2])]
}
fn from_oklab(v: [f64; 3]) -> [f64; 3] {
    times(&LMS_TO_XYZ, times(&LMS_TO_LAB, v).map(|v| v * v * v))
}
fn to_oklab(v: [f64; 3]) -> [f64; 3] {
    times(&turned(&LMS_TO_LAB), times(&turned(&LMS_TO_XYZ), v).map(root))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_back() {
        for (t, c) in [
            ("RED", "rgb(255, 0, 0)"), ("#12345678", "rgba(18, 52, 86, 0.47)"), ("hsl(120deg 100% 25%)", "rgb(0, 128, 0)"), ("rgb(10% 20% 30% / 50%)", "rgba(26, 51, 77, 0.5)"), ("rgb(calc(1 + 2), 4, 5)", "rgb(3, 4, 5)"),
            ("rgb(none 50 0)", "color(srgb none 0.19608 0)"), ("color-mix(in srgb, red, blue 25%)", "color(srgb 0.75 0 0.25)"), ("color-mix(in lch longer hue, lch(100 0 40deg), lch(100 0 60deg))", "lch(100 0 230)"),
            ("rgb(from rebeccapurple r calc(g * 2) 10)", "color(srgb 0.4 0.4 0.03922)"), ("hsl(from hsl(none 50% 50%) h s l)", "hsl(none 50% 50%)"), ("light-dark(red, blue)", "rgb(255, 0, 0)"), ("contrast-color(white)", "rgb(0, 0, 0)"),
            ("alpha(from red / 0.5)", "color(srgb 1 0 0 / 0.5)"), ("oklab(from color-mix(in oklab, oklab(0.1 0.2 none), oklab(0.5 0.6 0.7)) l a b)", "oklab(0.3 0.4 0.7)"), ("lch(from hwb(0 25% 100%) l c h)", "lch(21.24673 0 none)"),
        ] {
            assert_eq!(computed(t).as_deref(), Some(c), "{t}");
        }
        for t in ["rgb(1, 2 3)", "rgb(1 2)", "rgb(none, 1, 2)", "hsl(1 2 3 4)", "lab(0% 0 0 1)", "color-mix(in hsl foo, red, blue)", "color-mix(in srgb, red 150%, blue)", "rgb(from red h g b)", "color(srgb 0 0deg 0)", "rgb(1 2 3", "alpha(red / 1)", "a98-rgb(1 1 1)"] {
            assert_eq!(computed(t).is_some(), t == "rgb(1 2 3", "{t}");
        }
        // There and back.
        for s in [Hsl, Hwb, Lab, Lch, Oklab, Oklch, SrgbLinear, P3, P3Linear, A98, Prophoto, Rec2020, XyzD50, Xyz] {
            let c = old([0.2, 0.4, 0.7], 1.0).to(s).to(Rgb);
            assert!(c.v.iter().zip([0.2, 0.4, 0.7]).all(|(a, b)| (a - b).abs() < 1e-5), "{s:?} {:?}", c.v);
        }
        let deep = format!("{}red{}", "color-mix(in srgb, ".repeat(5000), ")".repeat(5000));
        assert_eq!(computed(&deep), None);
    }

    #[test]
    fn oklab_for_mixing() {
        let near = |t: &str, want: [f64; 4], old: bool| {
            let (v, o) = oklab(t, [0.0, 0.0, 0.0, 1.0]).unwrap();
            assert!(v.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3) && o == old, "{t} {v:?} {o}");
        };
        near("color-mix(in srgb, white 50%, currentcolor)", [0.5981, 0.0, 0.0, 1.0], false);
        near("rgb(0, 255, 0)", [0.8664, -0.2339, 0.1795, 1.0], true);
        near("rgba(255, 255, 255, 0.75)", [1.0, 0.0, 0.0, 0.75], true);
        near("CurrentColor", [0.0, 0.0, 0.0, 1.0], true);
        near("oklch(0.5 0.1 none)", [0.5, 0.1, 0.0, 1.0], false);
        assert_eq!(oklab("rgb(1 2 3", [0.0; 4]).map(|v| v.1), Some(true));
        assert!(oklab("nu", [0.0; 4]).is_none());
    }
}
