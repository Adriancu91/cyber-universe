//! Math functions on lengths and numbers (CSS Values 4 §10): `calc()`, `min()`, `max()`, `clamp()`, with
//! `+ - * /` and parentheses. A length expression is kept as a linear combination of units (pixels, em, rem,
//! viewport units, percentage); `min()` / `max()` / `clamp()` stay as nodes. When the style is computed, every
//! unit but the percentage becomes pixels; what is left is a small expression of `px + %` terms that layout
//! resolves once it knows what the percentage refers to.

use super::parser::Cv;
use super::tokenizer::Token;
use super::values::{LenCx, Unit, unit_of};
use alloc::{boxed::Box, vec::Vec};

const N: usize = 11;
const PCT: usize = 10;

/// A linear combination of units: px, em, rem, ex, ch, vw, vh, vmin, vmax, lh, %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lin(pub [f32; N]);

fn slot(u: Unit) -> (usize, f32) {
    match u {
        Unit::Px => (0, 1.0),
        Unit::Pt => (0, 96.0 / 72.0),
        Unit::Pc => (0, 16.0),
        Unit::In => (0, 96.0),
        Unit::Cm => (0, 96.0 / 2.54),
        Unit::Mm => (0, 96.0 / 25.4),
        Unit::Q => (0, 96.0 / 101.6),
        Unit::Em => (1, 1.0),
        Unit::Rem => (2, 1.0),
        Unit::Ex => (3, 1.0),
        Unit::Ch => (4, 1.0),
        Unit::Vw => (5, 1.0),
        Unit::Vh => (6, 1.0),
        Unit::Vmin => (7, 1.0),
        Unit::Vmax => (8, 1.0),
        Unit::Lh => (9, 1.0),
        Unit::Percent => (PCT, 1.0),
        Unit::Calc => (0, 0.0),
    }
}

const SLOT_UNITS: [Unit; N] =
    [Unit::Px, Unit::Em, Unit::Rem, Unit::Ex, Unit::Ch, Unit::Vw, Unit::Vh, Unit::Vmin, Unit::Vmax, Unit::Lh, Unit::Percent];

impl Lin {
    fn unit(v: f32, u: Unit) -> Lin {
        let mut a = [0.0; N];
        let (i, f) = slot(u);
        a[i] = v * f;
        Lin(a)
    }
    /// Pixels and the percentage left.
    fn eval(&self, cx: &LenCx) -> (f32, f32) {
        let a = &self.0;
        let vmin = if cx.vw < cx.vh { cx.vw } else { cx.vh };
        let vmax = if cx.vw > cx.vh { cx.vw } else { cx.vh };
        let px = a[0]
            + a[1] * cx.font_size
            + a[2] * cx.root_font_size
            + (a[3] + a[4]) * cx.font_size * 0.5
            + a[5] * cx.vw / 100.0
            + a[6] * cx.vh / 100.0
            + a[7] * vmin / 100.0
            + a[8] * vmax / 100.0
            + a[9] * cx.lh;
        (px, a[PCT])
    }
    /// The single unit this is, if only one is used.
    pub fn single(&self) -> Option<(f32, Unit)> {
        let used: Vec<usize> = (0..N).filter(|&i| self.0[i] != 0.0).collect();
        match used.as_slice() {
            [] => Some((0.0, Unit::Px)),
            [i] => Some((self.0[*i], SLOT_UNITS[*i])),
            _ => None,
        }
    }
}

/// A length expression as specified.
#[derive(Clone, Debug, PartialEq)]
pub enum Calc {
    Lin(Lin),
    Sum(Vec<Calc>),
    Scale(Box<Calc>, f32),
    Min(Vec<Calc>),
    Max(Vec<Calc>),
    Clamp(Box<[Calc; 3]>),
}

/// One term of the computed form: pixels plus a percentage.
pub type Term = (f32, f32);

/// The computed form layout resolves (Copy, small): a sum, or min / max of up to 3 terms, or clamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalcLp {
    /// 0 = one term, 1 = min, 2 = max, 3 = clamp(t0, t1, t2).
    pub op: u8,
    pub n: u8,
    pub t: [Term; 3],
}

fn term_at(t: Term, base: f32) -> f32 {
    t.0 + base * t.1 / 100.0
}

impl CalcLp {
    pub fn resolve(&self, base: f32) -> f32 {
        let v = |i: usize| term_at(self.t[i], base);
        match self.op {
            0 => v(0),
            1 => (1..self.n as usize).fold(v(0), |a, i| a.min(v(i))),
            2 => (1..self.n as usize).fold(v(0), |a, i| a.max(v(i))),
            _ => v(0).max(v(1).min(v(2))),
        }
    }
}

/// The computed tree: terms, and the functions whose arguments still need the percentage base.
enum Ct {
    T(Term),
    Min(Vec<Ct>),
    Max(Vec<Ct>),
    Clamp(Box<[Ct; 3]>),
}

fn fold_px(v: &[Ct]) -> Option<Vec<f32>> {
    v.iter().map(|c| if let Ct::T((p, q)) = c { (*q == 0.0).then_some(*p) } else { None }).collect()
}

impl Calc {
    fn ct(&self, cx: &LenCx) -> Option<Ct> {
        Some(match self {
            Calc::Lin(l) => Ct::T(l.eval(cx)),
            Calc::Sum(v) => {
                let mut acc = (0.0, 0.0);
                for c in v {
                    match c.ct(cx)? {
                        Ct::T((p, q)) => {
                            acc.0 += p;
                            acc.1 += q;
                        }
                        // A function that still needs the percentage, inside a sum: not kept (rare).
                        _ => return None,
                    }
                }
                Ct::T(acc)
            }
            Calc::Scale(c, f) => match c.ct(cx)? {
                Ct::T((p, q)) => Ct::T((p * f, q * f)),
                _ => return None,
            },
            Calc::Min(v) | Calc::Max(v) => {
                let args: Vec<Ct> = v.iter().map(|c| c.ct(cx)).collect::<Option<_>>()?;
                let min = matches!(self, Calc::Min(_));
                match fold_px(&args) {
                    Some(px) => {
                        let r = px.iter().copied().fold(if min { f32::INFINITY } else { f32::NEG_INFINITY }, |a, b| {
                            if min { a.min(b) } else { a.max(b) }
                        });
                        Ct::T((r, 0.0))
                    }
                    None if min => Ct::Min(args),
                    None => Ct::Max(args),
                }
            }
            Calc::Clamp(a) => {
                let [x, y, z] = &**a;
                let args = [x.ct(cx)?, y.ct(cx)?, z.ct(cx)?];
                match fold_px(&args) {
                    Some(px) => Ct::T((px[0].max(px[1].min(px[2])), 0.0)),
                    None => Ct::Clamp(Box::new(args)),
                }
            }
        })
    }

    /// The computed form: Err(px) when no percentage is left, Ok(expression) otherwise; None when it does not fit.
    pub fn compute(&self, cx: &LenCx) -> Option<Result<CalcLp, f32>> {
        let terms = |v: &[Ct]| -> Option<([Term; 3], u8)> {
            if v.len() > 3 {
                return None;
            }
            let mut t = [(0.0, 0.0); 3];
            for (i, c) in v.iter().enumerate() {
                let Ct::T(x) = c else { return None };
                t[i] = *x;
            }
            Some((t, v.len() as u8))
        };
        Some(match self.ct(cx)? {
            Ct::T((p, q)) if q == 0.0 => Err(p),
            Ct::T(t) => Ok(CalcLp { op: 0, n: 1, t: [t, (0.0, 0.0), (0.0, 0.0)] }),
            Ct::Min(v) => {
                let (t, n) = terms(&v)?;
                Ok(CalcLp { op: 1, n, t })
            }
            Ct::Max(v) => {
                let (t, n) = terms(&v)?;
                Ok(CalcLp { op: 2, n, t })
            }
            Ct::Clamp(a) => {
                let (t, _) = terms(&*a)?;
                Ok(CalcLp { op: 3, n: 3, t })
            }
        })
    }

    /// Pixels, the percentage taken against `base` (None: an expression with a percentage is invalid here).
    pub fn to_px(&self, cx: &LenCx, base: Option<f32>) -> Option<f32> {
        match self.compute(cx)? {
            Err(px) => Some(px),
            Ok(c) => base.map(|b| c.resolve(b)),
        }
    }
}

/// A parsed operand: a number or a length.
enum Node {
    Num(f32),
    Len(Calc),
}

fn is_math(name: &str) -> bool {
    ["calc", "min", "max", "clamp", "-webkit-calc"].iter().any(|f| name.eq_ignore_ascii_case(f))
}

/// True when `c` is a math function this module reads.
pub fn is_math_fn(c: &Cv) -> bool {
    matches!(c, Cv::Function(n, _) if is_math(n))
}

fn delim(c: &Cv) -> Option<char> {
    if let Cv::Token(Token::Delim(d)) = c { Some(*d) } else { None }
}

fn sum(items: &[&Cv], pct: bool) -> Option<Node> {
    // Split on the + and - operators (whitespace around them is required, so a sign never splits).
    let mut terms: Vec<(f32, Node)> = Vec::new();
    let mut start = 0;
    let mut sign = 1.0;
    for i in 0..=items.len() {
        let op = if i < items.len() { delim(items[i]).filter(|d| *d == '+' || *d == '-') } else { None };
        if i == items.len() || op.is_some() {
            if i == start {
                return None;
            }
            terms.push((sign, product(&items[start..i], pct)?));
            sign = if op == Some('-') { -1.0 } else { 1.0 };
            start = i + 1;
        }
    }
    if terms.len() == 1 {
        let (_, n) = terms.pop()?;
        return Some(n);
    }
    // All numbers, or all lengths.
    if terms.iter().all(|t| matches!(t.1, Node::Num(_))) {
        return Some(Node::Num(terms.iter().map(|t| if let Node::Num(v) = t.1 { t.0 * v } else { 0.0 }).sum()));
    }
    let mut lin = Lin([0.0; N]);
    let mut rest = Vec::new();
    for (s, n) in terms {
        match n {
            Node::Num(_) => return None,
            Node::Len(Calc::Lin(l)) => {
                for k in 0..N {
                    lin.0[k] += s * l.0[k];
                }
            }
            Node::Len(c) => rest.push(if s < 0.0 { Calc::Scale(Box::new(c), -1.0) } else { c }),
        }
    }
    if rest.is_empty() {
        return Some(Node::Len(Calc::Lin(lin)));
    }
    rest.push(Calc::Lin(lin));
    Some(Node::Len(Calc::Sum(rest)))
}

fn scale(c: Calc, f: f32) -> Calc {
    match c {
        Calc::Lin(mut l) => {
            for x in &mut l.0 {
                *x *= f;
            }
            Calc::Lin(l)
        }
        c => Calc::Scale(Box::new(c), f),
    }
}

fn product(items: &[&Cv], pct: bool) -> Option<Node> {
    let mut acc = value(items.first()?, pct)?;
    let mut i = 1;
    while i < items.len() {
        let op = delim(items[i]).filter(|d| *d == '*' || *d == '/')?;
        let rhs = value(items.get(i + 1)?, pct)?;
        acc = match (acc, rhs, op) {
            (Node::Num(a), Node::Num(b), '*') => Node::Num(a * b),
            (Node::Num(a), Node::Num(b), _) if b != 0.0 => Node::Num(a / b),
            (Node::Len(l), Node::Num(b), '*') | (Node::Num(b), Node::Len(l), '*') => Node::Len(scale(l, b)),
            (Node::Len(l), Node::Num(b), '/') if b != 0.0 => Node::Len(scale(l, 1.0 / b)),
            _ => return None,
        };
        i += 2;
    }
    Some(acc)
}

fn args(inner: &[Cv]) -> Vec<Vec<&Cv>> {
    inner
        .split(|c| matches!(c, Cv::Token(Token::Comma)))
        .map(|part| part.iter().filter(|c| !c.is_ws()).collect())
        .collect()
}

fn value(c: &Cv, pct: bool) -> Option<Node> {
    match c {
        Cv::Token(Token::Number(n)) => Some(Node::Num(n.value as f32)),
        Cv::Token(Token::Dimension(n, u)) => Some(Node::Len(Calc::Lin(Lin::unit(n.value as f32, unit_of(u)?)))),
        Cv::Token(Token::Percentage(n)) if pct => Some(Node::Len(Calc::Lin(Lin::unit(n.value as f32, Unit::Percent)))),
        Cv::Block('(', inner) => {
            let items: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
            sum(&items, pct)
        }
        Cv::Function(n, inner) if is_math(n) => function(n, inner, pct),
        // The numeric constants (CSS Values 4 §10.7.1).
        _ => match c.ident()?.to_ascii_lowercase().as_str() {
            "e" => Some(Node::Num(core::f32::consts::E)),
            "pi" => Some(Node::Num(core::f32::consts::PI)),
            "infinity" => Some(Node::Num(f32::INFINITY)),
            "-infinity" => Some(Node::Num(f32::NEG_INFINITY)),
            "nan" => Some(Node::Num(f32::NAN)),
            _ => None,
        },
    }
}

fn function(name: &str, inner: &[Cv], pct: bool) -> Option<Node> {
    let a = args(inner);
    let parsed: Vec<Node> = a.iter().map(|x| sum(x, pct)).collect::<Option<_>>()?;
    let lname = name.to_ascii_lowercase();
    match lname.as_str() {
        "calc" | "-webkit-calc" => {
            let mut p = parsed;
            (p.len() == 1).then(|| p.pop())?
        }
        "min" | "max" | "clamp" => {
            if parsed.is_empty() || (lname == "clamp" && parsed.len() != 3) {
                return None;
            }
            if parsed.iter().all(|n| matches!(n, Node::Num(_))) {
                let v: Vec<f32> = parsed.iter().map(|n| if let Node::Num(x) = n { *x } else { 0.0 }).collect();
                return Some(Node::Num(match lname.as_str() {
                    "min" => v.iter().copied().fold(f32::INFINITY, f32::min),
                    "max" => v.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                    _ => v[0].max(v[1].min(v[2])),
                }));
            }
            let lens: Vec<Calc> = parsed.into_iter().map(|n| if let Node::Len(c) = n { Some(c) } else { None }).collect::<Option<_>>()?;
            Some(Node::Len(match lname.as_str() {
                "min" => Calc::Min(lens),
                "max" => Calc::Max(lens),
                _ => {
                    let mut it = lens.into_iter();
                    Calc::Clamp(Box::new([it.next()?, it.next()?, it.next()?]))
                }
            }))
        }
        _ => None,
    }
}

/// A math function giving a length (with percentages when `pct`).
pub fn length(c: &Cv, pct: bool) -> Option<Calc> {
    let Cv::Function(n, inner) = c else { return None };
    if !is_math(n) {
        return None;
    }
    match function(n, inner, pct)? {
        Node::Len(c) => Some(c),
        // A unitless zero is not a length inside calc().
        Node::Num(_) => None,
    }
}

/// A math function giving a number.
pub fn number(c: &Cv) -> Option<f32> {
    let Cv::Function(n, inner) = c else { return None };
    if !is_math(n) {
        return None;
    }
    // A top-level infinity is clamped to the largest number, NaN censored to zero (CSS Values 4 §10.9).
    match function(n, inner, false)? {
        Node::Num(v) if v.is_nan() => Some(0.0),
        Node::Num(v) => Some(v.clamp(f32::MIN, f32::MAX)),
        _ => None,
    }
}

/// Sine and cosine (no_std has none): exact at the multiples of 90°, a series elsewhere.
pub fn sin_cos(a: f32) -> (f32, f32) {
    use core::f64::consts::{FRAC_PI_2, PI};
    let a = a as f64;
    let q = a / FRAC_PI_2;
    let qi = if q >= 0.0 { (q + 0.5) as i64 } else { (q - 0.5) as i64 };
    if (q - qi as f64).abs() < 1e-9 {
        return match qi.rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
    }
    // Reduce to [-π, π].
    let turns = a / (2.0 * PI);
    let ti = if turns >= 0.0 { (turns + 0.5) as i64 } else { (turns - 0.5) as i64 };
    let x = a - ti as f64 * 2.0 * PI;
    let x2 = x * x;
    let (mut s, mut c, mut ts, mut tc) = (x, 1.0, x, 1.0);
    for k in 1..12 {
        let k = k as f64;
        ts *= -x2 / ((2.0 * k) * (2.0 * k + 1.0));
        tc *= -x2 / ((2.0 * k - 1.0) * (2.0 * k));
        s += ts;
        c += tc;
    }
    (s as f32, c as f32)
}
