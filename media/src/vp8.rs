//! VP8 encoder (IETF RFC 6386), written from the text of the RFC: every frame is a key frame, the luma is
//! predicted per 16x16 macroblock (with the second-order Walsh-Hadamard block), the chroma per 8x8, the
//! residue goes through the RFC's transforms and the coefficients through its token tree with the default
//! probabilities. The loop filter is off, so the reconstruction kept here is exactly what a decoder shows.
//!
//! Never panics: sizes are checked once in [`Encoder::new`], and short input planes are refused.

use crate::vp8_tables::{AC_Q, COEFF_PROBS, COEFF_UPDATE_PROBS, DC_Q};
use alloc::vec;
use alloc::vec::Vec;

/// Most pixels a frame may have (about 8K).
pub const MAX_PIXELS: u64 = 36_000_000;

pub(crate) const ZIGZAG: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
pub(crate) const BANDS: [usize; 16] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7];
pub(crate) const CAT_PROBS: [&[u8]; 6] = [
    &[159],
    &[165, 145],
    &[173, 148, 140],
    &[176, 155, 140, 135],
    &[180, 157, 141, 134, 130],
    &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129],
];
pub(crate) const CAT_BASE: [i32; 6] = [5, 7, 11, 19, 35, 67];
const MAX_LEVEL: i32 = 2048;
/// `vp8_mode_contexts[cnt][0]` of RFC 6386 16.3: the chance of ZEROMV given the census of zero vectors.
const MODE_CONTEXTS: [u8; 6] = [7, 14, 135, 60, 159, 234];
/// The update flags' probabilities of the motion vector contexts (17.2), row then column.
const MV_UPDATE_PROBS: [[u8; 19]; 2] = [
    [237, 246, 253, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 250, 250, 252, 254, 254],
    [231, 243, 245, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 251, 251, 254, 254, 254],
];

fn write_uv(e: &mut BoolEncoder, m: Mode, p: [u8; 3]) {
    match m {
        Mode::Dc => e.bool(p[0], false),
        Mode::V => (e.bool(p[0], true), e.bool(p[1], false)).1,
        Mode::H => (e.bool(p[0], true), e.bool(p[1], true), e.bool(p[2], false)).2,
        Mode::Tm => (e.bool(p[0], true), e.bool(p[1], true), e.bool(p[2], true)).2,
    }
}

/// The boolean entropy encoder of RFC 6386, section 7.
struct BoolEncoder {
    out: Vec<u8>,
    range: u32,
    bottom: u32,
    bit_count: i32,
}

impl BoolEncoder {
    fn new() -> BoolEncoder {
        BoolEncoder { out: Vec::new(), range: 255, bottom: 0, bit_count: 24 }
    }
    fn carry(&mut self) {
        let mut i = self.out.len();
        while i > 0 {
            i -= 1;
            if self.out[i] == 255 {
                self.out[i] = 0;
            } else {
                self.out[i] += 1;
                return;
            }
        }
    }
    /// A bool whose chance of being false is `prob / 256`.
    fn bool(&mut self, prob: u8, b: bool) {
        let split = 1 + (((self.range - 1) * prob as u32) >> 8);
        if b {
            self.bottom = self.bottom.wrapping_add(split);
            self.range -= split;
        } else {
            self.range = split;
        }
        while self.range < 128 {
            self.range <<= 1;
            if self.bottom & (1 << 31) != 0 {
                self.carry();
            }
            self.bottom <<= 1;
            self.bit_count -= 1;
            if self.bit_count == 0 {
                self.out.push((self.bottom >> 24) as u8);
                self.bottom &= (1 << 24) - 1;
                self.bit_count = 8;
            }
        }
    }
    /// `n` bits of `v`, most significant first, each at even odds.
    fn literal(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            self.bool(128, (v >> i) & 1 != 0);
        }
    }
    fn finish(mut self) -> Vec<u8> {
        let mut c = self.bit_count;
        let mut v = self.bottom;
        if c < 32 && v & (1u32 << (32 - c)) != 0 {
            self.carry();
        }
        v <<= (c & 7) as u32;
        c >>= 3;
        while c > 0 {
            v <<= 8;
            c -= 1;
        }
        for _ in 0..4 {
            self.out.push((v >> 24) as u8);
            v <<= 8;
        }
        self.out
    }
}

/// Luma (and chroma) prediction modes, in the RFC's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Dc,
    V,
    H,
    Tm,
}

/// Dequantization factors of one quantizer index (RFC 6386, 14.1 and the reference decoder's `dixie.c`).
#[derive(Clone, Copy)]
pub(crate) struct Factors {
    pub(crate) y1: [i32; 2],
    pub(crate) y2: [i32; 2],
    pub(crate) uv: [i32; 2],
}

impl Factors {
    pub(crate) fn of(q: usize) -> Factors {
        let q = q.min(127);
        let dc = DC_Q[q] as i32;
        let ac = AC_Q[q] as i32;
        Factors { y1: [dc, ac], y2: [dc * 2, (ac * 155 / 100).max(8)], uv: [dc.min(132), ac] }
    }
}

/// The RFC's inverse DCT (14.4), on coefficients in raster order; returns the residue.
pub(crate) fn idct(c: &[i32; 16]) -> [i32; 16] {
    const C1: i32 = 20091;
    const S1: i32 = 35468;
    let mut t = [0i32; 16];
    for i in 0..4 {
        let (i0, i4, i8, i12) = (c[i], c[4 + i], c[8 + i], c[12 + i]);
        let a1 = i0 + i8;
        let b1 = i0 - i8;
        let c1 = ((i4 * S1) >> 16) - (i12 + ((i12 * C1) >> 16));
        let d1 = (i4 + ((i4 * C1) >> 16)) + ((i12 * S1) >> 16);
        t[i] = (a1 + d1) as i16 as i32;
        t[12 + i] = (a1 - d1) as i16 as i32;
        t[4 + i] = (b1 + c1) as i16 as i32;
        t[8 + i] = (b1 - c1) as i16 as i32;
    }
    let mut o = [0i32; 16];
    for r in 0..4 {
        let ip = &t[r * 4..r * 4 + 4];
        let a1 = ip[0] + ip[2];
        let b1 = ip[0] - ip[2];
        let c1 = ((ip[1] * S1) >> 16) - (ip[3] + ((ip[3] * C1) >> 16));
        let d1 = (ip[1] + ((ip[1] * C1) >> 16)) + ((ip[3] * S1) >> 16);
        o[r * 4] = ((a1 + d1 + 4) >> 3) as i16 as i32;
        o[r * 4 + 3] = ((a1 - d1 + 4) >> 3) as i16 as i32;
        o[r * 4 + 1] = ((b1 + c1 + 4) >> 3) as i16 as i32;
        o[r * 4 + 2] = ((b1 - c1 + 4) >> 3) as i16 as i32;
    }
    o
}

/// The RFC's inverse Walsh-Hadamard transform (14.3): the 16 luma DC values, in block order.
pub(crate) fn iwht(c: &[i32; 16]) -> [i32; 16] {
    let mut t = [0i32; 16];
    for i in 0..4 {
        let a1 = c[i] + c[12 + i];
        let b1 = c[4 + i] + c[8 + i];
        let c1 = c[4 + i] - c[8 + i];
        let d1 = c[i] - c[12 + i];
        t[i] = (a1 + b1) as i16 as i32;
        t[4 + i] = (c1 + d1) as i16 as i32;
        t[8 + i] = (a1 - b1) as i16 as i32;
        t[12 + i] = (d1 - c1) as i16 as i32;
    }
    let mut o = [0i32; 16];
    for r in 0..4 {
        let ip = &t[r * 4..r * 4 + 4];
        let a1 = ip[0] + ip[3];
        let b1 = ip[1] + ip[2];
        let c1 = ip[1] - ip[2];
        let d1 = ip[0] - ip[3];
        o[r * 4] = ((a1 + b1 + 3) >> 3) as i16 as i32;
        o[r * 4 + 1] = ((c1 + d1 + 3) >> 3) as i16 as i32;
        o[r * 4 + 2] = ((a1 - b1 + 3) >> 3) as i16 as i32;
        o[r * 4 + 3] = ((d1 - c1 + 3) >> 3) as i16 as i32;
    }
    o
}

/// The orthonormal 4-point DCT basis, `[frequency][sample]`.
fn basis() -> [[f64; 4]; 4] {
    let mut b = [[0.0; 4]; 4];
    for (k, row) in b.iter_mut().enumerate() {
        let s = if k == 0 { 0.5 } else { core::f64::consts::FRAC_1_SQRT_2 };
        for (n, v) in row.iter_mut().enumerate() {
            let (_, c) = crate::num::sin_cos(((2 * n + 1) * k) as f64 * core::f64::consts::PI / 8.0);
            *v = s * c;
        }
    }
    b
}

/// Forward DCT, scaled (twice the orthonormal one) so that [`idct`] undoes it.
fn fdct(b: &[[f64; 4]; 4], x: &[i32; 16]) -> [f64; 16] {
    let mut t = [0.0f64; 16];
    for k in 0..4 {
        for c in 0..4 {
            t[k * 4 + c] = (0..4).map(|r| b[k][r] * x[r * 4 + c] as f64).sum();
        }
    }
    let mut f = [0.0f64; 16];
    for kv in 0..4 {
        for kh in 0..4 {
            f[kv * 4 + kh] = 2.0 * (0..4).map(|c| t[kv * 4 + c] * b[kh][c]).sum::<f64>();
        }
    }
    f
}

/// Forward Walsh-Hadamard transform of the 16 luma DC values, so that [`iwht`] undoes it.
fn fwht(d: &[f64; 16]) -> [f64; 16] {
    const M: [[f64; 4]; 4] =
        [[1.0, 1.0, 1.0, 1.0], [1.0, 1.0, -1.0, -1.0], [1.0, -1.0, -1.0, 1.0], [1.0, -1.0, 1.0, -1.0]];
    // Y2 = M^T D M / 2
    let mut t = [0.0f64; 16];
    for i in 0..4 {
        for j in 0..4 {
            t[i * 4 + j] = (0..4).map(|k| M[k][i] * d[k * 4 + j]).sum();
        }
    }
    let mut y = [0.0f64; 16];
    for i in 0..4 {
        for j in 0..4 {
            y[i * 4 + j] = (0..4).map(|k| t[i * 4 + k] * M[k][j]).sum::<f64>() / 2.0;
        }
    }
    y
}

fn quant(c: f64, step: i32, bias: f64) -> i32 {
    let a = c.abs() / step as f64 + bias;
    let q = (a as i32).min(MAX_LEVEL);
    if c < 0.0 { -q } else { q }
}

/// One plane of a frame, padded to whole macroblocks.
#[derive(Clone)]
struct Plane {
    w: usize,
    px: Vec<u8>,
}

impl Plane {
    /// Copies `w x h` pixels with stride `stride` into a padded plane, repeating the last row and column.
    fn padded(src: &[u8], w: usize, h: usize, stride: usize, pw: usize, ph: usize) -> Plane {
        let mut px = vec![0u8; pw * ph];
        for y in 0..ph {
            let sy = y.min(h.saturating_sub(1));
            for x in 0..pw {
                let sx = x.min(w.saturating_sub(1));
                px[y * pw + x] = src.get(sy * stride + sx).copied().unwrap_or(0);
            }
        }
        Plane { w: pw, px }
    }
    fn at(&self, x: usize, y: usize) -> u8 {
        self.px.get(y * self.w + x).copied().unwrap_or(0)
    }
}

/// The edges a block of `n` pixels at (`x`, `y`) predicts from, with the RFC's values outside the frame.
struct Edges {
    above: [i32; 16],
    left: [i32; 16],
    corner: i32,
    has_above: bool,
    has_left: bool,
}

fn edges(p: &Plane, x: usize, y: usize, n: usize) -> Edges {
    let mut e = Edges { above: [127; 16], left: [129; 16], corner: 127, has_above: y > 0, has_left: x > 0 };
    for i in 0..n {
        if y > 0 {
            e.above[i] = p.at(x + i, y - 1) as i32;
        }
        if x > 0 {
            e.left[i] = p.at(x - 1, y + i) as i32;
        }
    }
    if y > 0 {
        e.corner = if x > 0 { p.at(x - 1, y - 1) as i32 } else { 129 };
    }
    e
}

fn predict(e: &Edges, mode: Mode, n: usize, out: &mut [i32]) {
    match mode {
        Mode::Dc => {
            let shf = if n == 16 { 4 } else { 3 };
            let v = match (e.has_above, e.has_left) {
                (true, true) => {
                    let s: i32 = e.above[..n].iter().sum::<i32>() + e.left[..n].iter().sum::<i32>();
                    (s + (1 << shf)) >> (shf + 1)
                }
                (true, false) => (e.above[..n].iter().sum::<i32>() + (1 << (shf - 1))) >> shf,
                (false, true) => (e.left[..n].iter().sum::<i32>() + (1 << (shf - 1))) >> shf,
                (false, false) => 128,
            };
            out[..n * n].fill(v);
        }
        Mode::V => {
            for r in 0..n {
                out[r * n..r * n + n].copy_from_slice(&e.above[..n]);
            }
        }
        Mode::H => {
            for r in 0..n {
                out[r * n..r * n + n].fill(e.left[r]);
            }
        }
        Mode::Tm => {
            for r in 0..n {
                for c in 0..n {
                    out[r * n + c] = (e.left[r] + e.above[c] - e.corner).clamp(0, 255);
                }
            }
        }
    }
}

/// The modes worth trying at a place: on the frame's edges only those that use no made-up pixels
/// (DC there has its own rule), so that every decoder agrees.
fn modes(x: usize, y: usize) -> &'static [Mode] {
    match (x > 0, y > 0) {
        (true, true) => &[Mode::Dc, Mode::V, Mode::H, Mode::Tm],
        (true, false) => &[Mode::Dc, Mode::H],
        (false, true) => &[Mode::Dc, Mode::V],
        (false, false) => &[Mode::Dc],
    }
}

fn best_mode(src: &Plane, rec: &Plane, x: usize, y: usize, n: usize) -> (Mode, Vec<i32>, u64) {
    let e = edges(rec, x, y, n);
    let mut best = (Mode::Dc, Vec::new(), u64::MAX);
    let mut pred = vec![0i32; n * n];
    for &m in modes(x, y) {
        predict(&e, m, n, &mut pred);
        let mut sad = 0u64;
        for r in 0..n {
            for c in 0..n {
                sad += (src.at(x + c, y + r) as i32 - pred[r * n + c]).unsigned_abs() as u64;
            }
        }
        if sad < best.2 {
            best = (m, pred.clone(), sad);
        }
    }
    best
}

/// Quantized coefficients of one macroblock, in raster order inside each block.
struct Coded {
    y2: [i32; 16],
    y: [[i32; 16]; 16],
    u: [[i32; 16]; 4],
    v: [[i32; 16]; 4],
}

impl Coded {
    fn empty(&self) -> bool {
        self.y2.iter().all(|&c| c == 0)
            && self.y.iter().all(|b| b[1..].iter().all(|&c| c == 0))
            && self.u.iter().chain(self.v.iter()).all(|b| b.iter().all(|&c| c == 0))
    }
}

/// One way of coding a macroblock: coefficients, their rough cost in bits, the reconstruction.
struct MbCode {
    c: Coded,
    cost: u32,
    ry: Vec<u8>,
    ru: Vec<u8>,
    rv: Vec<u8>,
}

/// Above / left "has coefficients" flags: 4 luma, 2 U, 2 V, 1 Y2.
#[derive(Clone, Copy, Default)]
struct Ctx {
    y: [bool; 4],
    u: [bool; 2],
    v: [bool; 2],
    y2: bool,
}

/// Writes one block's tokens (13.2); returns whether it had a non-zero coefficient.
fn write_block(e: &mut BoolEncoder, typ: usize, ctx: usize, q: &[i32; 16], first: usize) -> bool {
    let last = (first..16).rev().find(|&i| q[ZIGZAG[i]] != 0);
    let mut ctx3 = ctx;
    let mut after_zero = false;
    for i in first..16 {
        let at = ((typ * 8 + BANDS[i]) * 3 + ctx3) * 11;
        let p = &COEFF_PROBS[at..at + 11];
        let Some(last) = last.filter(|&l| i <= l) else {
            // Only reached right after a non-zero token (or at the start), so the EOB branch is there.
            e.bool(p[0], false);
            return last.is_some();
        };
        let _ = last;
        if !after_zero {
            e.bool(p[0], true);
        }
        let s = q[ZIGZAG[i]];
        let v = s.abs();
        if v == 0 {
            e.bool(p[1], false);
            after_zero = true;
            ctx3 = 0;
            continue;
        }
        e.bool(p[1], true);
        if v == 1 {
            e.bool(p[2], false);
        } else {
            e.bool(p[2], true);
            if v <= 4 {
                e.bool(p[3], false);
                if v == 2 {
                    e.bool(p[4], false);
                } else {
                    e.bool(p[4], true);
                    e.bool(p[5], v == 4);
                }
            } else {
                e.bool(p[3], true);
                let cat = CAT_BASE.iter().rposition(|&b| v >= b).unwrap_or(0);
                if cat < 2 {
                    e.bool(p[6], false);
                    e.bool(p[7], cat == 1);
                } else {
                    e.bool(p[6], true);
                    if cat < 4 {
                        e.bool(p[8], false);
                        e.bool(p[9], cat == 3);
                    } else {
                        e.bool(p[8], true);
                        e.bool(p[10], cat == 5);
                    }
                }
                let probs = CAT_PROBS[cat];
                let extra = (v - CAT_BASE[cat]) as u32;
                let n = probs.len();
                for (j, &pp) in probs.iter().enumerate() {
                    e.bool(pp, (extra >> (n - 1 - j)) & 1 != 0);
                }
            }
        }
        e.bool(128, s < 0);
        ctx3 = if v == 1 { 1 } else { 2 };
        after_zero = false;
    }
    true
}

/// A VP8 encoder for frames of one size.
pub struct Encoder {
    w: usize,
    h: usize,
    mbw: usize,
    mbh: usize,
    q: usize,
    rec: [Plane; 3],
    basis: [[f64; 4]; 4],
    /// A frame was encoded, so the next may be predicted from it.
    has_prev: bool,
    /// Only to try decoders: the loop filter written into the headers of key frames (simple, level, sharpness). The
    /// reconstruction kept here ignores it, so frames predicted from such a frame are not what a decoder shows.
    #[doc(hidden)]
    pub header_filter: (bool, u8, u8),
}

impl Encoder {
    /// `quality` 0 (smallest file) to 1 (best picture). `None` for an empty or too large frame.
    pub fn new(w: u32, h: u32, quality: f32) -> Option<Encoder> {
        if w == 0 || h == 0 || w > 16383 || h > 16383 || w as u64 * h as u64 > MAX_PIXELS {
            return None;
        }
        let quality = if quality.is_finite() { quality.clamp(0.0, 1.0) } else { 0.8 };
        let q = ((1.0 - quality) * 127.0 + 0.5) as usize;
        let (w, h) = (w as usize, h as usize);
        let (mbw, mbh) = (w.div_ceil(16), h.div_ceil(16));
        let p = |n: usize| Plane { w: mbw * n, px: vec![0; mbw * n * mbh * n] };
        Some(Encoder { w, h, mbw, mbh, q: q.min(127), rec: [p(16), p(8), p(8)], basis: basis(), has_prev: false, header_filter: (false, 0, 0) })
    }

    /// The quantizer index in use (0 = finest, 127 = coarsest).
    pub fn quantizer(&self) -> u8 {
        self.q as u8
    }

    /// Encodes one key frame given as I420 planes (`w x h` luma, `ceil(w/2) x ceil(h/2)` chroma, no padding).
    /// `None` if a plane is too short.
    pub fn encode(&mut self, y: &[u8], u: &[u8], v: &[u8]) -> Option<Vec<u8>> {
        self.encode_frame(y, u, v, true).map(|f| f.0)
    }

    /// Encodes one frame; unless `key` (or it is the first), it is predicted from the frame before: each
    /// macroblock is either that one's copy (with a residue, or skipped) or predicted inside the frame.
    /// Gives the frame and whether it is a key frame.
    pub fn encode_frame(&mut self, y: &[u8], u: &[u8], v: &[u8], key: bool) -> Option<(Vec<u8>, bool)> {
        let (cw, ch) = (self.w.div_ceil(2), self.h.div_ceil(2));
        if y.len() < self.w * self.h || u.len() < cw * ch || v.len() < cw * ch {
            return None;
        }
        let src = [
            Plane::padded(y, self.w, self.h, self.w, self.mbw * 16, self.mbh * 16),
            Plane::padded(u, cw, ch, cw, self.mbw * 8, self.mbh * 8),
            Plane::padded(v, cw, ch, cw, self.mbw * 8, self.mbh * 8),
        ];
        let key = key || !self.has_prev;
        let prev = if key { None } else { Some(self.rec.clone()) };
        self.has_prev = false; // (until this frame is whole)
        let f = Factors::of(self.q);
        let mut tokens = BoolEncoder::new();
        let mut above = vec![Ctx::default(); self.mbw];
        let mut heads: Vec<(Option<(Mode, Mode)>, bool)> = Vec::with_capacity(self.mbw * self.mbh);
        for my in 0..self.mbh {
            let mut left = Ctx::default();
            for mx in 0..self.mbw {
                let (modes, c) = self.code_mb(&src, &f, mx, my, prev.as_ref());
                let skip = c.empty();
                heads.push((modes, skip));
                let a = &mut above[mx];
                if skip {
                    *a = Ctx::default();
                    left = Ctx::default();
                    continue;
                }
                let ctx = |x: bool, y: bool| x as usize + y as usize;
                let nz = write_block(&mut tokens, 1, ctx(a.y2, left.y2), &c.y2, 0);
                a.y2 = nz;
                left.y2 = nz;
                for b in 0..16 {
                    let (bx, by) = (b % 4, b / 4);
                    let nz = write_block(&mut tokens, 0, ctx(a.y[bx], left.y[by]), &c.y[b], 1);
                    a.y[bx] = nz;
                    left.y[by] = nz;
                }
                for b in 0..4 {
                    let (bx, by) = (b % 2, b / 2);
                    let nz = write_block(&mut tokens, 2, ctx(a.u[bx], left.u[by]), &c.u[b], 0);
                    a.u[bx] = nz;
                    left.u[by] = nz;
                }
                for b in 0..4 {
                    let (bx, by) = (b % 2, b / 2);
                    let nz = write_block(&mut tokens, 2, ctx(a.v[bx], left.v[by]), &c.v[b], 0);
                    a.v[bx] = nz;
                    left.v[by] = nz;
                }
            }
        }
        // The first partition: the frame header (9.2-9.11), then each macroblock's header (19.3).
        let mut e = BoolEncoder::new();
        if key {
            e.literal(1, 0); // color space: YUV
            e.literal(1, 0); // the decoder clamps
        }
        e.literal(1, 0); // no segmentation
        let (simple, level, sharpness) = if key { self.header_filter } else { (false, 0, 0) };
        e.literal(1, simple as u32); // the loop filter type: normal (or simple, see `header_filter`)
        e.literal(6, level.min(63) as u32); // loop filter level 0: off
        e.literal(3, sharpness.min(7) as u32); // sharpness
        e.literal(1, 0); // no loop filter adjustments
        e.literal(2, 0); // one token partition
        e.literal(7, self.q as u32);
        for _ in 0..5 {
            e.literal(1, 0); // no quantizer deltas
        }
        if !key {
            e.literal(1, 0); // golden frame kept
            e.literal(1, 0); // altref frame kept
            e.literal(2, 0); // nothing copied to the golden frame
            e.literal(2, 0); // nor to the altref frame
            e.literal(1, 0); // sign bias of the golden frame
            e.literal(1, 0); // and of the altref frame
        }
        e.literal(1, 1); // refresh entropy probabilities
        if !key {
            e.literal(1, 1); // this frame becomes the last frame
        }
        for &p in COEFF_UPDATE_PROBS.iter() {
            e.bool(p, false); // default token probabilities
        }
        let n = heads.len().max(1);
        let chance = |k: usize| ((k * 256) / n).clamp(1, 255) as u8;
        let prob_skip_false = chance(heads.iter().filter(|h| !h.1).count());
        let prob_intra = chance(heads.iter().filter(|h| h.0.is_some()).count());
        e.literal(1, 1); // macroblocks may be skipped
        e.literal(8, prob_skip_false as u32);
        if !key {
            e.literal(8, prob_intra as u32);
            e.literal(8, 255); // prob_last: always the last frame
            e.literal(8, 128); // prob_gf (unused)
            e.literal(1, 0); // default intra 16x16 mode probabilities
            e.literal(1, 0); // and chroma ones
            for &p in MV_UPDATE_PROBS.iter().flatten() {
                e.bool(p, false); // default motion vector probabilities
            }
        }
        for (i, &(modes, skip)) in heads.iter().enumerate() {
            e.bool(prob_skip_false, skip);
            if key {
                let (ym, uvm) = modes.unwrap_or((Mode::Dc, Mode::Dc));
                e.bool(145, true); // not B_PRED
                match ym {
                    Mode::Dc => (e.bool(156, false), e.bool(163, false)),
                    Mode::V => (e.bool(156, false), e.bool(163, true)),
                    Mode::H => (e.bool(156, true), e.bool(128, false)),
                    Mode::Tm => (e.bool(156, true), e.bool(128, true)),
                };
                write_uv(&mut e, uvm, [142, 114, 183]);
                continue;
            }
            match modes {
                None => {
                    // Inter, from the last frame, with the zero motion vector (16.3: the census of the
                    // neighbours inside the frame that are inter, all of them with zero vectors).
                    let (mx, my) = (i % self.mbw, i / self.mbw);
                    let inter = |x: usize, y: usize| heads.get(y * self.mbw + x).is_some_and(|h| h.0.is_none());
                    let mut cnt = 0;
                    if my > 0 && inter(mx, my - 1) {
                        cnt += 2;
                    }
                    if mx > 0 && inter(mx - 1, my) {
                        cnt += 2;
                    }
                    if mx > 0 && my > 0 && inter(mx - 1, my - 1) {
                        cnt += 1;
                    }
                    e.bool(prob_intra, true);
                    e.bool(255, false); // the last frame
                    e.bool(MODE_CONTEXTS[cnt], false); // ZEROMV
                }
                Some((ym, uvm)) => {
                    e.bool(prob_intra, false);
                    match ym {
                        Mode::Dc => e.bool(112, false),
                        Mode::V => (e.bool(112, true), e.bool(86, false), e.bool(140, false)).2,
                        Mode::H => (e.bool(112, true), e.bool(86, false), e.bool(140, true)).2,
                        Mode::Tm => (e.bool(112, true), e.bool(86, true), e.bool(37, false)).2,
                    }
                    write_uv(&mut e, uvm, [162, 101, 204]);
                }
            }
        }
        let first = e.finish();
        let second = tokens.finish();
        if first.len() >= 1 << 19 {
            return None;
        }
        let mut out = Vec::with_capacity(10 + first.len() + second.len());
        let tag = (!key as u32) | (1u32 << 4) | ((first.len() as u32) << 5); // key frame = 0, version 0, shown
        out.extend_from_slice(&tag.to_le_bytes()[..3]);
        if key {
            out.extend_from_slice(&[0x9d, 0x01, 0x2a]);
            out.extend_from_slice(&(self.w as u16).to_le_bytes());
            out.extend_from_slice(&(self.h as u16).to_le_bytes());
        }
        out.extend_from_slice(&first);
        out.extend_from_slice(&second);
        self.has_prev = true;
        Some((out, key))
    }

    /// Chooses the modes of a macroblock, quantizes its residue and writes its reconstruction.
    /// `prev` = the frame before, for an inter frame; the modes are `None` for a macroblock copied from it.
    /// Intra and copy are both coded, and the one with fewer coefficients to write is kept.
    fn code_mb(&mut self, src: &[Plane; 3], f: &Factors, mx: usize, my: usize, prev: Option<&[Plane; 3]>) -> (Option<(Mode, Mode)>, Coded) {
        let (x0, y0) = (mx * 16, my * 16);
        let (cx, cy) = (mx * 8, my * 8);
        let (ym, ypred, _) = best_mode(&src[0], &self.rec[0], x0, y0, 16);
        let (um, upred, _) = best_mode(&src[1], &self.rec[1], cx, cy, 8);
        let (vm, _, _) = best_mode(&src[2], &self.rec[2], cx, cy, 8);
        let uvm = if um == vm { um } else { self.pick_uv(src, cx, cy) };
        let chroma_pred = |plane: usize| -> Vec<i32> {
            if plane == 1 && uvm == um {
                return upred.clone();
            }
            let e = edges(&self.rec[plane], cx, cy, 8);
            let mut p = vec![0i32; 64];
            predict(&e, uvm, 8, &mut p);
            p
        };
        let intra = self.code_with(src, f, mx, my, &ypred, &chroma_pred(1), &chroma_pred(2));
        let mut best = (Some((ym, uvm)), intra);
        if let Some(prev) = prev {
            let copy = |p: &Plane, x0: usize, y0: usize, n: usize| -> Vec<i32> {
                (0..n * n).map(|i| p.at(x0 + i % n, y0 + i / n) as i32).collect()
            };
            let inter = self.code_with(src, f, mx, my, &copy(&prev[0], x0, y0, 16), &copy(&prev[1], cx, cy, 8), &copy(&prev[2], cx, cy, 8));
            // (The intra modes cost a few bits more to name.)
            if inter.cost <= best.1.cost + 6 {
                best = (None, inter);
            }
        }
        let (modes, m) = best;
        for (plane, (rec, x, y, n)) in [(&m.ry[..], x0, y0, 16), (&m.ru[..], cx, cy, 8), (&m.rv[..], cx, cy, 8)].into_iter().enumerate() {
            let pw = self.rec[plane].w;
            for i in 0..n * n {
                if let Some(p) = self.rec[plane].px.get_mut((y + i / n) * pw + x + i % n) {
                    *p = rec[i];
                }
            }
        }
        (modes, m.c)
    }

    /// The residue of a macroblock against the given predictions: its coefficients, a guess of their cost in
    /// bits, and the reconstruction a decoder makes.
    fn code_with(&self, src: &[Plane; 3], f: &Factors, mx: usize, my: usize, yp: &[i32], up: &[i32], vp: &[i32]) -> MbCode {
        let mut c = Coded { y2: [0; 16], y: [[0; 16]; 16], u: [[0; 16]; 4], v: [[0; 16]; 4] };
        let mut out = MbCode { c: Coded { y2: [0; 16], y: [[0; 16]; 16], u: [[0; 16]; 4], v: [[0; 16]; 4] }, cost: 0, ry: vec![0; 256], ru: vec![0; 64], rv: vec![0; 64] };
        // Luma, 16x16, with the DC values through the Walsh-Hadamard block.
        let (x0, y0) = (mx * 16, my * 16);
        let mut ac = [[0.0f64; 16]; 16];
        let mut dc = [0.0f64; 16];
        for b in 0..16 {
            let (bx, by) = ((b % 4) * 4, (b / 4) * 4);
            let mut res = [0i32; 16];
            for i in 0..16 {
                let (px, py) = (bx + i % 4, by + i / 4);
                res[i] = src[0].at(x0 + px, y0 + py) as i32 - yp[py * 16 + px];
            }
            ac[b] = fdct(&self.basis, &res);
            dc[b] = ac[b][0];
        }
        let y2 = fwht(&dc);
        let mut y2d = [0i32; 16];
        for i in 0..16 {
            let step = f.y2[(i != 0) as usize];
            c.y2[i] = quant(y2[i], step, if i == 0 { 0.5 } else { 0.42 });
            y2d[i] = c.y2[i] * step;
        }
        let dcs = iwht(&y2d);
        for b in 0..16 {
            let mut d = [0i32; 16];
            d[0] = dcs[b];
            for i in 1..16 {
                c.y[b][i] = quant(ac[b][i], f.y1[1], 0.4);
                d[i] = c.y[b][i] * f.y1[1];
            }
            let r = idct(&d);
            let (bx, by) = ((b % 4) * 4, (b / 4) * 4);
            for i in 0..16 {
                let at = (by + i / 4) * 16 + bx + i % 4;
                out.ry[at] = (yp[at] + r[i]).clamp(0, 255) as u8;
            }
        }
        // Chroma, 8x8.
        let (x0, y0) = (mx * 8, my * 8);
        for (plane, pred) in [(1usize, up), (2, vp)] {
            for b in 0..4 {
                let (bx, by) = ((b % 2) * 4, (b / 2) * 4);
                let mut res = [0i32; 16];
                for i in 0..16 {
                    let (px, py) = (bx + i % 4, by + i / 4);
                    res[i] = src[plane].at(x0 + px, y0 + py) as i32 - pred[py * 8 + px];
                }
                let co = fdct(&self.basis, &res);
                let mut q = [0i32; 16];
                let mut d = [0i32; 16];
                for i in 0..16 {
                    let step = f.uv[(i != 0) as usize];
                    q[i] = quant(co[i], step, if i == 0 { 0.5 } else { 0.4 });
                    d[i] = q[i] * step;
                }
                let r = idct(&d);
                let rec = if plane == 1 { &mut out.ru } else { &mut out.rv };
                for i in 0..16 {
                    let at = (by + i / 4) * 8 + bx + i % 4;
                    rec[at] = (pred[at] + r[i]).clamp(0, 255) as u8;
                }
                if plane == 1 {
                    c.u[b] = q;
                } else {
                    c.v[b] = q;
                }
            }
        }
        let bits = |q: &i32| if *q == 0 { 0 } else { 3 + 2 * (32 - (q.unsigned_abs()).leading_zeros()) };
        out.cost = c.y2.iter().map(bits).sum::<u32>()
            + c.y.iter().map(|b| b[1..].iter().map(bits).sum::<u32>()).sum::<u32>()
            + c.u.iter().chain(c.v.iter()).map(|b| b.iter().map(bits).sum::<u32>()).sum::<u32>();
        out.c = c;
        out
    }

    fn pick_uv(&self, src: &[Plane; 3], x0: usize, y0: usize) -> Mode {
        let mut best = (Mode::Dc, u64::MAX);
        let mut pred = [0i32; 64];
        for &m in modes(x0, y0) {
            let mut sad = 0u64;
            for plane in 1..3 {
                let e = edges(&self.rec[plane], x0, y0, 8);
                predict(&e, m, 8, &mut pred);
                for r in 0..8 {
                    for c in 0..8 {
                        sad += (src[plane].at(x0 + c, y0 + r) as i32 - pred[r * 8 + c]).unsigned_abs() as u64;
                    }
                }
            }
            if sad < best.1 {
                best = (m, sad);
            }
        }
        best.0
    }

    /// Encodes one frame of `w x h` RGBA pixels (alpha is ignored).
    pub fn encode_rgba(&mut self, rgba: &[u8]) -> Option<Vec<u8>> {
        let (y, u, v) = rgba_to_i420(self.w, self.h, rgba)?;
        self.encode(&y, &u, &v)
    }

    /// Encodes one frame of `w x h` RGBA pixels (alpha ignored), like [`Encoder::encode_frame`].
    pub fn encode_rgba_frame(&mut self, rgba: &[u8], key: bool) -> Option<(Vec<u8>, bool)> {
        let (y, u, v) = rgba_to_i420(self.w, self.h, rgba)?;
        self.encode_frame(&y, &u, &v, key)
    }

    /// The frame size, `(w, h)`.
    pub fn size(&self) -> (u32, u32) {
        (self.w as u32, self.h as u32)
    }

    /// What a decoder shows for the last frame: I420 planes, `w x h` and `ceil(w/2) x ceil(h/2)`.
    pub fn reconstruction(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let crop = |p: &Plane, w: usize, h: usize| {
            let mut o = Vec::with_capacity(w * h);
            for y in 0..h {
                o.extend_from_slice(&p.px[y * p.w..y * p.w + w]);
            }
            o
        };
        let (cw, ch) = (self.w.div_ceil(2), self.h.div_ceil(2));
        (crop(&self.rec[0], self.w, self.h), crop(&self.rec[1], cw, ch), crop(&self.rec[2], cw, ch))
    }
}

/// RGBA (`w x h`, 4 bytes a pixel) to I420 with the BT.601 studio-range matrix that VP8's color space 0 means.
pub fn rgba_to_i420(w: usize, h: usize, rgba: &[u8]) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    if rgba.len() < w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut y = vec![0u8; w * h];
    for i in 0..w * h {
        let (r, g, b) = (rgba[i * 4] as i32, rgba[i * 4 + 1] as i32, rgba[i * 4 + 2] as i32);
        y[i] = ((66 * r + 129 * g + 25 * b + 128 + (16 << 8)) >> 8).clamp(0, 255) as u8;
    }
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let (mut u, mut v) = (vec![0u8; cw * ch], vec![0u8; cw * ch]);
    for cy in 0..ch {
        for cx in 0..cw {
            let (mut r, mut g, mut b, mut n) = (0i32, 0i32, 0i32, 0i32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, yy) = (cx * 2 + dx, cy * 2 + dy);
                if x < w && yy < h {
                    let i = (yy * w + x) * 4;
                    r += rgba[i] as i32;
                    g += rgba[i + 1] as i32;
                    b += rgba[i + 2] as i32;
                    n += 1;
                }
            }
            let (r, g, b) = ((r + n / 2) / n, (g + n / 2) / n, (b + n / 2) / n);
            u[cy * cw + cx] = ((-38 * r - 74 * g + 112 * b + 128 + (128 << 8)) >> 8).clamp(0, 255) as u8;
            v[cy * cw + cx] = ((112 * r - 94 * g - 18 * b + 128 + (128 << 8)) >> 8).clamp(0, 255) as u8;
        }
    }
    Some((y, u, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_round_trip() {
        let b = basis();
        let x = [10, -20, 30, 5, 0, 7, -3, 100, 50, 50, -50, 2, 1, 1, 1, 1];
        let f = fdct(&b, &x);
        let mut q = [0i32; 16];
        for i in 0..16 {
            q[i] = quant(f[i], 1, 0.5);
        }
        let r = idct(&q);
        for i in 0..16 {
            assert!((r[i] - x[i]).abs() <= 1, "{i}: {} vs {}", r[i], x[i]);
        }
        let d = [8.0 * 3.0; 16];
        let y = fwht(&d);
        let mut yi = [0i32; 16];
        for i in 0..16 {
            yi[i] = quant(y[i], 1, 0.5);
        }
        assert_eq!(iwht(&yi), [24; 16]);
    }
}
