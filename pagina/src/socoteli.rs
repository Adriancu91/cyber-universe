//! Numbers with units and the calculations of CSS (Values and Units 4, 10), worked out to one number. Who asks says which
//! units there are and what the words mean; used for colours (culoare.rs) and for media queries (medii.rs).

use alloc::vec::Vec;
use cyber_js::numbers::{acos, atan2, ceil, cos, exp, floor, pow, sin, sqrt};

/// What a number measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Number,
    Percent,
    Length,
    Angle,
    Density,
    /// (Seconds: only container queries ask.)
    Time,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Val {
    pub n: f64,
    pub k: Kind,
}

pub(crate) struct Sums<'a> {
    pub t: &'a str,
    pub i: usize,
    /// How many of the first unit of its kind a unit is ("" = none); in small letters.
    pub unit: &'a dyn Fn(&str) -> Option<Val>,
    /// What a word means in a calculation.
    pub word: &'a dyn Fn(&str) -> Option<f64>,
    pub deep: u32,
}

/// Calculations one inside the other: more is wrong (and the host's stack stays small).
const DEEPEST: u32 = 50;

/// The natural logarithm (by halving to [1, 2) and the series of atanh).
fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return x;
    }
    let (mut m, mut k) = (x, 0.0);
    while m >= 1.5 {
        m *= 0.5;
        k += 1.0;
    }
    while m < 0.75 {
        m *= 2.0;
        k -= 1.0;
    }
    let s = (m - 1.0) / (m + 1.0);
    let (mut sum, mut p, mut d) = (0.0, s, 1.0);
    while d < 60.0 {
        sum += p / d;
        p *= s * s;
        d += 2.0;
    }
    2.0 * sum + k * core::f64::consts::LN_2
}

impl Sums<'_> {
    pub fn space(&mut self) -> bool {
        let was = self.i;
        while self.t[self.i..].starts_with(|c: char| c.is_ascii_whitespace()) {
            self.i += 1;
        }
        self.i > was
    }
    pub fn eat(&mut self, c: char) -> bool {
        let yes = self.t[self.i..].starts_with(c);
        if yes {
            self.i += c.len_utf8();
        }
        yes
    }
    /// A number with its unit.
    pub fn plain(&mut self) -> Option<Val> {
        let b = self.t.as_bytes();
        let start = self.i;
        let mut i = start;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let digits = |i: &mut usize| {
            let was = *i;
            while b.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
            *i > was
        };
        let whole = digits(&mut i);
        let mut part = false;
        if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            part = digits(&mut i);
        }
        if !whole && !part {
            return None;
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if digits(&mut j) {
                i = j;
            }
        }
        let n: f64 = self.t[start..i].parse().ok()?;
        let u = i;
        if b.get(i) == Some(&b'%') {
            i += 1;
        } else {
            while b.get(i).is_some_and(u8::is_ascii_alphabetic) {
                i += 1;
            }
        }
        self.i = i;
        if u == i {
            return Some(Val { n, k: Kind::Number });
        }
        let one = (self.unit)(&self.t[u..i].to_ascii_lowercase())?;
        Some(Val { n: n * one.n, k: one.k })
    }
    /// The name at this place.
    pub fn name(&self) -> &str {
        let t = &self.t[self.i..];
        &t[..t.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c as u32 >= 0x80)).unwrap_or(t.len())]
    }
    /// A number, a word, a function or a sum in brackets.
    pub fn one(&mut self) -> Option<Val> {
        self.space();
        let name = self.name();
        let starts = name.trim_start_matches('-').starts_with(|c: char| c.is_ascii_alphabetic());
        if !starts && !self.t[self.i..].starts_with('(') {
            return self.plain();
        }
        let (f, len) = (name.to_ascii_lowercase(), name.len());
        if !self.t[self.i + len..].starts_with('(') {
            let n = match f.as_str() {
                "pi" => core::f64::consts::PI,
                "e" => core::f64::consts::E,
                "infinity" => f64::INFINITY,
                "-infinity" => f64::NEG_INFINITY,
                "nan" => f64::NAN,
                w => (self.word)(w)?,
            };
            self.i += len;
            return Some(Val { n, k: Kind::Number });
        }
        self.i += len + 1;
        self.deep += 1;
        if self.deep > DEEPEST {
            return None;
        }
        let mut way = alloc::string::String::new();
        if f == "round" {
            self.space();
            let w = self.name().to_ascii_lowercase();
            if matches!(w.as_str(), "nearest" | "up" | "down" | "to-zero") {
                self.i += w.len();
                self.space();
                if !self.eat(',') {
                    return None;
                }
                way = w;
            }
        }
        let mut l: Vec<Option<Val>> = Vec::new();
        loop {
            self.space();
            if f == "clamp" && l.len() != 1 && self.name().eq_ignore_ascii_case("none") {
                self.i += 4;
                l.push(None);
            } else {
                l.push(Some(self.sum()?));
            }
            self.space();
            if !self.eat(',') {
                break;
            }
        }
        if !self.eat(')') {
            return None;
        }
        self.deep -= 1;
        call(&f, &way, &l)
    }
    fn product(&mut self) -> Option<Val> {
        let mut a = self.one()?;
        loop {
            let was = self.i;
            self.space();
            let times = self.eat('*');
            if !times && !self.eat('/') {
                self.i = was;
                return Some(a);
            }
            let b = self.one()?;
            a = match (times, a.k, b.k) {
                (true, _, Kind::Number) => Val { n: a.n * b.n, k: a.k },
                (true, Kind::Number, _) => Val { n: a.n * b.n, k: b.k },
                (false, _, Kind::Number) => Val { n: a.n / b.n, k: a.k },
                (false, x, y) if x == y => Val { n: a.n / b.n, k: Kind::Number },
                _ => return None,
            };
        }
    }
    pub fn sum(&mut self) -> Option<Val> {
        let mut a = self.product()?;
        loop {
            let was = self.i;
            let gap = self.space();
            let plus = self.eat('+');
            if !plus && !self.eat('-') {
                self.i = was;
                return Some(a);
            }
            if !gap || !self.space() {
                return None;
            }
            let b = self.product()?;
            if a.k != b.k {
                return None;
            }
            a.n = if plus { a.n + b.n } else { a.n - b.n };
        }
    }
}

fn call(f: &str, way: &str, l: &[Option<Val>]) -> Option<Val> {
    if f == "clamp" {
        let [low, Some(v), high] = l else { return None };
        if low.is_some_and(|x| x.k != v.k) || high.is_some_and(|x| x.k != v.k) {
            return None;
        }
        let n = high.map_or(v.n, |h| if h.n < v.n { h.n } else { v.n });
        return Some(Val { n: low.map_or(n, |x| if x.n > n { x.n } else { n }), k: v.k });
    }
    let l: Option<Vec<Val>> = l.iter().copied().collect();
    let l = l?;
    let (a, same) = (*l.first()?, l.iter().all(|v| v.k == l[0].k));
    let number = |n: f64| Some(Val { n, k: Kind::Number });
    let angle = |n: f64| Some(Val { n: n.to_degrees(), k: Kind::Angle });
    let like = |n: f64| Some(Val { n, k: a.k });
    let plain = same && a.k == Kind::Number;
    let turn = if a.k == Kind::Angle { a.n.to_radians() } else { a.n };
    let turns = l.len() == 1 && (plain || a.k == Kind::Angle);
    match (f, l.len()) {
        ("" | "calc" | "-webkit-calc" | "-moz-calc", 1) => Some(a),
        ("min", _) if same => like(l.iter().map(|v| v.n).reduce(|x, y| if y < x || y.is_nan() { y } else { x })?),
        ("max", _) if same => like(l.iter().map(|v| v.n).reduce(|x, y| if y > x || y.is_nan() { y } else { x })?),
        ("abs", 1) => like(a.n.abs()),
        ("sign", 1) => number(if a.n > 0.0 { 1.0 } else if a.n < 0.0 { -1.0 } else { a.n }),
        ("sin", 1) if turns => number(sin(turn)),
        ("cos", 1) if turns => number(cos(turn)),
        ("tan", 1) if turns => number(sin(turn) / cos(turn)),
        ("acos", 1) if plain => angle(acos(a.n)),
        ("asin", 1) if plain => angle(core::f64::consts::FRAC_PI_2 - acos(a.n)),
        ("atan", 1) if plain => angle(atan2(a.n, 1.0)),
        ("atan2", 2) if same => angle(atan2(a.n, l[1].n)),
        ("sqrt", 1) if plain => number(sqrt(a.n)),
        ("exp", 1) if plain => number(exp(a.n)),
        ("pow", 2) if plain => number(pow(a.n, l[1].n)),
        ("log", 1) if plain => number(ln(a.n)),
        ("log", 2) if plain => number(ln(a.n) / ln(l[1].n)),
        ("hypot", _) if same => like(sqrt(l.iter().map(|v| v.n * v.n).sum())),
        ("mod", 2) if same => like(a.n - l[1].n * floor(a.n / l[1].n)),
        ("rem", 2) if same => like(a.n % l[1].n),
        ("progress", 3) if same => {
            let (from, to) = (l[1].n, l[2].n);
            number(if from == to { 0.0 } else { ((a.n - from) / (to - from)).clamp(0.0, 1.0) })
        }
        ("round", 1 | 2) if same && (l.len() == 2 || plain) => {
            let s = l.get(1).map_or(1.0, |v| v.n.abs());
            let (low, high) = (floor(a.n / s) * s, ceil(a.n / s) * s);
            like(match way {
                _ if s == 0.0 => f64::NAN,
                "up" => high,
                "down" => low,
                "to-zero" => if a.n < 0.0 { high } else { low },
                _ => if a.n - low < high - a.n { low } else { high },
            })
        }
        _ => None,
    }
}
