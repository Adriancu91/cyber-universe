//! Specified values: lengths with their units (CSS Values 4 §6), and the small parsing helpers the
//! property parsers share.

use super::parser::Cv;
use super::tokenizer::Token;
use alloc::{rc::Rc, string::String};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Px,
    Em,
    Rem,
    Ex,
    Ch,
    Pt,
    Pc,
    In,
    Cm,
    Mm,
    Q,
    Vw,
    Vh,
    Vmin,
    Vmax,
    /// The element's line height (CSS Values 4 §6.1.1).
    Lh,
    Percent,
    /// A math function (`calc()` …): the expression is in `Len::calc`.
    Calc,
}

/// A length or percentage as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Len {
    pub v: f32,
    pub unit: Unit,
    /// The expression, when `unit` is `Calc`.
    pub calc: Option<Rc<super::calc::Calc>>,
}

impl Len {
    pub const ZERO: Len = Len { v: 0.0, unit: Unit::Px, calc: None };
    pub fn px(v: f32) -> Len {
        Len { v, unit: Unit::Px, calc: None }
    }
    pub fn pct(v: f32) -> Len {
        Len { v, unit: Unit::Percent, calc: None }
    }
    pub fn em(v: f32) -> Len {
        Len { v, unit: Unit::Em, calc: None }
    }
    pub fn is_pct(&self) -> bool {
        self.unit == Unit::Percent
    }
}

/// What a length needs to become pixels.
#[derive(Clone, Copy, Debug)]
pub struct LenCx {
    pub font_size: f32,
    pub root_font_size: f32,
    pub vw: f32,
    pub vh: f32,
    /// The x-height and the width of "0" of the font, in ems (a fixed guess; the test font Ahem's own values).
    pub ex: f32,
    pub ch: f32,
    /// The used line height in pixels (for `lh`).
    pub lh: f32,
}

impl LenCx {
    /// (ex, ch) in ems for a font-family list.
    pub fn ratios(family: &[alloc::string::String]) -> (f32, f32) {
        if crate::font::FontSet::generic(family) == crate::font::Generic::Ahem { (0.8, 1.0) } else { (0.5, 0.5) }
    }

    /// Absolute pixels; None for a percentage (it stays relative until layout).
    pub fn px(&self, l: &Len) -> Option<f32> {
        let v = l.v;
        Some(match l.unit {
            Unit::Px => v,
            Unit::Em => v * self.font_size,
            Unit::Rem => v * self.root_font_size,
            Unit::Ex => v * self.font_size * self.ex,
            Unit::Ch => v * self.font_size * self.ch,
            Unit::Pt => v * 96.0 / 72.0,
            Unit::Pc => v * 16.0,
            Unit::In => v * 96.0,
            Unit::Cm => v * 96.0 / 2.54,
            Unit::Mm => v * 96.0 / 25.4,
            Unit::Q => v * 96.0 / 101.6,
            Unit::Vw => v * self.vw / 100.0,
            Unit::Vh => v * self.vh / 100.0,
            Unit::Vmin => v * if self.vw < self.vh { self.vw } else { self.vh } / 100.0,
            Unit::Vmax => v * if self.vw > self.vh { self.vw } else { self.vh } / 100.0,
            Unit::Lh => v * self.lh,
            Unit::Percent => return None,
            Unit::Calc => return l.calc.as_ref()?.to_px(self, None),
        })
    }
}

pub fn unit_of(u: &str) -> Option<Unit> {
    let mut b = [0u8; 4];
    if u.len() > 4 || !u.is_ascii() {
        return None;
    }
    b[..u.len()].copy_from_slice(u.as_bytes());
    b.make_ascii_lowercase();
    Some(match &b[..u.len()] {
        b"px" => Unit::Px,
        b"em" => Unit::Em,
        b"rem" => Unit::Rem,
        b"ex" => Unit::Ex,
        b"ch" => Unit::Ch,
        b"pt" => Unit::Pt,
        b"pc" => Unit::Pc,
        b"in" => Unit::In,
        b"cm" => Unit::Cm,
        b"mm" => Unit::Mm,
        b"q" => Unit::Q,
        b"vw" => Unit::Vw,
        b"vh" | b"svh" | b"lvh" | b"dvh" => Unit::Vh,
        b"vmin" => Unit::Vmin,
        b"vmax" => Unit::Vmax,
        b"lh" => Unit::Lh,
        _ => return None,
    })
}

/// A `<length>` (unitless 0 allowed) or, when `pct`, a `<length-percentage>`.
pub fn length(c: &Cv, pct: bool) -> Option<Len> {
    match c {
        Cv::Token(Token::Dimension(n, u)) => Some(Len { v: n.value as f32, unit: unit_of(u)?, calc: None }),
        Cv::Function(..) => {
            let c = super::calc::length(c, pct)?;
            if let super::calc::Calc::Lin(l) = &c
                && let Some((v, unit)) = l.single()
            {
                return Some(Len { v, unit, calc: None });
            }
            Some(Len { v: 0.0, unit: Unit::Calc, calc: Some(Rc::new(c)) })
        }
        Cv::Token(Token::Number(n)) if n.value == 0.0 => Some(Len::ZERO),
        Cv::Token(Token::Percentage(n)) if pct => Some(Len::pct(n.value as f32)),
        _ => None,
    }
}

pub fn number(c: &Cv) -> Option<f32> {
    match c {
        Cv::Token(Token::Number(n)) => Some(n.value as f32),
        _ => super::calc::number(c),
    }
}

pub fn integer(c: &Cv) -> Option<i32> {
    match c {
        Cv::Token(Token::Number(n)) if n.int => Some(n.value as i32),
        // calc() rounds to the nearest integer.
        _ => super::calc::number(c).map(|v| if v >= 0.0 { (v + 0.5) as i32 } else { (v - 0.5) as i32 }),
    }
}

/// The lower-cased identifier, if `c` is one.
pub fn ident(c: &Cv) -> Option<String> {
    c.ident().map(|s| s.to_ascii_lowercase())
}

pub fn url(c: &Cv) -> Option<String> {
    match c {
        Cv::Token(Token::Url(u)) => Some(u.clone()),
        Cv::Function(n, args) if n.eq_ignore_ascii_case("url") || n.eq_ignore_ascii_case("src") => {
            let mut it = args.iter().filter(|c| !c.is_ws());
            match (it.next(), it.next()) {
                (Some(Cv::Token(Token::Str(s))), None) => Some(s.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}
