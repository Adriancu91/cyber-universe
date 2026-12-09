//! The rasterizer: an outline of lines and quadratic curves becomes an 8-bit coverage bitmap with smooth edges.
//!
//! Every edge adds, to the cells it crosses, the signed area it sweeps (positive going down, negative going up);
//! summing a row from left to right then gives, for each pixel, the winding number integrated over the pixel's
//! area. Coverage is that number's absolute value clamped to 1, which is the non-zero rule with exact area
//! anti-aliasing for every pixel an edge does not cross twice. (The signed-area accumulation idea is the classic
//! one of scanline renderers; this code is our own.)

use super::ttf::Seg;
use alloc::{vec, vec::Vec};

/// A rendered glyph: `w` × `h` coverage values (0 = empty, 255 = full), row by row. The top-left pixel sits
/// at (`left`, `-top`) from the pen position on the baseline (y going down), so `top` is the rows above it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bitmap {
    pub left: i32,
    pub top: i32,
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Bitmap {
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.data[y * self.w + x]
    }
}

/// How to place an outline: `scale` pixels per font unit, the pen's fractional x offset, a slant (x moves by
/// `skew` × height, for a made-up italic) and `embolden` pixels of extra thickness (for a made-up bold).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub scale: f32,
    pub dx: f32,
    pub skew: f32,
    pub embolden: f32,
}

/// Accumulation buffer for one bitmap.
struct Acc {
    w: usize,
    h: usize,
    cells: Vec<f32>,
}

impl Acc {
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        if y0 == y1 {
            return;
        }
        let (dir, xa, ya, xb, yb) = if y0 < y1 { (1.0, x0, y0, x1, y1) } else { (-1.0, x1, y1, x0, y0) };
        let dxdy = (xb - xa) / (yb - ya);
        let ystart = ya.max(0.0);
        let yend = yb.min(self.h as f32);
        if ystart >= yend {
            return;
        }
        let mut y = ystart;
        let mut row = ystart as usize;
        while y < yend && row < self.h {
            let ny = ((row + 1) as f32).min(yend);
            let (rx0, rx1) = (xa + (y - ya) * dxdy, xa + (ny - ya) * dxdy);
            self.row_piece(row, rx0, rx1, (ny - y) * dir);
            y = ny;
            row += 1;
        }
    }

    /// Adds a piece of edge inside one row, going from x `xa` to `xb` while sweeping `dy` (signed) of height.
    fn row_piece(&mut self, row: usize, xa: f32, xb: f32, dy: f32) {
        let base = row * (self.w + 2);
        let lim = self.w as f32;
        let (l, r) = if xa < xb { (xa, xb) } else { (xb, xa) };
        let (l, r) = (l.clamp(0.0, lim), r.clamp(0.0, lim));
        let first = l as usize;
        let last = r as usize;
        if first == last || r - l < 1e-6 {
            let mid = (l + r) * 0.5 - first as f32;
            self.cells[base + first] += dy * (1.0 - mid);
            self.cells[base + first + 1] += dy * mid;
            return;
        }
        let span = r - l;
        for c in first..=last.min(self.w) {
            let cl = l.max(c as f32);
            let cr = r.min((c + 1) as f32);
            if cr <= cl {
                continue;
            }
            let part = dy * (cr - cl) / span;
            let mid = (cl + cr) * 0.5 - c as f32;
            self.cells[base + c] += part * (1.0 - mid);
            self.cells[base + c + 1] += part * mid;
        }
    }

    fn quad(&mut self, x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32) {
        // Enough straight pieces that none strays more than ~1/8 px from the curve.
        let (ex, ey) = (x0 - 2.0 * cx + x1, y0 - 2.0 * cy + y1);
        let dd = libm_sqrt(ex * ex + ey * ey);
        let n = (libm_sqrt(dd * 2.0) as usize + 1).min(64);
        let (mut px, mut py) = (x0, y0);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let x = u * u * x0 + 2.0 * u * t * cx + t * t * x1;
            let y = u * u * y0 + 2.0 * u * t * cy + t * t * y1;
            self.line(px, py, x, y);
            (px, py) = (x, y);
        }
    }

    fn finish(self) -> Vec<u8> {
        self.finish_rule(false)
    }

    /// The coverage of each pixel: the winding number clamped to 1 (non-zero), or folded so that odd windings are
    /// inside and even ones outside (even-odd).
    fn finish_rule(self, even_odd: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h);
        for row in 0..self.h {
            let mut sum = 0.0f32;
            for c in 0..self.w {
                sum += self.cells[row * (self.w + 2) + c];
                let v = if even_odd {
                    let f = sum.abs() % 2.0;
                    if f <= 1.0 { f } else { 2.0 - f }
                } else {
                    sum.abs().min(1.0)
                };
                out.push((v * 255.0 + 0.5) as u8);
            }
        }
        out
    }
}

pub(crate) fn libm_sqrt(v: f32) -> f32 {
    // `f32::sqrt` is not in core; Newton's method is plenty for a piece count.
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = if v > 1.0 { v } else { 1.0 };
    for _ in 0..12 {
        x = 0.5 * (x + v / x);
    }
    x
}

/// The coverage of closed outlines given as straight edges (x0, y0, x1, y1) in pixels (y down) over a `w` × `h`
/// bitmap; edges may lie partly outside it.
pub fn coverage(lines: &[(f32, f32, f32, f32)], w: usize, h: usize, even_odd: bool) -> Vec<u8> {
    let mut acc = Acc { w, h, cells: vec![0.0; (w + 2) * h] };
    for &(x0, y0, x1, y1) in lines {
        acc.line(x0, y0, x1, y1);
    }
    acc.finish_rule(even_odd)
}

/// Rasterizes `segs` (font units, y up) with `bbox` = (xmin, ymin, xmax, ymax) in font units.
pub fn rasterize(segs: &[Seg], bbox: (f32, f32, f32, f32), p: Place) -> Bitmap {
    if segs.is_empty() {
        return Bitmap::default();
    }
    let s = p.scale;
    let e = p.embolden.max(0.0);
    // The slant moves x by skew·y; the made-up bold draws the outline again `e` pixels to the right.
    let (x0, x1) = {
        let a = [bbox.0 * s + p.skew * bbox.1 * s, bbox.0 * s + p.skew * bbox.3 * s];
        let b = [bbox.2 * s + p.skew * bbox.1 * s, bbox.2 * s + p.skew * bbox.3 * s];
        (a[0].min(a[1]) + p.dx, b[0].max(b[1]) + p.dx + e)
    };
    // Light vertical hinting: the outline's horizontal edges fall on whole pixels (from the baseline), the points
    // between them move in proportion, as the "slight" hinting of desktop renderers does.
    let mut edges: Vec<f32> = segs.iter().filter_map(|g| if let Seg::Line(_, ay, _, by) = *g { (ay == by).then_some(ay) } else { None }).collect();
    edges.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    edges.dedup();
    let snap = |y: f32| -> f32 {
        let px = |v: f32| -(v * s);
        let rounded = |v: f32| libm_floor(px(v) + 0.5) as f32;
        match edges.iter().position(|&ed| ed >= y) {
            None if edges.is_empty() => px(y),
            Some(i) if edges[i] == y => rounded(y),
            Some(0) => px(y) + rounded(edges[0]) - px(edges[0]),
            None => px(y) + rounded(edges[edges.len() - 1]) - px(edges[edges.len() - 1]),
            Some(i) => {
                let (lo, hi) = (edges[i - 1], edges[i]);
                let t = (y - lo) / (hi - lo);
                rounded(lo) + (rounded(hi) - rounded(lo)) * t
            }
        }
    };
    let (ytop, ybot) = (snap(bbox.3).min(-(bbox.3 * s)), snap(bbox.1).max(-(bbox.1 * s)));
    let left = libm_floor(x0);
    let top = libm_floor(ytop);
    let w = (libm_ceil(x1) - left).max(0) as usize + 1;
    let h = (libm_ceil(ybot) - top).max(0) as usize + 1;
    if w > 4096 || h > 4096 {
        return Bitmap::default();
    }
    let mut acc = Acc { w, h, cells: vec![0.0; (w + 2) * h] };
    let (ox, oy) = (p.dx - left as f32, -top as f32);
    let tx = |x: f32, y: f32| (x * s + p.skew * y * s + ox, oy + snap(y));
    let passes: &[f32] = if e > 0.0 { &[0.0, 0.5, 1.0] } else { &[0.0] };
    for &k in passes {
        let shift = k * e;
        for seg in segs {
            match *seg {
                Seg::Line(ax, ay, bx, by) => {
                    let (a, b) = (tx(ax, ay), tx(bx, by));
                    acc.line(a.0 + shift, a.1, b.0 + shift, b.1);
                }
                Seg::Quad(ax, ay, cx, cy, bx, by) => {
                    let (a, c, b) = (tx(ax, ay), tx(cx, cy), tx(bx, by));
                    acc.quad(a.0 + shift, a.1, c.0 + shift, c.1, b.0 + shift, b.1);
                }
            }
        }
    }
    let data = acc.finish();
    Bitmap { left, top: -top, w, h, data }
}

pub(crate) fn libm_floor(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

pub(crate) fn libm_ceil(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) < v { i + 1 } else { i }
}
