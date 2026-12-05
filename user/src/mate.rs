//! The calculator's mathematics (P6-TUF-17, coada #15 of the TUF lab = O2): elementary functions without a maths
//! library (the programs have no libm), an expression reader and unit conversions.
//! - sqrt: the processor's own instruction (SSE2 `sqrtsd`).
//! - exp: x = k ln2 + r, |r| <= ln2 / 2, a Taylor series for e^r, then 2^k put into the exponent bits.
//! - ln: x = m 2^k with m in [sqrt(1/2), sqrt(2)), ln m = 2 atanh((m - 1) / (m + 1)) as a series.
//! - sin / cos: reduced to [-pi/4, pi/4] and a quadrant, then Taylor series; tan = sin / cos.
//! - atan: atan(x) = pi/2 - atan(1/x) for |x| > 1, halved twice with atan(x) = 2 atan(x / (1 + sqrt(1 + x^2))), series.
//! - pow: whole exponents by repeated squaring (negative bases too), others as exp(b ln a).
//! Expressions: + - * / ^ (right to left), unary minus, postfix ! and %, parentheses, `mod`, implicit multiplication
//! (2pi, 3(4+1)), functions sin cos tan asin acos atan sqrt ln log log2 exp abs round floor ceil, constants pi e ans.
//! Conversions: "<expression> <unit> in <unit>" (also "to"), units of length, area, volume, mass, temperature, speed,
//! time and data. Methods: the textbook ones (series, range reduction); no code from any maths library.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const PI: f64 = core::f64::consts::PI;
const LN2: f64 = core::f64::consts::LN_2;
const LN10: f64 = core::f64::consts::LN_10;

pub fn sqrt(x: f64) -> f64 {
    if x < 0.0 {
        return f64::NAN;
    }
    // SAFETY: SSE2 is part of x86_64; the intrinsics only work on registers.
    unsafe {
        use core::arch::x86_64::{_mm_cvtsd_f64, _mm_set_sd, _mm_sqrt_sd};
        let v = _mm_set_sd(x);
        _mm_cvtsd_f64(_mm_sqrt_sd(v, v))
    }
}

pub fn floor(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 4.503_599_627_370_496e15 {
        return x; // already whole
    }
    let t = x as i64 as f64;
    if t > x { t - 1.0 } else { t }
}

pub fn ceil(x: f64) -> f64 {
    -floor(-x)
}

pub fn round(x: f64) -> f64 {
    if x < 0.0 { -floor(-x + 0.5) } else { floor(x + 0.5) }
}

/// 2^k for whole k (by the exponent bits; gives 0 or infinity outside the range).
fn pow2(k: i64) -> f64 {
    if k > 1023 {
        f64::INFINITY
    } else if k < -1074 {
        0.0
    } else if k < -1022 {
        f64::from_bits(1u64 << (k + 1074))
    } else {
        f64::from_bits(((k + 1023) as u64) << 52)
    }
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.8 {
        return f64::INFINITY;
    }
    if x < -745.2 {
        return 0.0;
    }
    let k = round(x / LN2);
    let r = x - k * LN2;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..30 {
        term *= r / n as f64;
        sum += term;
        if term.abs() < 1e-18 * sum.abs() {
            break;
        }
    }
    // Two steps so a k near the ends of the range does not overflow 2^k on its own.
    let half = (k / 2.0) as i64;
    sum * pow2(half) * pow2(k as i64 - half)
}

pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let mut bits = x.to_bits();
    let mut k: i64 = ((bits >> 52) & 0x7FF) as i64;
    if k == 0 {
        // a subnormal: scale it up first
        let y = x * pow2(54);
        bits = y.to_bits();
        k = ((bits >> 52) & 0x7FF) as i64 - 54;
    }
    k -= 1023;
    let mut m = f64::from_bits((bits & !(0x7FFu64 << 52)) | (1023u64 << 52)); // in [1, 2)
    if m > core::f64::consts::SQRT_2 {
        m /= 2.0;
        k += 1;
    }
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let (mut term, mut sum) = (s, s);
    let mut n = 3.0;
    loop {
        term *= s2;
        let add = term / n;
        sum += add;
        if add.abs() < 1e-18 {
            break;
        }
        n += 2.0;
    }
    2.0 * sum + k as f64 * LN2
}

/// sin and cos of x in [-pi/4, pi/4].
fn sin_small(x: f64) -> f64 {
    let x2 = x * x;
    let (mut term, mut sum) = (x, x);
    for n in 1..14 {
        term *= -x2 / ((2 * n) as f64 * (2 * n + 1) as f64);
        sum += term;
    }
    sum
}

fn cos_small(x: f64) -> f64 {
    let x2 = x * x;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..14 {
        term *= -x2 / ((2 * n - 1) as f64 * (2 * n) as f64);
        sum += term;
    }
    sum
}

/// (quadrant 0..3, reduced angle in [-pi/4, pi/4]).
fn reduce(x: f64) -> (i64, f64) {
    let q = round(x / (PI / 2.0));
    // pi/2 in two parts, so the reduction keeps its precision for large arguments.
    const P1: f64 = 1.570_796_326_794_896_558;
    const P2: f64 = 6.123_233_995_736_766e-17;
    let r = (x - q * P1) - q * P2;
    ((q as i64).rem_euclid(4), r)
}

pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (q, r) = reduce(x);
    match q {
        0 => sin_small(r),
        1 => cos_small(r),
        2 => -sin_small(r),
        _ => -cos_small(r),
    }
}

pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (q, r) = reduce(x);
    match q {
        0 => cos_small(r),
        1 => -sin_small(r),
        2 => -cos_small(r),
        _ => sin_small(r),
    }
}

pub fn tan(x: f64) -> f64 {
    sin(x) / cos(x)
}

pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < 0.0 {
        return -atan(-x);
    }
    if x > 1.0 {
        return PI / 2.0 - atan(1.0 / x);
    }
    // Two halvings bring x under tan(pi/16) ~ 0.2, where the series is quick.
    let mut y = x;
    let mut scale = 1.0;
    for _ in 0..2 {
        y /= 1.0 + sqrt(1.0 + y * y);
        scale *= 2.0;
    }
    let y2 = y * y;
    let (mut term, mut sum) = (y, y);
    let mut n = 3.0;
    loop {
        term *= -y2;
        let add = term / n;
        sum += add;
        if add.abs() < 1e-19 {
            break;
        }
        n += 2.0;
    }
    scale * sum
}

pub fn asin(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    if x == 1.0 || x == -1.0 {
        return x * PI / 2.0;
    }
    atan(x / sqrt(1.0 - x * x))
}

pub fn acos(x: f64) -> f64 {
    PI / 2.0 - asin(x)
}

pub fn pow(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return 1.0;
    }
    if b == floor(b) && b.abs() < 1e15 {
        let mut n = b.abs() as u64;
        let (mut base, mut out) = (a, 1.0);
        while n > 0 {
            if n & 1 == 1 {
                out *= base;
            }
            base *= base;
            n >>= 1;
        }
        return if b < 0.0 { 1.0 / out } else { out };
    }
    if a < 0.0 {
        return f64::NAN;
    }
    if a == 0.0 {
        return if b > 0.0 { 0.0 } else { f64::INFINITY };
    }
    exp(b * ln(a))
}

// ---- expressions ----

#[derive(Clone, Copy, PartialEq)]
pub enum Angle {
    Degrees,
    Radians,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}

fn tokens(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            // An exponent only when a digit follows "e" (or "e+" / "e-"): "2e" is 2 times e.
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let mut j = i + 1;
                if j < c.len() && (c[j] == '+' || c[j] == '-') {
                    j += 1;
                }
                if j < c.len() && c[j].is_ascii_digit() {
                    i = j;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let text: String = c[start..i].iter().collect();
            out.push(Tok::Num(text.parse::<f64>().map_err(|_| format!("numar gresit: {}", text))?));
        } else if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Name(c[start..i].iter().collect::<String>().to_lowercase()));
        } else if "+-*/^()!%,".contains(ch) {
            out.push(Tok::Op(ch));
            i += 1;
        } else if ch == '×' {
            out.push(Tok::Op('*'));
            i += 1;
        } else if ch == '÷' {
            out.push(Tok::Op('/'));
            i += 1;
        } else {
            return Err(format!("semn necunoscut: {}", ch));
        }
    }
    Ok(out)
}

struct Reader<'a> {
    t: &'a [Tok],
    pos: usize,
    angle: Angle,
    ans: f64,
}

const FUNCTIONS: [&str; 15] = ["sin", "cos", "tan", "asin", "acos", "atan", "sqrt", "ln", "log", "log2", "exp", "abs", "round", "floor", "ceil"];

impl Reader<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.pos)
    }

    fn op(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Op(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        loop {
            if self.op('+') {
                v += self.term()?;
            } else if self.op('-') {
                v -= self.term()?;
            } else {
                return Ok(v);
            }
        }
    }

    /// Whether the next token starts a factor (for implicit multiplication: 2pi, 3(4), 2 sqrt(9)).
    fn starts_factor(&self) -> bool {
        match self.peek() {
            Some(Tok::Num(_)) | Some(Tok::Op('(')) => true,
            Some(Tok::Name(n)) => n != "mod" && n != "in" && n != "to",
            _ => false,
        }
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.op('*') {
                v *= self.unary()?;
            } else if self.op('/') {
                let d = self.unary()?;
                if d == 0.0 {
                    return Err(String::from("impartire la zero"));
                }
                v /= d;
            } else if self.peek() == Some(&Tok::Name(String::from("mod"))) {
                self.pos += 1;
                let d = self.unary()?;
                if d == 0.0 {
                    return Err(String::from("mod 0"));
                }
                v -= d * floor(v / d);
            } else if self.starts_factor() {
                v *= self.power()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, String> {
        if self.op('-') {
            Ok(-self.unary()?)
        } else if self.op('+') {
            self.unary()
        } else {
            self.power()
        }
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.postfix()?;
        if self.op('^') {
            let e = self.unary()?; // right to left: 2^3^2 = 2^9
            return Ok(pow(base, e));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<f64, String> {
        let mut v = self.primary()?;
        loop {
            if self.op('!') {
                if v < 0.0 || v != floor(v) || v > 170.0 {
                    return Err(String::from("! doar pentru numere intregi intre 0 si 170"));
                }
                v = (1..=v as u64).fold(1.0, |a, k| a * k as f64);
            } else if self.op('%') {
                v /= 100.0;
            } else {
                return Ok(v);
            }
        }
    }

    fn primary(&mut self) -> Result<f64, String> {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.pos += 1;
                Ok(n)
            }
            Some(Tok::Op('(')) => {
                self.pos += 1;
                let v = self.expr()?;
                if !self.op(')') {
                    return Err(String::from("lipseste )"));
                }
                Ok(v)
            }
            Some(Tok::Name(name)) => {
                self.pos += 1;
                match name.as_str() {
                    "pi" => return Ok(PI),
                    "e" => return Ok(core::f64::consts::E),
                    "ans" => return Ok(self.ans),
                    _ => {}
                }
                if !FUNCTIONS.contains(&name.as_str()) {
                    return Err(format!("nu stiu ce e \"{}\"", name));
                }
                // A function takes a parenthesis, or the next signed factor (sin 30, sqrt 2, floor -2.5).
                let x = if self.peek() == Some(&Tok::Op('(')) { self.primary()? } else { self.unary()? };
                let (to_rad, from_rad) = match self.angle {
                    Angle::Degrees => (PI / 180.0, 180.0 / PI),
                    Angle::Radians => (1.0, 1.0),
                };
                let v = match name.as_str() {
                    "sin" => sin(x * to_rad),
                    "cos" => cos(x * to_rad),
                    "tan" => tan(x * to_rad),
                    "asin" => asin(x) * from_rad,
                    "acos" => acos(x) * from_rad,
                    "atan" => atan(x) * from_rad,
                    "sqrt" => sqrt(x),
                    "ln" => ln(x),
                    "log" => ln(x) / LN10,
                    "log2" => ln(x) / LN2,
                    "exp" => exp(x),
                    "abs" => x.abs(),
                    "round" => round(x),
                    "floor" => floor(x),
                    _ => ceil(x),
                };
                // Values that are 0 up to rounding (sin 180 in degrees) are shown as 0.
                Ok(if v.abs() < 1e-15 && matches!(name.as_str(), "sin" | "cos" | "tan") { 0.0 } else { v })
            }
            Some(Tok::Op(c)) => Err(format!("nu ma asteptam la {}", c)),
            None => Err(String::from("expresia s-a terminat prea devreme")),
        }
    }
}

/// The value of an expression.
pub fn eval(s: &str, angle: Angle, ans: f64) -> Result<f64, String> {
    let t = tokens(s)?;
    if t.is_empty() {
        return Err(String::from("nimic de calculat"));
    }
    let mut r = Reader { t: &t, pos: 0, angle, ans };
    let v = r.expr()?;
    if r.pos != t.len() {
        return Err(String::from("ceva in plus la sfarsit"));
    }
    if v.is_nan() {
        return Err(String::from("rezultat nedefinit (in afara domeniului)"));
    }
    Ok(v)
}

// ---- units ----

/// (names, kind, factor to the base unit, offset): value_in_base = value * factor + offset.
const UNITS: [(&[&str], &str, f64, f64); 34] = [
    (&["mm"], "lungime", 0.001, 0.0),
    (&["cm"], "lungime", 0.01, 0.0),
    (&["m", "metri", "metru"], "lungime", 1.0, 0.0),
    (&["km"], "lungime", 1000.0, 0.0),
    (&["in", "inch", "toli", "tol"], "lungime", 0.0254, 0.0),
    (&["ft", "picioare"], "lungime", 0.3048, 0.0),
    (&["yd"], "lungime", 0.9144, 0.0),
    (&["mi", "mile", "mila"], "lungime", 1609.344, 0.0),
    (&["m2", "mp"], "suprafata", 1.0, 0.0),
    (&["km2"], "suprafata", 1e6, 0.0),
    (&["ha", "hectare"], "suprafata", 1e4, 0.0),
    (&["acri", "acre"], "suprafata", 4046.856_422_4, 0.0),
    (&["ml"], "volum", 0.001, 0.0),
    (&["l", "litri", "litru"], "volum", 1.0, 0.0),
    (&["m3"], "volum", 1000.0, 0.0),
    (&["gal", "galoane"], "volum", 3.785_411_784, 0.0),
    (&["g", "grame"], "masa", 0.001, 0.0),
    (&["kg"], "masa", 1.0, 0.0),
    (&["t", "tone"], "masa", 1000.0, 0.0),
    (&["lb", "livre"], "masa", 0.453_592_37, 0.0),
    (&["oz", "uncii"], "masa", 0.028_349_523_125, 0.0),
    (&["c", "celsius"], "temperatura", 1.0, 273.15),
    (&["f", "fahrenheit"], "temperatura", 5.0 / 9.0, 273.15 - 32.0 * 5.0 / 9.0),
    (&["k", "kelvin"], "temperatura", 1.0, 0.0),
    (&["kmh", "km/h"], "viteza", 1.0 / 3.6, 0.0),
    (&["ms", "m/s"], "viteza", 1.0, 0.0),
    (&["mph"], "viteza", 0.447_04, 0.0),
    (&["s", "sec", "secunde"], "timp", 1.0, 0.0),
    (&["min", "minute"], "timp", 60.0, 0.0),
    (&["h", "ore", "ora"], "timp", 3600.0, 0.0),
    (&["zile", "zi"], "timp", 86400.0, 0.0),
    (&["b", "octeti"], "date", 1.0, 0.0),
    (&["kb"], "date", 1000.0, 0.0),
    (&["kib"], "date", 1024.0, 0.0),
];

/// (kind, factor, offset) of a unit name (lower case).
fn unit(name: &str) -> Option<(&'static str, f64, f64)> {
    // The data units in MB / MiB and GB / GiB (here, so the table stays short).
    match name {
        "mb" => return Some(("date", 1e6, 0.0)),
        "mib" => return Some(("date", 1_048_576.0, 0.0)),
        "gb" => return Some(("date", 1e9, 0.0)),
        "gib" => return Some(("date", 1_073_741_824.0, 0.0)),
        _ => {}
    }
    UNITS.iter().find(|u| u.0.contains(&name)).map(|u| (u.1, u.2, u.3))
}

/// "<expression> <unit> in|to <unit>": Some((value, kind)) when the text is a conversion.
pub fn convert(s: &str, angle: Angle, ans: f64) -> Option<Result<(f64, String), String>> {
    let lower = s.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let at = words.iter().rposition(|w| *w == "in" || *w == "to" || *w == "->")?;
    if at < 2 || at + 2 != words.len() {
        return None;
    }
    let (from, to) = (words[at - 1], words[at + 1]);
    let (Some(a), Some(b)) = (unit(from), unit(to)) else {
        return Some(Err(format!("unitate necunoscuta: {}", if unit(from).is_none() { from } else { to })));
    };
    if a.0 != b.0 {
        return Some(Err(format!("nu se poate: {} e {}, {} e {}", from, a.0, to, b.0)));
    }
    let expr = words[..at - 1].join(" ");
    Some(eval(&expr, angle, ans).map(|v| ((v * a.1 + a.2 - b.2) / b.1, String::from(to))))
}

/// A result as people write it: at most 12 significant digits, no trailing zeros, scientific outside 1e-6..1e15.
pub fn show(v: f64) -> String {
    if v.is_infinite() {
        return String::from(if v > 0.0 { "infinit" } else { "-infinit" });
    }
    if v == 0.0 {
        return String::from("0");
    }
    let a = v.abs();
    if (1e-6..1e15).contains(&a) {
        let digits = floor(ln(a) / LN10 + 1e-12) as i64; // 10^digits <= a
        let decimals = (11 - digits).clamp(0, 17) as usize;
        let mut s = format!("{:.*}", decimals, v);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        if s == "-0" { String::from("0") } else { s }
    } else {
        let s = format!("{:.11e}", v);
        match s.split_once('e') {
            Some((m, e)) => {
                let m = m.trim_end_matches('0').trim_end_matches('.');
                format!("{}e{}", m, e)
            }
            None => s,
        }
    }
}
