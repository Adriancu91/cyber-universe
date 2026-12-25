//! Drawing for `<canvas>` (HTML 4.12.5, "The 2D rendering context"): paths, strokes, colours, gradients, patterns,
//! compositing, shadows. Everything is drawn in memory, by the processor; nothing here knows of the page.
//!
//! A shape is first made into a list of polygons, then into a mask (how much of each pixel it covers, from sixteen thin
//! lines per row, exact along each line), then the mask is painted.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;
use cyber_js::numbers::{acos, atan2, ceil, cos, exp, floor, sin, sqrt, tan};

pub type Point = [f64; 2];
/// x' = a x + c y + e, y' = b x + d y + f
pub type Matrix = [f64; 6];
pub const SAME: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Red, green, blue, alpha, 0 to 1; not multiplied.
pub type Color = [f32; 4];

/// The most points and pixels that one drawing may have.
const MOST_POINTS: usize = 2_000_000;
const MOST_PIXELS: usize = 1 << 26;

pub fn times(m: &Matrix, n: &Matrix) -> Matrix {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

pub fn at(m: &Matrix, p: Point) -> Point {
    [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
}

pub fn inverse(m: &Matrix) -> Option<Matrix> {
    let d = m[0] * m[3] - m[1] * m[2];
    if d == 0.0 || !d.is_finite() || !m.iter().all(|x| x.is_finite()) || !(1.0 / d).is_finite() {
        return None;
    }
    Some([m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d])
}

// ---- paths

#[derive(Clone, Copy)]
pub(crate) enum Seg {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

/// A path; the points are where they were put (already transformed, for the path of a canvas).
#[derive(Clone, Default)]
pub struct Path {
    pub(crate) segs: Vec<Seg>,
    /// Where the open subpath began, and where it is now.
    begin: Point,
    now: Option<Point>,
}

impl Path {
    fn add(&mut self, s: Seg) {
        if self.segs.len() < MOST_POINTS {
            self.segs.push(s);
        }
    }
    pub fn move_to(&mut self, p: Point) {
        self.add(Seg::Move(p));
        self.begin = p;
        self.now = Some(p);
    }
    /// "Ensure there is a subpath" for `p`.
    fn ensure(&mut self, p: Point) {
        if self.now.is_none() {
            self.move_to(p);
        }
    }
    pub fn line_to(&mut self, p: Point) {
        if self.now.is_none() {
            return self.move_to(p);
        }
        self.add(Seg::Line(p));
        self.now = Some(p);
    }
    pub fn quad_to(&mut self, c: Point, p: Point) {
        self.ensure(c);
        self.add(Seg::Quad(c, p));
        self.now = Some(p);
    }
    pub fn cubic_to(&mut self, c: Point, d: Point, p: Point) {
        self.ensure(c);
        self.add(Seg::Cubic(c, d, p));
        self.now = Some(p);
    }
    pub fn close(&mut self) {
        if self.now.is_some() {
            self.add(Seg::Close);
            self.now = Some(self.begin);
        }
    }
    pub fn rect(&mut self, m: &Matrix, x: f64, y: f64, w: f64, h: f64) {
        self.move_to(at(m, [x, y]));
        self.line_to(at(m, [x + w, y]));
        self.line_to(at(m, [x + w, y + h]));
        self.line_to(at(m, [x, y + h]));
        self.close();
        self.move_to(at(m, [x, y]));
    }
    /// `r`: the two radii of each corner, from the top left one, clockwise.
    pub fn round_rect(&mut self, m: &Matrix, [x, y, w, h]: [f64; 4], mut r: [f64; 8]) {
        // Smaller radii, all in the same measure, when they do not fit.
        let (aw, ah) = (w.abs(), h.abs());
        let mut fit = 1.0f64;
        for (side, sum) in [(aw, r[0] + r[2]), (ah, r[3] + r[5]), (aw, r[4] + r[6]), (ah, r[7] + r[1])] {
            if sum > side {
                fit = fit.min(side / sum);
            }
        }
        r.iter_mut().for_each(|v| *v *= fit);
        let (sx, sy) = (if w < 0.0 { -1.0 } else { 1.0 }, if h < 0.0 { -1.0 } else { 1.0 });
        // (Negative sizes: the corners stay where they are named, seen from the other side.)
        let p = |u: f64, v: f64| at(m, [x + sx * u, y + sy * v]);
        // How far the handles of a quarter of an ellipse are from its ends.
        const K: f64 = 1.0 - 0.552_284_749_830_793_4;
        self.move_to(p(r[0], 0.0));
        self.line_to(p(aw - r[2], 0.0));
        self.cubic_to(p(aw - r[2] * K, 0.0), p(aw, r[3] * K), p(aw, r[3]));
        self.line_to(p(aw, ah - r[5]));
        self.cubic_to(p(aw, ah - r[5] * K), p(aw - r[4] * K, ah), p(aw - r[4], ah));
        self.line_to(p(r[6], ah));
        self.cubic_to(p(r[6] * K, ah), p(0.0, ah - r[7] * K), p(0.0, ah - r[7]));
        self.line_to(p(0.0, r[1]));
        self.cubic_to(p(0.0, r[1] * K), p(r[0] * K, 0.0), p(r[0], 0.0));
        self.close();
        self.move_to(at(m, [x, y]));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(&mut self, m: &Matrix, c: Point, rx: f64, ry: f64, turn: f64, from: f64, to: f64, back: bool) {
        let full = 2.0 * PI;
        // How far to go that way: never more than once round; one that has to go the long way to the same place goes round.
        let way = if back { from - to } else { to - from };
        let sweep = if way >= full {
            full
        } else if way < 0.0 {
            let rest = -way - floor(-way / full) * full;
            full - if (0.0..full).contains(&rest) { rest } else { 0.0 }
        } else {
            way
        };
        let sweep = if back { -sweep } else { sweep };
        let from = from - floor(from / full) * full;
        let from = if (0.0..=full).contains(&from) { from } else { 0.0 };
        // The unit circle, stretched, turned and moved.
        let (s, k) = (sin(turn), cos(turn));
        let n = times(m, &[k * rx, s * rx, -s * ry, k * ry, c[0], c[1]]);
        let begin = [cos(from), sin(from)];
        self.line_to(at(&n, begin));
        self.arc_on(&n, from, sweep);
    }
    /// A piece of the unit circle seen through `n`, from where the path is.
    fn arc_on(&mut self, n: &Matrix, from: f64, sweep: f64) {
        let parts = ceil(sweep.abs() / (PI / 2.0) - 1e-9).max(1.0);
        if sweep == 0.0 {
            return;
        }
        let step = sweep / parts;
        let k = 4.0 / 3.0 * tan(step / 4.0);
        let mut a = from;
        for _ in 0..parts as usize {
            let b = a + step;
            let (p, q) = ([cos(a), sin(a)], [cos(b), sin(b)]);
            self.cubic_to(at(n, [p[0] - k * p[1], p[1] + k * p[0]]), at(n, [q[0] + k * q[1], q[1] - k * q[0]]), at(n, q));
            a = b;
        }
    }
    /// `m` = the transformation of now; the last point of the path is seen through its inverse.
    pub fn arc_to(&mut self, m: &Matrix, p1: Point, p2: Point, r: f64) {
        self.ensure(at(m, p1));
        let Some(p0) = inverse(m).zip(self.now).map(|(i, p)| at(&i, p)) else { return };
        let (ax, ay, bx, by) = (p0[0] - p1[0], p0[1] - p1[1], p2[0] - p1[0], p2[1] - p1[1]);
        let (la, lb) = (length(ax, ay), length(bx, by));
        let cross = ax * by - ay * bx;
        if la < 1e-12 || lb < 1e-12 || r == 0.0 || cross.abs() <= 1e-9 * la * lb {
            return self.line_to(at(m, p1));
        }
        let angle = acos(((ax * bx + ay * by) / (la * lb)).clamp(-1.0, 1.0));
        let d = r / tan(angle / 2.0);
        let (t0, t1) = ([p1[0] + ax / la * d, p1[1] + ay / la * d], [p1[0] + bx / lb * d, p1[1] + by / lb * d]);
        let side = if cross < 0.0 { 1.0 } else { -1.0 };
        let c = [t0[0] + side * ay / la * r, t0[1] - side * ax / la * r];
        let from = atan2(t0[1] - c[1], t0[0] - c[0]);
        let mut sweep = atan2(t1[1] - c[1], t1[0] - c[0]) - from;
        if sweep > PI {
            sweep -= 2.0 * PI;
        } else if sweep < -PI {
            sweep += 2.0 * PI;
        }
        self.line_to(at(m, t0));
        self.arc_on(&times(m, &[r, 0.0, 0.0, r, c[0], c[1]]), from, sweep);
    }
    /// All of `other`, seen through `m`.
    pub fn add_path(&mut self, other: &Path, m: &Matrix) {
        for s in &other.segs {
            match *s {
                Seg::Move(p) => self.move_to(at(m, p)),
                Seg::Line(p) => self.line_to(at(m, p)),
                Seg::Quad(c, p) => self.quad_to(at(m, c), at(m, p)),
                Seg::Cubic(c, d, p) => self.cubic_to(at(m, c), at(m, d), at(m, p)),
                Seg::Close => self.close(),
            }
        }
    }
    /// The outlines of `tree::TextShape`; gives back left, top, right, bottom of what is drawn.
    pub fn letters(&mut self, o: &[f32]) -> [f64; 4] {
        let mut i = 0;
        while let Some(kind) = o.get(i) {
            let p = |k: usize| [o.get(i + k).copied().unwrap_or(0.0) as f64, o.get(i + k + 1).copied().unwrap_or(0.0) as f64];
            i += match *kind as u8 {
                0 => {
                    self.move_to(p(1));
                    3
                }
                1 => {
                    self.line_to(p(1));
                    3
                }
                2 => {
                    self.quad_to(p(1), p(3));
                    5
                }
                3 => {
                    self.cubic_to(p(1), p(3), p(5));
                    7
                }
                _ => {
                    self.close();
                    1
                }
            };
        }
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in self.polygons().iter().flatten() {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
        if b[0] > b[2] { [0.0; 4] } else { b }
    }
    /// The text of `new Path2D('M…')` (SVG 2, 9.3): read up to the first mistake.
    pub fn svg(&mut self, d: &str) {
        let b = d.as_bytes();
        let mut i = 0;
        let (mut now, mut begin) = ([0.0f64; 2], [0.0f64; 2]);
        // The last handle, for S and T.
        let mut handle: Option<(u8, Point)> = None;
        let mut command = 0u8;
        let mut first = true;
        loop {
            while b.get(i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
                i += 1;
            }
            let Some(&c) = b.get(i) else { return };
            if c.is_ascii_alphabetic() {
                command = c;
                i += 1;
            } else if command == 0 || matches!(command, b'z' | b'Z') {
                return;
            }
            if first && !matches!(command, b'm' | b'M') {
                return;
            }
            let back = command.is_ascii_lowercase();
            let kind = command.to_ascii_uppercase();
            let count = match kind {
                b'M' | b'L' | b'T' => 2,
                b'H' | b'V' => 1,
                b'C' => 6,
                b'S' | b'Q' => 4,
                b'A' => 7,
                b'Z' => 0,
                _ => return,
            };
            let mut v = [0.0; 7];
            for (k, slot) in v.iter_mut().enumerate().take(count) {
                let flag = kind == b'A' && (k == 3 || k == 4);
                let Some(n) = svg_number(b, &mut i, flag) else { return };
                *slot = n;
            }
            let o = if back { now } else { [0.0; 2] };
            let p = |k: usize| [v[k] + o[0], v[k + 1] + o[1]];
            let mut next = None;
            match kind {
                b'M' => {
                    now = p(0);
                    begin = now;
                    self.move_to(now);
                    // More points after it are lines.
                    command = if back { b'l' } else { b'L' };
                }
                b'L' => {
                    now = p(0);
                    self.line_to(now);
                }
                b'H' => {
                    now[0] = v[0] + o[0];
                    self.line_to(now);
                }
                b'V' => {
                    now[1] = v[0] + o[1];
                    self.line_to(now);
                }
                b'C' => {
                    self.cubic_to(p(0), p(2), p(4));
                    next = Some((b'C', p(2)));
                    now = p(4);
                }
                b'S' => {
                    let c = match handle {
                        Some((b'C', h)) => [2.0 * now[0] - h[0], 2.0 * now[1] - h[1]],
                        _ => now,
                    };
                    self.cubic_to(c, p(0), p(2));
                    next = Some((b'C', p(0)));
                    now = p(2);
                }
                b'Q' => {
                    self.quad_to(p(0), p(2));
                    next = Some((b'Q', p(0)));
                    now = p(2);
                }
                b'T' => {
                    let c = match handle {
                        Some((b'Q', h)) => [2.0 * now[0] - h[0], 2.0 * now[1] - h[1]],
                        _ => now,
                    };
                    self.quad_to(c, p(0));
                    next = Some((b'Q', c));
                    now = p(0);
                }
                b'A' => {
                    self.svg_arc(now, [v[0].abs(), v[1].abs()], v[2] * PI / 180.0, v[3] != 0.0, v[4] != 0.0, p(5));
                    now = p(5);
                }
                _ => {
                    self.close();
                    now = begin;
                }
            }
            handle = next;
            first = false;
        }
    }
    /// SVG 2, B.2.4: from the two ends to the middle of the ellipse.
    fn svg_arc(&mut self, a: Point, r: Point, turn: f64, large: bool, way: bool, b: Point) {
        if a == b {
            return;
        }
        if r[0] == 0.0 || r[1] == 0.0 {
            return self.line_to(b);
        }
        let (s, k) = (sin(turn), cos(turn));
        let (hx, hy) = ((a[0] - b[0]) / 2.0, (a[1] - b[1]) / 2.0);
        let (x, y) = (k * hx + s * hy, k * hy - s * hx);
        let grow = sqrt((x / r[0]) * (x / r[0]) + (y / r[1]) * (y / r[1])).max(1.0);
        let (rx, ry) = (r[0] * grow, r[1] * grow);
        // (In units of the radii: these may be huge or tiny.)
        let (u, v) = (x / rx, y / ry);
        let f = sqrt(((1.0 - u * u - v * v) / (u * u + v * v)).max(0.0)) * if large == way { -1.0 } else { 1.0 };
        let (cx, cy) = (f * rx * v, -f * ry * u);
        if !(cx.is_finite() && cy.is_finite() && rx.is_finite() && ry.is_finite()) {
            return self.line_to(b);
        }
        let from = atan2((y - cy) / ry, (x - cx) / rx);
        let mut sweep = atan2((-y - cy) / ry, (-x - cx) / rx) - from;
        if way && sweep < 0.0 {
            sweep += 2.0 * PI;
        } else if !way && sweep > 0.0 {
            sweep -= 2.0 * PI;
        }
        let c = [k * cx - s * cy + (a[0] + b[0]) / 2.0, s * cx + k * cy + (a[1] + b[1]) / 2.0];
        self.arc_on(&[k * rx, s * rx, -s * ry, k * ry, c[0], c[1]], from, sweep);
        // (Exactly where it was asked to end.)
        self.line_to(b);
    }
    /// The lines it is made of; curves are cut until nobody sees it, with `scale` pixels to a unit.
    fn lines(&self, scale: f64) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        let mut line = Line::default();
        let mut total = 0;
        let fine = (scale * 8.0).clamp(1e-6, 1e6);
        let mut finish = |line: &mut Line| {
            if line.points.len() > 1 || line.closed {
                out.push(core::mem::take(line));
            } else {
                *line = Line::default();
            }
        };
        for s in &self.segs {
            if total > MOST_POINTS {
                break;
            }
            let from = line.points.last().copied().unwrap_or([0.0, 0.0]);
            match *s {
                Seg::Move(p) => {
                    finish(&mut line);
                    line.points.push(p);
                }
                Seg::Line(p) => line.push(p, false, [[0.0; 2]; 2]),
                Seg::Quad(c, p) => {
                    let bend = length(from[0] - 2.0 * c[0] + p[0], from[1] - 2.0 * c[1] + p[1]);
                    let n = ceil(sqrt(bend * fine / 4.0)).clamp(1.0, 500.0) as usize;
                    for i in 1..=n {
                        let t = i as f64 / n as f64;
                        let u = 1.0 - t;
                        let q = |k: usize| u * u * from[k] + 2.0 * u * t * c[k] + t * t * p[k];
                        let way = |t: f64| unit([0, 1].map(|k| (1.0 - t) * (c[k] - from[k]) + t * (p[k] - c[k])));
                        line.push(if i == n { p } else { [q(0), q(1)] }, i < n, [way((i - 1) as f64 / n as f64), way(t)]);
                    }
                    total += n;
                }
                Seg::Cubic(c, d, p) => {
                    let b1 = length(from[0] - 2.0 * c[0] + d[0], from[1] - 2.0 * c[1] + d[1]);
                    let b2 = length(c[0] - 2.0 * d[0] + p[0], c[1] - 2.0 * d[1] + p[1]);
                    let n = ceil(sqrt(b1.max(b2) * fine * 0.75)).clamp(1.0, 500.0) as usize;
                    for i in 1..=n {
                        let t = i as f64 / n as f64;
                        let u = 1.0 - t;
                        let q = |k: usize| u * u * u * from[k] + 3.0 * u * u * t * c[k] + 3.0 * u * t * t * d[k] + t * t * t * p[k];
                        let way = |t: f64| {
                            let u = 1.0 - t;
                            let v = [0, 1].map(|k| u * u * (c[k] - from[k]) + 2.0 * u * t * (d[k] - c[k]) + t * t * (p[k] - d[k]));
                            // (A handle of no length: the next one shows the way.)
                            if length(v[0], v[1]) > 1e-12 { unit(v) } else { unit(if t < 0.5 { [d[0] - from[0], d[1] - from[1]] } else { [p[0] - c[0], p[1] - c[1]] }) }
                        };
                        line.push(if i == n { p } else { [q(0), q(1)] }, i < n, [way((i - 1) as f64 / n as f64), way(t)]);
                    }
                    total += n;
                }
                Seg::Close => {
                    let begin = line.points.first().copied();
                    line.closed = true;
                    finish(&mut line);
                    line.points.extend(begin);
                }
            }
            total += 1;
        }
        finish(&mut line);
        // (What is farther than that nobody sees.)
        out.iter_mut().flat_map(|l| &mut l.points).flatten().for_each(|v| *v = v.clamp(-1e15, 1e15));
        out.retain(|l| !l.points.iter().flatten().any(|v| v.is_nan()));
        out
    }
    /// The polygons for filling it (the points are pixels already).
    fn polygons(&self) -> Vec<Vec<Point>> {
        self.lines(1.0).into_iter().map(|l| l.points).collect()
    }
    /// Is the point on its stroke?
    pub fn stroke_holds(&self, p: Point, pen: &Pen) -> bool {
        inside(&stroke(self, pen, &SAME), p, false)
    }
    /// The rectangle around its stroke, seen through `m`.
    pub fn stroke_bounds(&self, pen: &Pen, m: &Matrix) -> Option<[f64; 4]> {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in stroke(self, pen, &SAME).iter().flatten().map(|p| at(m, *p)) {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
        (b[0] <= b[2]).then_some(b)
    }
    /// Is the point in it, or on its edge?
    pub fn holds(&self, p: Point, even: bool) -> bool {
        inside(&self.polygons(), p, even)
    }
}

fn svg_number(b: &[u8], i: &mut usize, flag: bool) -> Option<f64> {
    while b.get(*i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
        *i += 1;
    }
    let from = *i;
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if flag {
        *i += 1;
        return match b.get(from)? {
            b'0' => Some(0.0),
            b'1' => Some(1.0),
            _ => None,
        };
    }
    if matches!(b.get(*i), Some(b'+' | b'-')) {
        *i += 1;
    }
    let begin = *i;
    while digit(*i) {
        *i += 1;
    }
    if b.get(*i) == Some(&b'.') {
        // ("5." is not a number.)
        if !digit(*i + 1) {
            return None;
        }
        *i += 1;
        while digit(*i) {
            *i += 1;
        }
    }
    if *i == begin || (*i == begin + 1 && b[begin] == b'.') {
        return None;
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        let k = *i + 1 + matches!(b.get(*i + 1), Some(b'+' | b'-')) as usize;
        if digit(k) {
            *i = k;
            while digit(*i) {
                *i += 1;
            }
        }
    }
    core::str::from_utf8(&b[from..*i]).ok()?.parse().ok()
}

/// One subpath made of straight lines.
#[derive(Default)]
struct Line {
    points: Vec<Point>,
    /// For each point: is it in the middle of a curve (no corner there)? And the directions in which the line that ends
    /// there leaves and arrives, when it is a piece of a curve.
    smooth: Vec<(bool, [Point; 2])>,
    closed: bool,
}

impl Line {
    fn push(&mut self, p: Point, smooth: bool, ways: [Point; 2]) {
        self.smooth.resize(self.points.len(), (false, [[0.0; 2]; 2]));
        self.points.push(p);
        self.smooth.push((smooth, ways));
    }
}

fn unit(v: Point) -> Point {
    let l = length(v[0], v[1]);
    if l > 1e-12 && l.is_finite() { [v[0] / l, v[1] / l] } else { [0.0; 2] }
}

fn length(x: f64, y: f64) -> f64 {
    sqrt(x * x + y * y)
}

fn inside(polygons: &[Vec<Point>], p: Point, even: bool) -> bool {
    let mut winding = 0;
    for l in polygons {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            // On the edge?
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let d2 = dx * dx + dy * dy;
            let t = if d2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / d2).clamp(0.0, 1.0) };
            if length(a[0] + t * dx - p[0], a[1] + t * dy - p[1]) < 1e-6 {
                return true;
            }
            if (a[1] <= p[1]) != (b[1] <= p[1]) && a[0] + (p[1] - a[1]) / dy * dx > p[0] {
                winding += if dy > 0.0 { 1 } else { -1 };
            }
        }
    }
    if even { winding % 2 != 0 } else { winding != 0 }
}

// ---- strokes

#[derive(Clone, Copy, PartialEq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone)]
pub struct Pen {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter: f64,
    pub dash: Vec<f64>,
    pub dash_at: f64,
}

impl Default for Pen {
    fn default() -> Pen {
        Pen { width: 1.0, cap: Cap::Butt, join: Join::Miter, miter: 10.0, dash: Vec::new(), dash_at: 0.0 }
    }
}

/// The polygons that cover the stroke of `path` (in the units of the pen); `m` takes them to pixels.
fn stroke(path: &Path, pen: &Pen, m: &Matrix) -> Vec<Vec<Point>> {
    let scale = length(m[0], m[1]).max(length(m[2], m[3]));
    let mut lines = path.lines(scale);
    for l in &mut lines {
        // Lines without length do not count.
        l.smooth.resize(l.points.len(), (false, [[0.0; 2]; 2]));
        let (mut points, mut smooth): (Vec<Point>, Vec<(bool, [Point; 2])>) = (Vec::with_capacity(l.points.len()), Vec::new());
        for (p, s) in l.points.iter().zip(&l.smooth) {
            if points.last() != Some(p) {
                points.push(*p);
                smooth.push(*s);
            }
        }
        // (The first point of a closed line is where its last line arrives.)
        while l.closed && points.len() > 1 && points.first() == points.last() {
            points.pop();
            if let Some(s) = smooth.pop() {
                smooth[0] = s;
            }
        }
        (l.points, l.smooth) = (points, smooth);
    }
    lines.retain(|l| l.points.len() > 1);
    if !pen.dash.is_empty() && pen.dash.iter().sum::<f64>() > 0.0 {
        lines = dashes(lines, pen);
    }
    let h = pen.width / 2.0;
    let mut out = Pieces { m: *m, out: Vec::new(), flip: m[0] * m[3] - m[1] * m[2] < 0.0, points: 0 };
    // A round end or corner: how many sides it needs.
    let sides = (ceil(PI / acos((1.0 - 0.1 / (h * scale).max(0.2)).clamp(-1.0, 1.0))) as usize).clamp(8, 200);
    let round: Vec<Point> = (0..sides).map(|i| i as f64 * 2.0 * PI / sides as f64).map(|a| [h * cos(a), h * sin(a)]).collect();
    for l in &lines {
        let n = l.points.len();
        let count = if l.closed { n } else { n - 1 };
        // The directions in which each line leaves and arrives.
        let dirs: Vec<[Point; 2]> = (0..count)
            .map(|i| {
                let (a, b) = (l.points[i], l.points[(i + 1) % n]);
                let straight = unit([b[0] - a[0], b[1] - a[1]]);
                l.smooth[(i + 1) % n].1.map(|w| if w == [0.0; 2] { straight } else { w })
            })
            .collect();
        for (i, [d, e]) in dirs.iter().enumerate() {
            let (a, b) = (l.points[i], l.points[(i + 1) % n]);
            if !l.closed && pen.cap == Cap::Square {
                // Half a square at each end.
                let mut end = |p: Point, w: Point| {
                    let (o, q) = ([-w[1] * h, w[0] * h], [p[0] + w[0] * h, p[1] + w[1] * h]);
                    out.add(&[[p[0] + o[0], p[1] + o[1]], [p[0] - o[0], p[1] - o[1]], [q[0] - o[0], q[1] - o[1]], [q[0] + o[0], q[1] + o[1]]]);
                };
                if i == 0 {
                    end(a, [-d[0], -d[1]]);
                }
                if i + 1 == count {
                    end(b, *e);
                }
            }
            let (o, p) = ([-d[1] * h, d[0] * h], [-e[1] * h, e[0] * h]);
            let (a1, a2, b1, b2) = ([a[0] + o[0], a[1] + o[1]], [a[0] - o[0], a[1] - o[1]], [b[0] - p[0], b[1] - p[1]], [b[0] + p[0], b[1] + p[1]]);
            // On the inner side of a tight curve the two ends cross.
            let ahead = |p: Point, q: Point| (q[0] - p[0]) * (d[0] + e[0]) + (q[1] - p[1]) * (d[1] + e[1]) >= 0.0;
            let turn = d[0] * e[1] - d[1] * e[0];
            if turn.abs() < 1e-9 || (ahead(a1, b2) && ahead(a2, b1)) {
                out.add(&[a1, a2, b1, b2]);
            } else {
                let k = ((b[0] - a[0]) * e[0] + (b[1] - a[1]) * e[1]) / turn;
                let x = [a[0] - d[1] * k, a[1] + d[0] * k];
                out.add(&[a1, x, b2]);
                out.add(&[a2, b1, x]);
            }
        }
        let disc = |out: &mut Pieces, p: Point| out.add(&round.iter().map(|r| [p[0] + r[0], p[1] + r[1]]).collect::<Vec<_>>());
        if !l.closed && pen.cap == Cap::Round {
            disc(&mut out, l.points[0]);
            disc(&mut out, l.points[n - 1]);
        }
        for i in 0..count {
            if i == 0 && !l.closed {
                continue;
            }
            let p = l.points[i];
            let (d, e) = (dirs[(i + count - 1) % count][1], dirs[i][0]);
            let (cross, dot) = (d[0] * e[1] - d[1] * e[0], d[0] * e[0] + d[1] * e[1]);
            if cross.abs() < 1e-9 && dot > 0.0 {
                continue;
            }
            if l.smooth[i].0 {
                continue;
            }
            if pen.join == Join::Round {
                disc(&mut out, p);
                continue;
            }
            // The outer side of the corner.
            let s = if cross > 0.0 { -1.0 } else { 1.0 };
            let a = [p[0] - s * d[1] * h, p[1] + s * d[0] * h];
            let b = [p[0] - s * e[1] * h, p[1] + s * e[0] * h];
            // 1 / sin(half the angle of the corner)
            let half = sqrt(((1.0 + dot) / 2.0).max(0.0));
            if pen.join == Join::Miter && half > 1e-6 && 1.0 / half <= pen.miter {
                let mid = [-s * (d[1] + e[1]), s * (d[0] + e[0])];
                let k = length(mid[0], mid[1]);
                let far = h / half;
                out.add(&[p, a, [p[0] + mid[0] / k * far, p[1] + mid[1] / k * far], b]);
            } else {
                out.add(&[p, a, b]);
            }
        }
    }
    out.out
}

struct Pieces {
    m: Matrix,
    out: Vec<Vec<Point>>,
    flip: bool,
    points: usize,
}

impl Pieces {
    /// All the pieces go round the same way, so that they add up.
    fn add(&mut self, p: &[Point]) {
        self.points += p.len();
        if self.points > MOST_POINTS {
            return;
        }
        let area: f64 = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| (a[0] - p[0][0]) * (b[1] - p[0][1]) - (b[0] - p[0][0]) * (a[1] - p[0][1])).sum();
        let mut q: Vec<Point> = p.iter().map(|x| at(&self.m, *x)).collect();
        if (area < 0.0) != self.flip {
            q.reverse();
        }
        if q.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
            self.out.push(q);
        }
    }
}

fn dashes(lines: Vec<Line>, pen: &Pen) -> Vec<Line> {
    let mut list = pen.dash.clone();
    if list.len() % 2 == 1 {
        list.extend(pen.dash.iter());
    }
    let sum: f64 = list.iter().sum();
    let mut out = Vec::new();
    for mut l in lines {
        if l.closed {
            l.points.push(l.points[0]);
            l.smooth.push(l.smooth[0]);
        }
        let whole: f64 = l.points.windows(2).map(|w| length(w[1][0] - w[0][0], w[1][1] - w[0][1])).sum();
        if !sum.is_finite() || whole / sum * list.len() as f64 > 100_000.0 {
            out.push(l);
            continue;
        }
        let mut left = pen.dash_at - floor(pen.dash_at / sum) * sum;
        let mut k = 0;
        while left >= list[k] {
            left -= list[k];
            k = (k + 1) % list.len();
            if left <= 0.0 && list[k] > 0.0 {
                break;
            }
        }
        let mut rest = list[k] - left;
        let on = |k: usize| k % 2 == 0;
        let mut now = Line::default();
        let none = [[0.0; 2]; 2];
        if on(k) {
            now.push(l.points[0], false, none);
        }
        for i in 1..l.points.len() {
            let (a, b) = (l.points[i - 1], l.points[i]);
            let long = length(b[0] - a[0], b[1] - a[1]);
            let [w, z] = l.smooth[i].1;
            let way = |t: f64| unit([w[0] + (z[0] - w[0]) * t, w[1] + (z[1] - w[1]) * t]);
            // Where this piece of the line began.
            let mut begun = 0.0;
            let mut done = 0.0;
            while long - done > rest {
                done += rest;
                let p = [a[0] + (b[0] - a[0]) * done / long, a[1] + (b[1] - a[1]) * done / long];
                if on(k) {
                    now.push(p, false, [way(begun / long), way(done / long)]);
                    out.push(core::mem::take(&mut now));
                }
                k = (k + 1) % list.len();
                rest = list[k];
                if on(k) {
                    now = Line::default();
                    now.push(p, false, none);
                    begun = done;
                }
            }
            rest -= long - done;
            if on(k) {
                now.push(b, l.smooth[i].0, [way(begun / long), z]);
            }
        }
        if now.points.len() > 1 {
            out.push(now);
        }
    }
    // (A dash of no length has no direction here: it is not drawn.)
    out.retain(|l| l.points.len() > 1 && l.points.iter().any(|p| *p != l.points[0]));
    out
}

// ---- masks

/// A rectangle of pixels: left, top, right, bottom.
type Area = [i32; 4];

fn cut(a: Area, b: Area) -> Area {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if r[2] <= r[0] || r[3] <= r[1] { [0, 0, 0, 0] } else { r }
}

/// How much of each pixel of an area is covered, 0 to 1.
struct Mask {
    area: Area,
    a: Vec<f32>,
}

impl Mask {
    fn row(&self, y: i32) -> &[f32] {
        let w = (self.area[2] - self.area[0]) as usize;
        let i = (y - self.area[1]) as usize * w;
        self.a.get(i..i + w).unwrap_or(&[])
    }
}

/// Thin lines per row of pixels.
const FINE: usize = 16;

fn mask(polygons: &[Vec<Point>], even: bool, inside: Area) -> Mask {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in polygons.iter().flatten() {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    let int = |v: f64| v.clamp(-1e9, 1e9) as i32;
    let area = if b[0] > b[2] { [0; 4] } else { cut([int(floor(b[0])), int(floor(b[1])), int(ceil(b[2])), int(ceil(b[3]))], inside) };
    let (w, h) = ((area[2] - area[0]) as usize, (area[3] - area[1]) as usize);
    let mut out = Mask { area, a: vec![0.0; w * h] };
    if w == 0 || h == 0 {
        return out;
    }
    // The edges, by the first thin line that meets them.
    struct Edge {
        first: u32,
        last: u32,
        x: f64,
        step: f64,
        way: i32,
    }
    let mut edges: Vec<Edge> = Vec::new();
    let (top, left) = (area[1] as f64, area[0] as f64);
    let lines = (h * FINE) as f64;
    for l in polygons {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let (way, a, b) = if a[1] < b[1] { (1, a, b) } else { (-1, b, a) };
            // The thin line k is at the height (k + ½) / FINE.
            let (from, to) = ((a[1] - top) * FINE as f64 - 0.5, (b[1] - top) * FINE as f64 - 0.5);
            let (first, last) = (ceil(from).max(0.0), ceil(to).min(lines));
            if first >= last {
                continue;
            }
            let step = (b[0] - a[0]) / (b[1] - a[1]) / FINE as f64;
            edges.push(Edge { first: first as u32, last: last as u32, x: a[0] - left + (first - from) * step, step, way });
        }
    }
    edges.sort_by_key(|e| e.first);
    let mut next = 0;
    let mut live: Vec<(u32, f64, f64, i32)> = Vec::new();
    let mut acc = vec![0f32; w + 2];
    let right = w as f64;
    for (y, row) in out.a.chunks_exact_mut(w).enumerate() {
        let mut touched = false;
        for k in (y * FINE) as u32..((y + 1) * FINE) as u32 {
            live.retain(|e| e.0 > k);
            while next < edges.len() && edges[next].first <= k {
                let e = &edges[next];
                live.push((e.last, e.x + (k - e.first) as f64 * e.step, e.step, e.way));
                next += 1;
            }
            if live.is_empty() {
                continue;
            }
            touched = true;
            // (Nearly in order already.)
            for i in 1..live.len() {
                let mut j = i;
                while j > 0 && live[j - 1].1 > live[j].1 {
                    live.swap(j - 1, j);
                    j -= 1;
                }
            }
            let mut wind = 0;
            let mut begin = 0.0;
            for e in &mut live {
                let was = if even { wind & 1 != 0 } else { wind != 0 };
                wind += e.3;
                let is = if even { wind & 1 != 0 } else { wind != 0 };
                let x = e.1.clamp(0.0, right);
                if !was && is {
                    begin = x;
                } else if was && !is && x > begin {
                    for (x, sign) in [(begin, 1.0f32), (x, -1.0)] {
                        let i = x as usize;
                        let f = (x - i as f64) as f32;
                        acc[i] += sign * (1.0 - f);
                        acc[i + 1] += sign * f;
                    }
                }
                e.1 += e.2;
            }
        }
        if touched {
            let mut sum = 0f32;
            for (o, a) in row.iter_mut().zip(&acc) {
                sum += a;
                let v = sum / FINE as f32;
                *o = if v > 0.9995 { 1.0 } else if v < 0.0005 { 0.0 } else { v };
            }
            acc.iter_mut().for_each(|a| *a = 0.0);
        }
    }
    out
}

/// A blur with a Gauss curve; for a wide one, three times a mean, as everybody does.
fn blur(m: &mut Mask, sigma: f64) {
    let (w, h) = ((m.area[2] - m.area[0]) as usize, (m.area[3] - m.area[1]) as usize);
    if w == 0 || h == 0 || sigma < 0.05 {
        return;
    }
    let mut line = vec![0f32; w.max(h)];
    let mut out = vec![0f32; w.max(h)];
    let reach = ceil(sigma * 3.0) as usize;
    let kernel: Vec<f32> = (0..=reach).map(|i| exp(-((i * i) as f64) / (2.0 * sigma * sigma)) as f32).collect();
    let whole: f32 = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
    let size = floor(sigma * 3.0 * sqrt(2.0 * PI) / 4.0 + 0.5).max(1.0) as usize;
    let one = |line: &mut [f32], out: &mut [f32]| {
        let n = line.len();
        if line.iter().all(|v| *v == 0.0) {
            return;
        }
        if sigma < 6.0 {
            for i in 0..n {
                let mut v = line[i] * kernel[0];
                for (k, c) in kernel.iter().enumerate().skip(1) {
                    let (a, b) = (if i >= k { line[i - k] } else { 0.0 }, line.get(i + k).copied().unwrap_or(0.0));
                    v += c * (a + b);
                }
                out[i] = v / whole;
            }
            line.copy_from_slice(out);
            return;
        }
        for pass in 0..3 {
            // (With an even size the three means are moved so that together they stay in the middle.)
            let (before, size) = match (size % 2, pass) {
                (1, _) => (size / 2, size),
                (_, 0) => (size / 2, size),
                (_, 1) => (size / 2 - 1, size),
                _ => (size / 2, size + 1),
            };
            let after = size - 1 - before;
            let mut sum: f32 = line.iter().take(after).sum();
            for i in 0..n {
                sum += line.get(i + after).copied().unwrap_or(0.0);
                out[i] = sum / size as f32;
                if i >= before {
                    sum -= line[i - before];
                }
            }
            line.copy_from_slice(out);
        }
    };
    for y in 0..h {
        one(&mut m.a[y * w..(y + 1) * w], &mut out[..w]);
    }
    for x in 0..w {
        for y in 0..h {
            line[y] = m.a[y * w + x];
        }
        one(&mut line[..h], &mut out[..h]);
        for y in 0..h {
            m.a[y * w + x] = line[y];
        }
    }
}

// ---- paints

/// A picture: red, green, blue, alpha, the colours multiplied by the alpha.
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

impl Picture {
    /// From the bytes of an `ImageData` or of a decoded file (not multiplied).
    pub fn new(w: u32, h: u32, rgba: &[u8]) -> Option<Picture> {
        let n = (w as usize).checked_mul(h as usize).filter(|n| *n <= MOST_PIXELS && *n * 4 <= rgba.len())?;
        Some(Picture { w, h, px: rgba.chunks_exact(4).take(n).map(multiplied).collect() })
    }
    /// Not multiplied, as scripts read it.
    pub fn bytes(&self) -> Vec<u8> {
        self.px.iter().flat_map(plain).collect()
    }
    /// The pixels of `area`, which may go past the edges (nothing there).
    pub fn part(&self, x: i32, y: i32, w: u32, h: u32) -> Option<Picture> {
        if (w as usize).checked_mul(h as usize).is_none_or(|n| n > MOST_PIXELS) {
            return None;
        }
        let mut px = vec![[0; 4]; w as usize * h as usize];
        let a = cut([x, y, x.saturating_add_unsigned(w), y.saturating_add_unsigned(h)], [0, 0, self.w as i32, self.h as i32]);
        for row in a[1]..a[3] {
            let (to, from) = ((row - y) as usize * w as usize + (a[0] - x) as usize, row as usize * self.w as usize + a[0] as usize);
            let n = (a[2] - a[0]) as usize;
            px[to..to + n].copy_from_slice(&self.px[from..from + n]);
        }
        Some(Picture { w, h, px })
    }
    /// Half as wide and / or half as high.
    fn half(&self, x: bool, y: bool) -> Picture {
        let (kx, ky) = (1 + x as u32, 1 + y as u32);
        let (w, h) = (self.w.div_ceil(kx), self.h.div_ceil(ky));
        let mut px = Vec::with_capacity(w as usize * h as usize);
        for j in 0..h {
            for i in 0..w {
                let mut sum = [0u32; 4];
                for v in 0..ky {
                    for u in 0..kx {
                        let p = self.px[(j * ky + v).min(self.h - 1) as usize * self.w as usize + (i * kx + u).min(self.w - 1) as usize];
                        (0..4).for_each(|k| sum[k] += p[k] as u32);
                    }
                }
                let n = kx * ky;
                px.push(sum.map(|s| ((s + n / 2) / n) as u8));
            }
        }
        Picture { w, h, px }
    }
}

fn multiplied(p: &[u8]) -> [u8; 4] {
    let a = p[3] as u32;
    let m = |v: u8| ((v as u32 * a + 127) / 255) as u8;
    [m(p[0]), m(p[1]), m(p[2]), p[3]]
}

fn plain(p: &[u8; 4]) -> [u8; 4] {
    let a = p[3] as u32;
    if a == 0 {
        return [0; 4];
    }
    let d = |v: u8| ((v as u32 * 255 + a / 2) / a).min(255) as u8;
    [d(p[0]), d(p[1]), d(p[2]), p[3]]
}

#[derive(Clone)]
pub enum Paint {
    Color(Color),
    Linear { p: [f64; 4], stops: Rc<Vec<(f32, Color)>> },
    Radial { p: [f64; 6], stops: Rc<Vec<(f32, Color)>> },
    /// The angle where it begins, the middle.
    Conic { angle: f64, c: Point, stops: Rc<Vec<(f32, Color)>> },
    Pattern { picture: Rc<Picture>, x: Edge, y: Edge, m: Matrix },
}

/// What is past the edge of a picture.
#[derive(Clone, Copy, PartialEq)]
pub enum Edge {
    /// The picture again.
    Again,
    Nothing,
    /// Its last pixels.
    Last,
}

/// A paint ready to answer for each pixel: the colour there, multiplied by its alpha.
struct Ready<'a> {
    paint: &'a Paint,
    /// From pixels to the units of the paint.
    back: Matrix,
    smooth: bool,
}

const CLEAR: Color = [0.0; 4];

fn over_alpha(c: Color) -> Color {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

fn stop_at(stops: &[(f32, Color)], t: f32) -> Color {
    let i = stops.partition_point(|s| s.0 <= t);
    let Some(after) = stops.get(i) else { return stops.last().map_or(CLEAR, |s| over_alpha(s.1)) };
    let Some(before) = i.checked_sub(1).and_then(|i| stops.get(i)) else { return over_alpha(after.1) };
    let k = (t - before.0) / (after.0 - before.0);
    over_alpha(core::array::from_fn(|c| before.1[c] + (after.1[c] - before.1[c]) * k))
}

impl<'a> Ready<'a> {
    /// `None` = it paints nothing at all.
    fn new(paint: &'a Paint, m: &Matrix, smooth: bool) -> Option<Ready<'a>> {
        let back = match paint {
            Paint::Color(_) => SAME,
            Paint::Pattern { picture, m: own, .. } if picture.w > 0 && picture.h > 0 => inverse(&times(m, own))?,
            Paint::Pattern { .. } => return None,
            Paint::Linear { p, .. } if p[0] == p[2] && p[1] == p[3] => return None,
            Paint::Radial { p, .. } if p[0] == p[3] && p[1] == p[4] && p[2] == p[5] => return None,
            _ => inverse(m)?,
        };
        Some(Ready { paint, back, smooth })
    }
    fn solid(&self) -> Option<Color> {
        if let Paint::Color(c) = self.paint { Some(over_alpha(*c)) } else { None }
    }
    fn at(&self, x: f64, y: f64) -> Color {
        let p = at(&self.back, [x, y]);
        match self.paint {
            Paint::Color(c) => over_alpha(*c),
            Paint::Linear { p: [x0, y0, x1, y1], stops } => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                stop_at(stops, (((p[0] - x0) * dx + (p[1] - y0) * dy) / (dx * dx + dy * dy)) as f32)
            }
            Paint::Conic { angle, c, stops } => {
                let t = (atan2(p[1] - c[1], p[0] - c[0]) - angle) / (2.0 * PI);
                stop_at(stops, (t - floor(t)) as f32)
            }
            Paint::Radial { p: [x0, y0, r0, x1, y1, r1], stops } => {
                // The largest t for which the point is on the circle t, if that has a radius.
                let (dx, dy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                let (px, py) = (p[0] - x0, p[1] - y0);
                let a = dx * dx + dy * dy - dr * dr;
                let b = px * dx + py * dy + r0 * dr;
                let c = px * px + py * py - r0 * r0;
                let good = |t: f64| r0 + t * dr >= 0.0;
                let t = if a.abs() < 1e-9 {
                    if b.abs() < 1e-12 {
                        return CLEAR;
                    }
                    c / (2.0 * b)
                } else {
                    let d = b * b - a * c;
                    if d < 0.0 {
                        return CLEAR;
                    }
                    let s = sqrt(d);
                    let (t1, t2) = ((b + s) / a, (b - s) / a);
                    let (big, small) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
                    if good(big) { big } else { small }
                };
                if !good(t) || !t.is_finite() {
                    return CLEAR;
                }
                stop_at(stops, t as f32)
            }
            Paint::Pattern { picture, x, y, .. } => {
                let (w, h) = (picture.w as i64, picture.h as i64);
                let get = |i: i64, j: i64| -> Option<[u8; 4]> {
                    let one = |i: i64, n: i64, e: Edge| match e {
                        Edge::Again => Some(i.rem_euclid(n)),
                        Edge::Last => Some(i.clamp(0, n - 1)),
                        Edge::Nothing => (0..n).contains(&i).then_some(i),
                    };
                    let (i, j) = (one(i, w, *x)?, one(j, h, *y)?);
                    picture.px.get((j * w + i) as usize).copied()
                };
                let color = |p: Option<[u8; 4]>| p.map_or(CLEAR, |p| p.map(|v| v as f32 / 255.0));
                if !self.smooth {
                    return color(get(floor(p[0] + 1e-9) as i64, floor(p[1] + 1e-9) as i64));
                }
                let (u, v) = (p[0] - 0.5, p[1] - 0.5);
                let (fu, fv) = (floor(u + 1e-9), floor(v + 1e-9));
                let (ku, kv) = (((u - fu) as f32).max(0.0), ((v - fv) as f32).max(0.0));
                let (i, j) = (fu as i64, fv as i64);
                if ku < 1e-5 && kv < 1e-5 {
                    return color(get(i, j));
                }
                let (a, b, c, d) = (color(get(i, j)), color(get(i + 1, j)), color(get(i, j + 1)), color(get(i + 1, j + 1)));
                core::array::from_fn(|k| (a[k] * (1.0 - ku) + b[k] * ku) * (1.0 - kv) + (c[k] * (1.0 - ku) + d[k] * ku) * kv)
            }
        }
    }
}

// ---- compositing (Compositing and Blending Level 1)

/// In the order in which the prelude numbers them.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum Mode {
    SourceOver,
    SourceIn,
    SourceOut,
    SourceAtop,
    DestinationOver,
    DestinationIn,
    DestinationOut,
    DestinationAtop,
    Lighter,
    Copy,
    Xor,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Clear,
}

const MODES: [Mode; 27] = {
    use Mode::*;
    [
        SourceOver, SourceIn, SourceOut, SourceAtop, DestinationOver, DestinationIn, DestinationOut, DestinationAtop, Lighter, Copy, Xor, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge,
        ColorBurn, HardLight, SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity, Clear,
    ]
};

impl Mode {
    pub fn number(n: usize) -> Mode {
        MODES.get(n).copied().unwrap_or(Mode::SourceOver)
    }
    /// Does it change the picture also where nothing is drawn?
    fn everywhere(self) -> bool {
        matches!(self, Mode::SourceIn | Mode::SourceOut | Mode::DestinationIn | Mode::DestinationAtop | Mode::Copy | Mode::Clear)
    }
    /// Both colours are multiplied by their alpha; so is the answer.
    fn mix(self, s: Color, d: Color) -> Color {
        let (sa, da) = (s[3], d[3]);
        let sum = |fs: f32, fd: f32| core::array::from_fn(|k| (s[k] * fs + d[k] * fd).min(1.0));
        match self {
            Mode::SourceOver => sum(1.0, 1.0 - sa),
            Mode::SourceIn => sum(da, 0.0),
            Mode::SourceOut => sum(1.0 - da, 0.0),
            Mode::SourceAtop => sum(da, 1.0 - sa),
            Mode::DestinationOver => sum(1.0 - da, 1.0),
            Mode::DestinationIn => sum(0.0, sa),
            Mode::DestinationOut => sum(0.0, 1.0 - sa),
            Mode::DestinationAtop => sum(1.0 - da, sa),
            Mode::Lighter => sum(1.0, 1.0),
            Mode::Copy => s,
            Mode::Clear => CLEAR,
            Mode::Xor => sum(1.0 - da, 1.0 - sa),
            _ => {
                let un = |c: Color| if c[3] > 0.0 { [c[0] / c[3], c[1] / c[3], c[2] / c[3]] } else { [0.0; 3] };
                let (cs, cb) = (un(s), un(d));
                let b = self.blend(cb, cs);
                let mut out = [0.0, 0.0, 0.0, sa + da - sa * da];
                for k in 0..3 {
                    out[k] = (s[k] * (1.0 - da) + d[k] * (1.0 - sa) + sa * da * b[k]).clamp(0.0, 1.0);
                }
                out
            }
        }
    }
    /// `b` = what is below, `s` = what comes over it.
    fn blend(self, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
        let each = |f: fn(f32, f32) -> f32| core::array::from_fn(|k| f(b[k], s[k]));
        fn screen(b: f32, s: f32) -> f32 {
            b + s - b * s
        }
        fn hard(b: f32, s: f32) -> f32 {
            if s <= 0.5 { b * 2.0 * s } else { screen(b, 2.0 * s - 1.0) }
        }
        match self {
            Mode::Multiply => each(|b, s| b * s),
            Mode::Screen => each(screen),
            Mode::Overlay => each(|b, s| hard(s, b)),
            Mode::Darken => each(f32::min),
            Mode::Lighten => each(f32::max),
            Mode::ColorDodge => each(|b, s| if b <= 0.0 { 0.0 } else if s >= 1.0 { 1.0 } else { (b / (1.0 - s)).min(1.0) }),
            Mode::ColorBurn => each(|b, s| if b >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - b) / s).min(1.0) }),
            Mode::HardLight => each(hard),
            Mode::SoftLight => each(|b, s| {
                if s <= 0.5 {
                    b - (1.0 - 2.0 * s) * b * (1.0 - b)
                } else {
                    let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { sqrt(b as f64) as f32 };
                    b + (2.0 * s - 1.0) * (d - b)
                }
            }),
            Mode::Difference => each(|b, s| (b - s).abs()),
            Mode::Exclusion => each(|b, s| b + s - 2.0 * b * s),
            Mode::Hue => light_of(with_saturation(s, saturation(b)), light(b)),
            Mode::Saturation => light_of(with_saturation(b, saturation(s)), light(b)),
            Mode::Color => light_of(s, light(b)),
            Mode::Luminosity => light_of(b, light(s)),
            _ => s,
        }
    }
}

fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn light_of(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - light(c);
    let c = c.map(|v| v + d);
    let l = light(c);
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|v| {
        let v = if n < 0.0 { l + (v - l) * l / (l - n) } else { v };
        if x > 1.0 { l + (v - l) * (1.0 - l) / (x - l) } else { v }
    })
}
fn saturation(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}
fn with_saturation(c: [f32; 3], s: f32) -> [f32; 3] {
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if x > n { c.map(|v| (v - n) * s / (x - n)) } else { [0.0; 3] }
}

// ---- filters (Filter Effects Module Level 1, the functions)

pub enum Effect {
    /// How soft (the sigma of the Gauss curve).
    Blur(f64),
    /// Each new part (red, green, blue, alpha) from the four old ones and 1; the colours not multiplied.
    Colors([f32; 20]),
    Shadow(Color, Point, f64),
}

/// A picture of its own, with what is drawn: the colours multiplied by the alpha.
struct Layer {
    area: Area,
    px: Vec<Color>,
}

impl Layer {
    fn at(&self, x: i32, y: i32) -> Color {
        if x < self.area[0] || x >= self.area[2] || y < self.area[1] || y >= self.area[3] {
            return CLEAR;
        }
        self.px[(y - self.area[1]) as usize * (self.area[2] - self.area[0]) as usize + (x - self.area[0]) as usize]
    }
    fn part(&self, k: usize) -> Mask {
        Mask { area: self.area, a: self.px.iter().map(|p| p[k]).collect() }
    }
    fn apply(&mut self, e: &Effect) {
        match e {
            Effect::Blur(sigma) => {
                for k in 0..4 {
                    let mut m = self.part(k);
                    blur(&mut m, *sigma);
                    self.px.iter_mut().zip(m.a).for_each(|(p, v)| p[k] = v);
                }
            }
            Effect::Colors(m) => {
                for p in &mut self.px {
                    let c = if p[3] > 0.0 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3], 1.0] } else { [0.0, 0.0, 0.0, 0.0, 1.0] };
                    *p = over_alpha(core::array::from_fn(|r| (0..5).map(|k| m[r * 5 + k] * c[k]).sum::<f32>().clamp(0.0, 1.0)));
                }
            }
            Effect::Shadow(color, by, sigma) => {
                let mut m = self.part(3);
                blur(&mut m, *sigma);
                let under = Layer { area: self.area, px: m.a.iter().map(|a| over_alpha([color[0], color[1], color[2], color[3] * a])).collect() };
                let (dx, dy) = (floor(by[0] + 0.5) as i32, floor(by[1] + 0.5) as i32);
                let w = (self.area[2] - self.area[0]) as usize;
                for (i, p) in self.px.iter_mut().enumerate() {
                    let (x, y) = (self.area[0] + (i % w) as i32, self.area[1] + (i / w) as i32);
                    *p = Mode::SourceOver.mix(*p, under.at(x - dx, y - dy));
                }
            }
        }
    }
}

// ---- the canvas

#[derive(Clone, Default)]
struct Clip {
    /// `None` = everything.
    area: Option<Area>,
    /// How much of each pixel of `area` is in it; `None` = all.
    part: Option<Rc<Mask>>,
}

impl Clip {
    fn row(&self, y: i32) -> Option<&[f32]> {
        self.part.as_ref().map(|m| m.row(y))
    }
}

#[derive(Clone)]
pub struct State {
    pub m: Matrix,
    pub fill: Paint,
    pub stroke: Paint,
    pub alpha: f32,
    pub mode: Mode,
    pub pen: Pen,
    /// Colour, how far, how soft.
    pub shadow: (Color, Point, f64),
    pub smooth: bool,
    pub filter: Rc<Vec<Effect>>,
    clip: Clip,
}

impl Default for State {
    fn default() -> State {
        let black = Paint::Color([0.0, 0.0, 0.0, 1.0]);
        State { m: SAME, fill: black.clone(), stroke: black, alpha: 1.0, mode: Mode::SourceOver, pen: Pen::default(), shadow: (CLEAR, [0.0, 0.0], 0.0), smooth: true, filter: Rc::default(), clip: Clip::default() }
    }
}

pub struct Canvas {
    pub picture: Picture,
    pub now: State,
    saved: Vec<State>,
    pub path: Path,
    /// Nothing is ever transparent (`getContext('2d', { alpha: false })`).
    opaque: bool,
    /// Drawn on since the page engine last asked.
    pub changed: bool,
    /// Pixels looked at since `worked` was last asked.
    work: usize,
}

impl Canvas {
    pub fn new(w: u32, h: u32, opaque: bool) -> Canvas {
        let mut c = Canvas { picture: Picture { w: 0, h: 0, px: Vec::new() }, now: State::default(), saved: Vec::new(), path: Path::default(), opaque, changed: true, work: 0 };
        c.reset(w, h);
        c
    }
    /// Everything from the beginning. (One that is too large stays without pixels: drawing on it does nothing.)
    pub fn reset(&mut self, w: u32, h: u32) {
        let n = (w as usize).checked_mul(h as usize).filter(|n| *n <= MOST_PIXELS).unwrap_or(0);
        self.picture = Picture { w: if n == 0 { 0 } else { w }, h: if n == 0 { 0 } else { h }, px: vec![[0, 0, 0, if self.opaque { 255 } else { 0 }]; n] };
        self.now = State::default();
        self.saved.clear();
        self.path = Path::default();
        self.changed = true;
    }
    /// Only the pixels go away (`transferToImageBitmap`).
    pub fn empty(&mut self) {
        let clear = [0, 0, 0, if self.opaque { 255 } else { 0 }];
        self.picture.px.iter_mut().for_each(|p| *p = clear);
        self.changed = true;
    }
    /// How much work the last drawing was.
    pub fn worked(&mut self) -> f64 {
        core::mem::take(&mut self.work) as f64
    }
    /// One number of the state; the kinds are those of 87-canvas.js.
    pub fn set(&mut self, what: u8, v: f64) {
        let s = &mut self.now;
        match what {
            0 => s.alpha = v as f32,
            1 => s.mode = Mode::number(v as usize),
            2 => s.pen.width = v,
            3 => s.pen.cap = [Cap::Butt, Cap::Round, Cap::Square][(v as usize).min(2)],
            4 => s.pen.join = [Join::Miter, Join::Round, Join::Bevel][(v as usize).min(2)],
            5 => s.pen.miter = v,
            6 => s.pen.dash_at = v,
            _ => s.smooth = v != 0.0,
        }
    }
    pub fn save(&mut self) {
        if self.saved.len() < 10_000 {
            self.saved.push(self.now.clone());
        }
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.saved.pop() {
            self.now = s;
        }
    }
    fn area(&self) -> Area {
        [0, 0, self.picture.w as i32, self.picture.h as i32]
    }
    fn allowed(&self) -> Area {
        self.now.clip.area.map_or(self.area(), |c| cut(c, self.area()))
    }
    /// The path of now, or another one, in pixels.
    fn shape(&self, other: Option<&Path>) -> Path {
        match other {
            None => self.path.clone(),
            Some(p) => {
                let mut out = Path::default();
                out.add_path(p, &self.now.m);
                out
            }
        }
    }
    pub fn clip(&mut self, other: Option<&Path>, even: bool) {
        let m = mask(&self.shape(other).polygons(), even, self.allowed());
        self.clip_to(m);
    }
    fn clip_to(&mut self, mut m: Mask) {
        let w = (m.area[2] - m.area[0]) as usize;
        if let Some(old) = &self.now.clip.part {
            for (i, v) in m.a.iter_mut().enumerate() {
                let (x, y) = (m.area[0] + (i % w) as i32, m.area[1] + (i / w) as i32);
                *v *= old.row(y).get((x - old.area[0]) as usize).copied().unwrap_or(0.0);
            }
        }
        let whole = m.a.iter().all(|v| *v == 1.0);
        self.now.clip = Clip { area: Some(m.area), part: (!whole).then(|| Rc::new(m)) };
    }
    pub fn fill(&mut self, other: Option<&Path>, even: bool) {
        let p = self.shape(other).polygons();
        self.draw(&p, even, false);
    }
    pub fn stroke(&mut self, other: Option<&Path>) {
        let m = self.now.m;
        let p = match other {
            Some(p) => stroke(p, &self.now.pen, &m),
            None => {
                let Some(i) = inverse(&m) else { return };
                let mut own = Path::default();
                own.add_path(&self.path, &i);
                stroke(&own, &self.now.pen, &m)
            }
        };
        self.draw(&p, false, true);
    }
    pub fn in_stroke(&self, other: Option<&Path>, p: Point) -> bool {
        let m = self.now.m;
        let own;
        let path = match other {
            Some(p) => p,
            None => {
                let Some(i) = inverse(&m) else { return false };
                let mut x = Path::default();
                x.add_path(&self.path, &i);
                own = x;
                &own
            }
        };
        inside(&stroke(path, &self.now.pen, &m), p, false)
    }
    pub fn in_path(&self, other: Option<&Path>, p: Point, even: bool) -> bool {
        let m = &self.now.m;
        m[0] * m[3] - m[1] * m[2] != 0.0 && self.shape(other).holds(p, even)
    }
    pub fn rect(&mut self, how: u8, x: f64, y: f64, w: f64, h: f64) {
        let mut p = Path::default();
        match how {
            0 | 1 => {
                if w == 0.0 || h == 0.0 {
                    return;
                }
                p.rect(&self.now.m, x, y, w, h);
                if how == 1 {
                    return self.draw(&p.polygons(), false, false);
                }
                // Clearing looks only at the clip.
                let m = mask(&p.polygons(), false, self.allowed());
                let clear = if self.opaque { [0.0, 0.0, 0.0, 1.0] } else { CLEAR };
                self.change(m.area, |x, y, d| {
                    let c = m.row(y)[(x - m.area[0]) as usize];
                    core::array::from_fn(|k| d[k] + (clear[k] - d[k]) * c)
                });
            }
            _ => {
                if w == 0.0 && h == 0.0 {
                    return;
                }
                if w == 0.0 || h == 0.0 {
                    p.move_to([x, y]);
                    p.line_to([x + w, y + h]);
                    p.close();
                } else {
                    p.rect(&SAME, x, y, w, h);
                }
                let l = stroke(&p, &self.now.pen, &self.now.m);
                self.draw(&l, false, true);
            }
        }
    }
    /// The rectangle `s` of `picture` in the rectangle `d`.
    pub fn image(&mut self, picture: &Picture, mut s: [f64; 4], mut d: [f64; 4]) {
        for r in [&mut s, &mut d] {
            for k in 0..2 {
                if r[k + 2] < 0.0 {
                    r[k] += r[k + 2];
                    r[k + 2] = -r[k + 2];
                }
            }
        }
        // Only what is in the picture.
        let size = [picture.w as f64, picture.h as f64];
        let old = s;
        for k in 0..2 {
            let end = (s[k] + s[k + 2]).min(size[k]);
            s[k] = s[k].max(0.0);
            s[k + 2] = end - s[k];
            if !(s[k + 2] > 0.0) {
                return;
            }
            let scale = d[k + 2] / old[k + 2];
            d[k] += (s[k] - old[k]) * scale;
            d[k + 2] = s[k + 2] * scale;
        }
        if d[2] == 0.0 || d[3] == 0.0 {
            return;
        }
        let (x0, y0) = (floor(s[0]), floor(s[1]));
        let (w, h) = (ceil(s[0] + s[2]) - x0, ceil(s[1] + s[3]) - y0);
        let Some(mut part) = picture.part(x0 as i32, y0 as i32, w as u32, h as u32) else { return };
        let (mut kx, mut ky) = (d[2] / s[2], d[3] / s[3]);
        let ox = d[0] - (s[0] - x0) * kx;
        let oy = d[1] - (s[1] - y0) * ky;
        let m = self.now.m;
        // Much smaller than it is: halves first, so that no pixel is forgotten.
        if self.now.smooth {
            let (lx, ly) = (length(m[0], m[1]), length(m[2], m[3]));
            loop {
                let (x, y) = (kx * lx < 0.5 && part.w > 1, ky * ly < 0.5 && part.h > 1);
                if !x && !y {
                    break;
                }
                part = part.half(x, y);
                if x {
                    kx *= 2.0;
                }
                if y {
                    ky *= 2.0;
                }
            }
        }
        let mut p = Path::default();
        p.rect(&m, d[0], d[1], d[2], d[3]);
        let paint = Paint::Pattern { picture: Rc::new(part), x: Edge::Last, y: Edge::Last, m: [kx, 0.0, 0.0, ky, ox, oy] };
        self.paint(&p.polygons(), false, &paint);
    }
    fn draw(&mut self, polygons: &[Vec<Point>], even: bool, stroke: bool) {
        let paint = if stroke { self.now.stroke.clone() } else { self.now.fill.clone() };
        self.paint(polygons, even, &paint);
    }
    fn paint(&mut self, polygons: &[Vec<Point>], even: bool, paint: &Paint) {
        let (m, smooth, alpha) = (self.now.m, self.now.smooth, self.now.alpha);
        let Some(ready) = Ready::new(paint, &m, smooth) else { return };
        if !self.now.filter.is_empty() {
            return self.paint_filtered(polygons, even, &ready, alpha);
        }
        let (color, [sx, sy], soft) = self.now.shadow;
        if color[3] > 0.0 && (soft > 0.0 || sx != 0.0 || sy != 0.0) {
            // (A wider one than that is all the same colour anyway.)
            let sigma = (soft / 2.0).min(250.0);
            let reach = if soft > 0.0 { ceil(sigma * 3.0) as i32 + 1 } else { 0 };
            let a = self.allowed();
            let moved: Vec<Vec<Point>> = polygons.iter().map(|l| l.iter().map(|p| [p[0] + sx, p[1] + sy]).collect()).collect();
            let near = mask(&moved, even, [a[0] - reach, a[1] - reach, a[2] + reach, a[3] + reach]);
            // Room around it for what the blur spreads.
            let area = cut([near.area[0] - reach, near.area[1] - reach, near.area[2] + reach, near.area[3] + reach], [a[0] - reach, a[1] - reach, a[2] + reach, a[3] + reach]);
            let w = (area[2] - area[0]) as usize;
            let mut wide = Mask { area, a: vec![0.0; w * (area[3] - area[1]) as usize] };
            let solid = ready.solid();
            for y in near.area[1]..near.area[3] {
                for (i, c) in near.row(y).iter().enumerate().filter(|(_, c)| **c > 0.0) {
                    let x = near.area[0] + i as i32;
                    let own = solid.map_or_else(|| ready.at(x as f64 + 0.5 - sx, y as f64 + 0.5 - sy)[3], |s| s[3]);
                    wide.a[(y - area[1]) as usize * w + (x - area[0]) as usize] = c * own * alpha;
                }
            }
            blur(&mut wide, sigma);
            self.work += wide.a.len() * 4;
            let shade = Paint::Color(color);
            if let Some(r) = Ready::new(&shade, &SAME, false) {
                self.compose(&wide, &r, 1.0);
            }
        }
        let m = mask(polygons, even, self.allowed());
        self.compose(&m, &ready, alpha);
    }
    fn paint_filtered(&mut self, polygons: &[Vec<Point>], even: bool, paint: &Ready, alpha: f32) {
        let a = self.allowed();
        let effects = self.now.filter.clone();
        let (color, [sx, sy], soft) = self.now.shadow;
        let shadow = color[3] > 0.0 && (soft > 0.0 || sx != 0.0 || sy != 0.0);
        // How far something outside of the canvas may still be seen on it.
        let mut reach = effects.iter().map(|e| match e {
            Effect::Blur(s) => s * 3.0 + 1.0,
            Effect::Colors(_) => 0.0,
            Effect::Shadow(_, p, s) => s * 3.0 + 1.0 + p[0].abs().max(p[1].abs()),
        }).sum::<f64>();
        if shadow {
            reach += soft * 1.5 + 1.0 + sx.abs().max(sy.abs());
        }
        let reach = ceil(reach).min(2000.0) as i32;
        let wide = [a[0] - reach, a[1] - reach, a[2] + reach, a[3] + reach];
        let m = mask(polygons, even, wide);
        let area = cut([m.area[0] - reach, m.area[1] - reach, m.area[2] + reach, m.area[3] + reach], wide);
        let w = (area[2] - area[0]) as usize;
        let mut l = Layer { area, px: vec![CLEAR; w * (area[3] - area[1]) as usize] };
        self.work += l.px.len() * 4 * (1 + effects.len());
        for y in m.area[1]..m.area[3] {
            for (i, c) in m.row(y).iter().enumerate().filter(|(_, c)| **c > 0.0) {
                let x = m.area[0] + i as i32;
                l.px[(y - area[1]) as usize * w + (x - area[0]) as usize] = paint.at(x as f64 + 0.5, y as f64 + 0.5).map(|v| v * c);
            }
        }
        for e in effects.iter() {
            l.apply(e);
        }
        if shadow {
            let mut under = Layer { area, px: vec![CLEAR; l.px.len()] };
            for (i, p) in under.px.iter_mut().enumerate() {
                let (x, y) = (area[0] + (i % w) as i32, area[1] + (i / w) as i32);
                p[3] = l.at(x - floor(sx + 0.5) as i32, y - floor(sy + 0.5) as i32)[3];
            }
            let mut s = under.part(3);
            blur(&mut s, (soft / 2.0).min(250.0));
            under.px.iter_mut().zip(s.a).for_each(|(p, k)| *p = over_alpha([color[0], color[1], color[2], color[3] * k]));
            self.put_layer(&under, alpha);
        }
        self.put_layer(&l, alpha);
    }
    fn put_layer(&mut self, l: &Layer, alpha: f32) {
        let (mode, opaque) = (self.now.mode, self.opaque);
        let area = if mode.everywhere() { self.allowed() } else { cut(l.area, self.allowed()) };
        self.change(area, |x, y, d| {
            let mut out = mode.mix(l.at(x, y).map(|v| v * alpha), d);
            if opaque {
                out[3] = 1.0;
            }
            out
        });
    }
    fn compose(&mut self, m: &Mask, paint: &Ready, alpha: f32) {
        let mode = self.now.mode;
        let solid = paint.solid().map(|c| c.map(|v| v * alpha));
        let area = if mode.everywhere() { self.allowed() } else { cut(m.area, self.allowed()) };
        self.work += (area[2] - area[0]) as usize * (area[3] - area[1]) as usize;
        // The usual case, quickly.
        if let (Some(c), Mode::SourceOver, None) = (solid, mode, &self.now.clip.part) {
            let full = c[3] >= 1.0;
            let whole = c.map(byte);
            let w = self.picture.w as usize;
            for y in area[1]..area[3] {
                let cov = &m.row(y)[(area[0] - m.area[0]) as usize..(area[2] - m.area[0]) as usize];
                let i = y as usize * w;
                for (d, k) in self.picture.px[i + area[0] as usize..i + area[2] as usize].iter_mut().zip(cov) {
                    if *k >= 1.0 && full {
                        *d = whole;
                    } else if *k > 0.0 {
                        let rest = 1.0 - c[3] * k;
                        *d = core::array::from_fn(|j| byte(c[j] * k + d[j] as f32 / 255.0 * rest));
                    }
                }
            }
            self.changed = true;
            return;
        }
        let opaque = self.opaque;
        self.change(area, |x, y, d| {
            let cov = if (m.area[0]..m.area[2]).contains(&x) && (m.area[1]..m.area[3]).contains(&y) { m.row(y)[(x - m.area[0]) as usize] } else { 0.0 };
            if cov == 0.0 && !mode.everywhere() {
                return d;
            }
            let s = if cov == 0.0 { CLEAR } else { solid.unwrap_or_else(|| paint.at(x as f64 + 0.5, y as f64 + 0.5).map(|v| v * alpha)).map(|v| v * cov) };
            let mut out = mode.mix(s, d);
            if opaque {
                out[3] = 1.0;
            }
            out
        });
    }
    /// Every pixel of `area` becomes what `f` says, as far as the clip lets it.
    fn change(&mut self, area: Area, mut f: impl FnMut(i32, i32, Color) -> Color) {
        let w = self.picture.w as usize;
        let clip = self.now.clip.clone();
        let left = clip.area.map_or(0, |a| a[0]);
        for y in area[1]..area[3] {
            let part = clip.row(y);
            for x in area[0]..area[2] {
                let k = part.map_or(1.0, |r| r.get((x - left) as usize).copied().unwrap_or(0.0));
                if k == 0.0 {
                    continue;
                }
                let Some(p) = self.picture.px.get_mut(y as usize * w + x as usize) else { continue };
                let d = p.map(|v| v as f32 / 255.0);
                let n = f(x, y, d);
                *p = core::array::from_fn(|j| byte(d[j] + (n[j] - d[j]) * k));
            }
        }
        self.changed = true;
    }
    /// `putImageData`: the pixels themselves, whatever the state is. `dirty` = the part of `data` that counts.
    pub fn put(&mut self, data: &[u8], w: i32, h: i32, x: i32, y: i32, dirty: Area) {
        let d = cut(dirty, [0, 0, w, h]);
        let to = cut([d[0].saturating_add(x), d[1].saturating_add(y), d[2].saturating_add(x), d[3].saturating_add(y)], self.area());
        if to[2] <= to[0] {
            return;
        }
        for j in to[1]..to[3] {
            for i in to[0]..to[2] {
                let k = ((j - y) as usize * w as usize + (i - x) as usize) * 4;
                let Some(from) = data.get(k..k + 4) else { return };
                let mut p = multiplied(from);
                if self.opaque {
                    p[3] = 255;
                }
                self.picture.px[j as usize * self.picture.w as usize + i as usize] = p;
            }
        }
        self.changed = true;
    }
}

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

/// All that the scripts of a page draw on and with, by number.
#[derive(Default)]
pub struct Drawings {
    pub canvases: BTreeMap<u32, Canvas>,
    pub pictures: BTreeMap<u32, Rc<Picture>>,
    pub paths: BTreeMap<u32, Path>,
    /// The WebGL contexts, by the number of their canvas.
    pub gls: BTreeMap<u32, alloc::boxed::Box<crate::webgl::Gl>>,
    /// The paths of SVG elements measured last, by their text.
    pub traces: Vec<(alloc::string::String, Path, Option<crate::traseu::Measured>)>,
    /// The VP8 encoders of the recorders filming canvases (MediaRecorder), by recorder.
    pub films: BTreeMap<u32, cyber_media::vp8::Encoder>,
    last: u32,
}

impl Drawings {
    pub fn number(&mut self) -> u32 {
        self.last += 1;
        self.last
    }
    pub fn keep(&mut self, p: Picture) -> u32 {
        let n = self.number();
        self.pictures.insert(n, Rc::new(p));
        n
    }
}

/// A JPEG file (`cyber_media::jpeg`): the picture put on black, as HTML asks of types without transparency
/// (the multiplied colours are that already). Too big for JPEG = PNG; `None` then says so.
pub fn jpeg(p: &Picture, quality: f64) -> Option<Vec<u8>> {
    let rgb: Vec<u8> = p.px.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
    cyber_media::jpeg::encode(p.w, p.h, &rgb, quality)
}

/// A picture of a file this engine decodes itself (JPEG); `None` = the host's.
pub fn own_picture(b: &[u8]) -> Option<Picture> {
    let j = cyber_media::jpeg::decode(b, MOST_PIXELS)?;
    Picture::new(j.w, j.h, &j.rgba)
}

/// A PNG file (PNG 1.2, RFC 1950, RFC 1951: one block with the fixed codes).
pub fn png(p: &Picture) -> Vec<u8> {
    let mut raw = Vec::with_capacity(p.px.len() * 4 + p.h as usize);
    let w = p.w as usize;
    // Each row as the difference from the one above.
    let mut above = vec![[0u8; 4]; w];
    for row in p.px.chunks_exact(w.max(1)) {
        raw.push(2);
        for (x, a) in row.iter().zip(&mut above) {
            let v = plain(x);
            raw.extend((0..4).map(|k| v[k].wrapping_sub(a[k])));
            *a = v;
        }
    }
    let mut out: Vec<u8> = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut head = Vec::new();
    head.extend(p.w.to_be_bytes());
    head.extend(p.h.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    let mut data = vec![0x78, 0x01];
    data.extend(deflate(&raw));
    let (mut a, mut b) = (1u32, 0u32);
    for part in raw.chunks(5000) {
        for v in part {
            a += *v as u32;
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    data.extend((b << 16 | a).to_be_bytes());
    for (name, body) in [(b"IHDR", &head), (b"IDAT", &data), (b"IEND", &Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(name);
        out.extend(body);
        let sum = crc(&out[from..]);
        out.extend(sum.to_be_bytes());
    }
    out
}

fn crc(b: &[u8]) -> u32 {
    let table: [u32; 256] = core::array::from_fn(|n| (0..8).fold(n as u32, |c, _| if c & 1 == 1 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 }));
    !b.iter().fold(!0u32, |c, v| table[((c ^ *v as u32) & 255) as usize] ^ c >> 8)
}

fn deflate(b: &[u8]) -> Vec<u8> {
    struct Out {
        bytes: Vec<u8>,
        hold: u64,
        n: u32,
    }
    impl Out {
        fn bits(&mut self, v: u32, n: u32) {
            self.hold |= (v as u64) << self.n;
            self.n += n;
            while self.n >= 8 {
                self.bytes.push(self.hold as u8);
                self.hold >>= 8;
                self.n -= 8;
            }
        }
        /// A Huffman code goes with its first bit first.
        fn code(&mut self, v: u32, n: u32) {
            self.bits(v.reverse_bits() >> (32 - n), n);
        }
        fn symbol(&mut self, s: u32) {
            match s {
                0..=143 => self.code(0x30 + s, 8),
                144..=255 => self.code(0x190 + s - 144, 9),
                256..=279 => self.code(s - 256, 7),
                _ => self.code(0xc0 + s - 280, 8),
            }
        }
    }
    // (first value, extra bits) of the lengths 257… and of the distances 0…
    const LONG: [(u32, u32); 29] = [
        (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4),
        (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
    ];
    const FAR: [(u32, u32); 30] = [
        (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9),
        (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13),
    ];
    let mut o = Out { bytes: Vec::new(), hold: 0, n: 0 };
    o.bits(1, 1);
    o.bits(1, 2);
    // Where three bytes like these were last seen.
    let mut seen = vec![u32::MAX; 1 << 14];
    let mut i = 0;
    while i < b.len() {
        let mut best = 0;
        let mut back = 0;
        if i + 3 <= b.len() {
            let h = (b[i] as u32 | (b[i + 1] as u32) << 8 | (b[i + 2] as u32) << 16).wrapping_mul(0x9E37_79B1) >> 18;
            let j = seen[h as usize] as usize;
            seen[h as usize] = i as u32;
            if j < i && i - j <= 32768 {
                best = b[i..].iter().zip(&b[j..]).take(258).take_while(|(x, y)| x == y).count();
                back = i - j;
            }
        }
        if best >= 3 {
            let k = LONG.iter().rposition(|l| l.0 <= best as u32).unwrap_or(0);
            o.symbol(257 + k as u32);
            o.bits(best as u32 - LONG[k].0, LONG[k].1);
            let k = FAR.iter().rposition(|l| l.0 <= back as u32).unwrap_or(0);
            o.code(k as u32, 5);
            o.bits(back as u32 - FAR[k].0, FAR[k].1);
            i += best;
        } else {
            o.symbol(b[i] as u32);
            i += 1;
        }
    }
    o.symbol(256);
    o.bits(0, 7);
    o.bytes
}
