//! Gradients (CSS Images 3 §3): `linear-gradient()`, `radial-gradient()` and their `repeating-` forms, as
//! background images. Parsed here into a value generic over the color and length types: the specified form keeps
//! `Color` and `Len`, the computed one `Rgba` and `Lp`; painting resolves it against the box.

use super::color::{self, Color};
use super::parser::Cv;
use super::tokenizer::Token;
use super::values::{Len, ident, length};
use alloc::vec::Vec;

/// The direction of a linear gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinDir {
    /// Radians, 0 = towards the top, clockwise.
    Angle(f32),
    /// `to <corner>`: x is -1 (left) or 1 (right), y is -1 (top) or 1 (bottom).
    Corner(f32, f32),
}

/// The size of a radial gradient's ending shape.
#[derive(Clone, Debug, PartialEq)]
pub enum RSize<L> {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
    /// Horizontal and vertical radii (the same for a circle).
    Explicit(L, L),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape<L> {
    Linear(LinDir),
    Radial { circle: bool, size: RSize<L>, at: (L, L) },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient<C, L> {
    pub shape: Shape<L>,
    pub repeating: bool,
    /// The color stops: color and position (None: placed by the fix-up rules).
    pub stops: Vec<(C, Option<L>)>,
}

pub type Specified = Gradient<Color, Len>;

impl<C, L> Gradient<C, L> {
    /// The same gradient with its colors and lengths converted (None when one fails).
    pub fn map<C2, L2>(&self, col: impl Fn(&C) -> C2, len: impl Fn(&L) -> Option<L2>) -> Option<Gradient<C2, L2>> {
        let shape = match &self.shape {
            Shape::Linear(d) => Shape::Linear(*d),
            Shape::Radial { circle, size, at } => Shape::Radial {
                circle: *circle,
                size: match size {
                    RSize::ClosestSide => RSize::ClosestSide,
                    RSize::FarthestSide => RSize::FarthestSide,
                    RSize::ClosestCorner => RSize::ClosestCorner,
                    RSize::FarthestCorner => RSize::FarthestCorner,
                    RSize::Explicit(a, b) => RSize::Explicit(len(a)?, len(b)?),
                },
                at: (len(&at.0)?, len(&at.1)?),
            },
        };
        let mut stops = Vec::new();
        for (c, p) in &self.stops {
            stops.push((col(c), match p {
                Some(p) => Some(len(p)?),
                None => None,
            }));
        }
        Some(Gradient { shape, repeating: self.repeating, stops })
    }
}

fn kw(c: &Cv, k: &str) -> bool {
    ident(c).is_some_and(|s| s == k)
}

fn angle(c: &Cv) -> Option<f32> {
    const PI: f32 = core::f32::consts::PI;
    match c {
        Cv::Token(Token::Dimension(n, u)) => {
            let v = n.value as f32;
            Some(match u.to_ascii_lowercase().as_str() {
                "deg" => v * PI / 180.0,
                "rad" => v,
                "grad" => v * PI / 200.0,
                "turn" => v * 2.0 * PI,
                _ => return None,
            })
        }
        Cv::Token(Token::Number(n)) if n.value == 0.0 => Some(0.0),
        _ => None,
    }
}

/// `to <side-or-corner>`.
fn to_dir(v: &[&Cv]) -> Option<LinDir> {
    const PI: f32 = core::f32::consts::PI;
    let (mut x, mut y) = (0.0, 0.0);
    for c in v {
        match ident(c)?.as_str() {
            "left" if x == 0.0 => x = -1.0,
            "right" if x == 0.0 => x = 1.0,
            "top" if y == 0.0 => y = -1.0,
            "bottom" if y == 0.0 => y = 1.0,
            _ => return None,
        }
    }
    Some(match (x as i32, y as i32) {
        (0, -1) => LinDir::Angle(0.0),
        (1, 0) => LinDir::Angle(PI / 2.0),
        (0, 1) => LinDir::Angle(PI),
        (-1, 0) => LinDir::Angle(PI * 1.5),
        (0, 0) => return None,
        _ => LinDir::Corner(x, y),
    })
}

/// A position after `at` (the background-position forms of one or two values).
fn at_position(v: &[&Cv]) -> Option<(Len, Len)> {
    let x_of = |c: &Cv| match ident(c).as_deref() {
        Some("left") => Some(Len::pct(0.0)),
        Some("center") => Some(Len::pct(50.0)),
        Some("right") => Some(Len::pct(100.0)),
        Some(_) => None,
        None => length(c, true),
    };
    let y_of = |c: &Cv| match ident(c).as_deref() {
        Some("top") => Some(Len::pct(0.0)),
        Some("center") => Some(Len::pct(50.0)),
        Some("bottom") => Some(Len::pct(100.0)),
        Some(_) => None,
        None => length(c, true),
    };
    let vertical = |c: &Cv| matches!(ident(c).as_deref(), Some("top" | "bottom"));
    let horizontal = |c: &Cv| matches!(ident(c).as_deref(), Some("left" | "right"));
    match v {
        [a] if vertical(a) => Some((Len::pct(50.0), y_of(a)?)),
        [a] => Some((x_of(a)?, Len::pct(50.0))),
        [a, b] if vertical(a) || horizontal(b) => Some((x_of(b)?, y_of(a)?)),
        [a, b] => Some((x_of(a)?, y_of(b)?)),
        _ => None,
    }
}

/// The radial gradient's first argument: shape || size, then `at` position.
fn radial_head(v: &[&Cv]) -> Option<(bool, RSize<Len>, (Len, Len))> {
    let at = v.iter().position(|c| kw(c, "at"));
    let (head, pos) = match at {
        Some(i) => (&v[..i], Some(at_position(&v[i + 1..])?)),
        None => (v, None),
    };
    let mut circle = None;
    let mut size = None;
    let mut lens = Vec::new();
    for c in head {
        match ident(c).as_deref() {
            Some("circle") if circle.is_none() => circle = Some(true),
            Some("ellipse") if circle.is_none() => circle = Some(false),
            Some("closest-side") if size.is_none() => size = Some(RSize::ClosestSide),
            Some("farthest-side") if size.is_none() => size = Some(RSize::FarthestSide),
            Some("closest-corner") if size.is_none() => size = Some(RSize::ClosestCorner),
            Some("farthest-corner") if size.is_none() => size = Some(RSize::FarthestCorner),
            Some(_) => return None,
            None => lens.push(length(c, true).filter(|l| l.v >= 0.0)?),
        }
    }
    if !lens.is_empty() {
        if size.is_some() {
            return None;
        }
        size = Some(match (lens.as_slice(), circle) {
            // A circle's radius is a length, never a percentage.
            ([r], None | Some(true)) if !r.is_pct() => {
                circle = Some(true);
                RSize::Explicit(r.clone(), r.clone())
            }
            ([a, b], None | Some(false)) => {
                circle = Some(false);
                RSize::Explicit(a.clone(), b.clone())
            }
            _ => return None,
        });
    }
    let circle = circle.unwrap_or(false);
    Some((circle, size.unwrap_or(RSize::FarthestCorner), pos.unwrap_or((Len::pct(50.0), Len::pct(50.0)))))
}

/// The color stops (with color hints read and left out: the transition stays linear).
fn stops(parts: &[Vec<&Cv>]) -> Option<Vec<(Color, Option<Len>)>> {
    let mut out = Vec::new();
    for p in parts {
        match p.as_slice() {
            [c] if color::parse(c).is_some() => out.push((color::parse(c)?, None)),
            [c, a] => out.push((color::parse(c)?, Some(length(a, true)?))),
            [c, a, b] => {
                let col = color::parse(c)?;
                out.push((col.clone(), Some(length(a, true)?)));
                out.push((col, Some(length(b, true)?)));
            }
            // A color hint: only between two stops.
            [h] if length(h, true).is_some() && !out.is_empty() => {}
            _ => return None,
        }
    }
    (out.len() >= 2 || (out.len() == 1)).then_some(out)
}

/// A gradient function, if `c` is one.
pub fn parse(c: &Cv) -> Option<Specified> {
    let Cv::Function(name, inner) = c else { return None };
    let name = name.to_ascii_lowercase();
    let name = name.strip_prefix("-webkit-").unwrap_or(&name);
    let (repeating, base) = match name.strip_prefix("repeating-") {
        Some(b) => (true, b),
        None => (false, name),
    };
    let parts: Vec<Vec<&Cv>> =
        inner.split(|c| matches!(c, Cv::Token(Token::Comma))).map(|p| p.iter().filter(|c| !c.is_ws()).collect()).collect();
    let first = parts.first()?;
    match base {
        "linear-gradient" => {
            let (dir, rest) = if let [a] = first.as_slice()
                && let Some(a) = angle(a)
            {
                (LinDir::Angle(a), &parts[1..])
            } else if first.first().is_some_and(|c| kw(c, "to")) {
                (to_dir(&first[1..])?, &parts[1..])
            } else {
                (LinDir::Angle(core::f32::consts::PI), &parts[..])
            };
            Some(Gradient { shape: Shape::Linear(dir), repeating, stops: stops(rest)? })
        }
        "radial-gradient" => {
            // The first part is a stop when it starts with a color.
            let head_is_stop = first.first().is_some_and(|c| color::parse(c).is_some());
            let ((circle, size, at), rest) = if head_is_stop {
                ((false, RSize::FarthestCorner, (Len::pct(50.0), Len::pct(50.0))), &parts[..])
            } else {
                (radial_head(first)?, &parts[1..])
            };
            Some(Gradient { shape: Shape::Radial { circle, size, at }, repeating, stops: stops(rest)? })
        }
        _ => None,
    }
}
