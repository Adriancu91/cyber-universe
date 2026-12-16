//! Measures of a path, for SVG (`getTotalLength`, `getPointAtLength`, `getBBox`): how long it is, where one is after so
//! much of it, the rectangle around it. Exact on lines; curves by Gauss and Legendre's rule with 16 points, cut in
//! halves until the two answers agree.

use crate::desen::{Matrix, Path, Point, Seg, at};
use alloc::vec::Vec;
use cyber_js::numbers::{atan2, sqrt};

/// A line or a curve: one to three points after the first one.
#[derive(Clone, Copy)]
struct Piece {
    p: [Point; 4],
    degree: usize,
}

const KNOTS: [(f64, f64); 8] = [
    (0.0950125098376374, 0.1894506104550685),
    (0.2816035507792589, 0.1826034150449236),
    (0.4580167776572274, 0.1691565193950025),
    (0.6178762444026438, 0.1495959888165767),
    (0.755404408355003, 0.1246289712555339),
    (0.8656312023878318, 0.0951585116824928),
    (0.9445750230732326, 0.0622535239386479),
    (0.9894009349916499, 0.0271524594117541),
];

impl Piece {
    fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let p = &self.p;
        [0, 1].map(|k| match self.degree {
            1 => p[0][k] + (p[1][k] - p[0][k]) * t,
            2 => u * u * p[0][k] + 2.0 * u * t * p[1][k] + t * t * p[2][k],
            _ => u * u * u * p[0][k] + 3.0 * u * u * t * p[1][k] + 3.0 * u * t * t * p[2][k] + t * t * t * p[3][k],
        })
    }
    fn speed(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let p = &self.p;
        let d = |i: usize, k: usize| p[i + 1][k] - p[i][k];
        [0, 1].map(|k| match self.degree {
            1 => d(0, k),
            2 => 2.0 * (u * d(0, k) + t * d(1, k)),
            _ => 3.0 * (u * u * d(0, k) + 2.0 * u * t * d(1, k) + t * t * d(2, k)),
        })
    }
    /// The way it goes at `t`, also where a handle has no length.
    fn way(&self, t: f64) -> Point {
        let v = self.speed(t);
        if v[0] * v[0] + v[1] * v[1] > 1e-18 {
            return v;
        }
        let (a, b) = if t < 0.5 { (self.at(t), self.at((t + 1e-3).min(1.0))) } else { (self.at(t - 1e-3), self.at(t)) };
        [b[0] - a[0], b[1] - a[1]]
    }
    fn rule(&self, a: f64, b: f64) -> f64 {
        let (half, middle) = ((b - a) / 2.0, (a + b) / 2.0);
        let f = |t: f64| {
            let v = self.speed(t);
            sqrt(v[0] * v[0] + v[1] * v[1])
        };
        half * KNOTS.iter().map(|(x, w)| w * (f(middle - half * x) + f(middle + half * x))).sum::<f64>()
    }
    fn part(&self, a: f64, b: f64, whole: f64, depth: u32) -> f64 {
        let m = (a + b) / 2.0;
        let (l, r) = (self.rule(a, m), self.rule(m, b));
        if depth == 0 || (l + r - whole).abs() <= 1e-9 * (l + r).max(1e-6) || !(l + r).is_finite() {
            return l + r;
        }
        self.part(a, m, l, depth - 1) + self.part(m, b, r, depth - 1)
    }
    /// The length from its beginning to `t`.
    fn length(&self, t: f64) -> f64 {
        if self.degree == 1 {
            let (x, y) = (self.p[1][0] - self.p[0][0], self.p[1][1] - self.p[0][1]);
            return sqrt(x * x + y * y) * t;
        }
        self.part(0.0, t, self.rule(0.0, t), 8)
    }
}

/// A path cut in its pieces, each with its length.
#[derive(Default)]
pub struct Measured {
    pieces: Vec<(Piece, f64)>,
    /// Where it was moved, when nothing is drawn.
    begin: Option<Point>,
    pub total: f64,
}

fn pieces(path: &Path, m: &Matrix, mut f: impl FnMut(Piece)) -> Option<Point> {
    let (mut now, mut begin, mut last) = ([0.0; 2], [0.0; 2], None);
    for s in &path.segs {
        let p = match *s {
            Seg::Move(p) => {
                now = at(m, p);
                begin = now;
                last = Some(now);
                continue;
            }
            Seg::Line(p) => Piece { p: [now, at(m, p), [0.0; 2], [0.0; 2]], degree: 1 },
            Seg::Quad(c, p) => Piece { p: [now, at(m, c), at(m, p), [0.0; 2]], degree: 2 },
            Seg::Cubic(c, d, p) => Piece { p: [now, at(m, c), at(m, d), at(m, p)], degree: 3 },
            Seg::Close => Piece { p: [now, begin, [0.0; 2], [0.0; 2]], degree: 1 },
        };
        now = p.p[p.degree];
        f(p);
    }
    last
}

impl Measured {
    pub fn new(path: &Path) -> Measured {
        let mut out = Measured::default();
        let mut list = Vec::new();
        out.begin = pieces(path, &crate::desen::SAME, |p| {
            let l = p.length(1.0);
            if l > 0.0 && l.is_finite() {
                list.push((p, l));
            }
        });
        out.total = list.iter().map(|x| x.1).fold(0.0, |a, b| a + b);
        out.pieces = list;
        out
    }
    /// x, y and the angle (in radians) at so much of it; its ends when there is no such place.
    pub fn at(&self, mut d: f64) -> Option<[f64; 3]> {
        let last = self.pieces.len().checked_sub(1);
        let Some(last) = last else { return self.begin.map(|p| [p[0], p[1], 0.0]) };
        d = d.clamp(0.0, self.total);
        for (i, (p, l)) in self.pieces.iter().enumerate() {
            if d > *l && i < last {
                d -= l;
                continue;
            }
            let mut t = (d / l).clamp(0.0, 1.0);
            if p.degree > 1 && t > 0.0 && t < 1.0 {
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..40 {
                    let e = p.length(t) - d;
                    if e.abs() <= 1e-9 * l {
                        break;
                    }
                    if e > 0.0 { high = t } else { low = t }
                    let v = p.speed(t);
                    let next = t - e / sqrt(v[0] * v[0] + v[1] * v[1]);
                    t = if next > low && next < high { next } else { (low + high) / 2.0 };
                }
            }
            let (q, v) = (p.at(t), p.way(t));
            return Some([q[0], q[1], atan2(v[1], v[0])]);
        }
        None
    }
}

/// (A path that draws nothing is where it was moved last.)
/// Left, top, right, bottom of the path seen through `m`, without its stroke.
pub fn bounds(path: &Path, m: &Matrix) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |p: Point| b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    let last = pieces(path, m, |p| {
        add(p.p[0]);
        add(p.p[p.degree]);
        if p.degree == 1 {
            return;
        }
        for k in [0, 1] {
            let q = |i: usize| p.p[i][k];
            // Where the speed on this axis is 0: a t² + b t + c.
            let (a, b, c) = if p.degree == 2 {
                (0.0, q(0) - 2.0 * q(1) + q(2), q(1) - q(0))
            } else {
                (q(3) - 3.0 * q(2) + 3.0 * q(1) - q(0), 2.0 * (q(2) - 2.0 * q(1) + q(0)), q(1) - q(0))
            };
            let roots = if a.abs() < 1e-12 * (b.abs() + c.abs()) || a == 0.0 {
                [if b == 0.0 { -1.0 } else { -c / b }, -1.0]
            } else {
                let d = b * b - 4.0 * a * c;
                if d < 0.0 {
                    continue;
                }
                [(-b + sqrt(d)) / (2.0 * a), (-b - sqrt(d)) / (2.0 * a)]
            };
            for t in roots {
                if t > 0.0 && t < 1.0 {
                    add(p.at(t));
                }
            }
        }
    });
    if b[0] > b[2] { last.map(|p| [p[0], p[1], p[0], p[1]]) } else { Some(b) }
}
