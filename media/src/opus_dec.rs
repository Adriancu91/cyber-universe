//! Reading Opus sound (IETF RFC 6716): the CELT layer, every frame size (2.5 to 20 ms), one or two channels,
//! packets of one or several frames; in Ogg (RFC 7845) and in WebM. A packet of the SILK or hybrid modes makes
//! the stream one we do not read (`None`), so the host can read it instead.
//!
//! Written from the RFC's text and from its normative decoder (appendix A), read as the text of the standard
//! (see `PROVENIENTA.md`); the code is ours.

use alloc::vec;
use alloc::vec::Vec;

use crate::num;
use crate::opus::{
    AllocIo, Shape, allocation, band_n, bits2pulses, bitexact_cos, bitexact_log2tan, cache_row, frac_mul16,
    get_pulses, ilog, pulses2bits, pvq_counts, BITRES, CODE_BOT, CODE_TOP, MAX_FINE_BITS, NB,
    OVERLAP, PREEMPH, SCALE, SMALL_ENERGY_ICDF, SPREAD_ICDF, TRIM_ICDF,
};
use crate::opus_tables::*;
use crate::{Limit, Samples, Sound};

const PRED: [f32; 4] = [29440.0 / 32768.0, 26112.0 / 32768.0, 21248.0 / 32768.0, 16384.0 / 32768.0];
const BETA: [f32; 4] = [30147.0 / 32768.0, 22282.0 / 32768.0, 12124.0 / 32768.0, 6554.0 / 32768.0];
const BETA_INTRA: f32 = 4915.0 / 32768.0;
const TAPSET_ICDF: [u8; 3] = [2, 1, 0];
const TF_SELECT: [[i8; 8]; 4] = [[0, -1, 0, -1, 0, -1, 0, -1], [0, -1, 0, -2, 1, 0, 1, -1], [0, -2, 0, -3, 2, 0, 1, -1], [0, -2, 0, -3, 3, 0, 1, -1]];
const SPREAD_NONE: i32 = 0;
const SPREAD_NORMAL: i32 = 2;
const SPREAD_AGGRESSIVE: i32 = 3;
const MAX_PERIOD: usize = 1024;
const ORDERY: [usize; 30] = [1, 0, 3, 0, 2, 1, 7, 0, 4, 3, 6, 1, 5, 2, 15, 0, 8, 7, 12, 3, 11, 4, 14, 1, 9, 6, 13, 2, 10, 5];

// ---------------------------------------------------------------------------------------------------------
// The range decoder (RFC 6716, 4.1).

pub(crate) struct Dec<'a> {
    buf: &'a [u8],
    storage: u32,
    offs: u32,
    end_offs: u32,
    end_window: u32,
    nend_bits: i32,
    nbits_total: i32,
    pub(crate) rng: u32,
    val: u32,
    ext: u32,
    rem: u32,
}

impl<'a> Dec<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Dec<'a> {
        let mut d = Dec { buf, storage: buf.len() as u32, offs: 0, end_offs: 0, end_window: 0, nend_bits: 0, nbits_total: 9, rng: 128, val: 0, ext: 0, rem: 0 };
        d.rem = d.byte();
        d.val = d.rng - 1 - (d.rem >> 1);
        d.normalize();
        d
    }
    fn byte(&mut self) -> u32 {
        if self.offs < self.storage {
            self.offs += 1;
            self.buf[self.offs as usize - 1] as u32
        } else {
            0
        }
    }
    fn byte_end(&mut self) -> u32 {
        if self.end_offs < self.storage {
            self.end_offs += 1;
            self.buf[(self.storage - self.end_offs) as usize] as u32
        } else {
            0
        }
    }
    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.nbits_total += 8;
            self.rng <<= 8;
            let sym = self.rem;
            self.rem = self.byte();
            let sym = ((sym << 8) | self.rem) >> 1;
            self.val = ((self.val << 8).wrapping_add(255 & !sym)) & (CODE_TOP - 1);
        }
    }
    fn decode(&mut self, ft: u32) -> u32 {
        self.ext = (self.rng / ft).max(1);
        let s = self.val / self.ext;
        ft - (s + 1).min(ft)
    }
    fn decode_bin(&mut self, bits: u32) -> u32 {
        self.ext = (self.rng >> bits).max(1);
        let s = self.val / self.ext;
        (1 << bits) - (s + 1).min(1 << bits)
    }
    fn update(&mut self, fl: u32, fh: u32, ft: u32) {
        let s = self.ext.wrapping_mul(ft - fh);
        self.val = self.val.wrapping_sub(s);
        self.rng = if fl > 0 { self.ext.wrapping_mul(fh - fl) } else { self.rng.wrapping_sub(s) };
        if self.rng == 0 {
            self.rng = 1;
        }
        self.normalize();
    }
    pub(crate) fn bit_logp(&mut self, logp: u32) -> bool {
        let r = self.rng;
        let d = self.val;
        let s = r >> logp;
        let ret = d < s;
        if !ret {
            self.val = d - s;
        }
        self.rng = if ret { s } else { r - s };
        self.normalize();
        ret
    }
    fn icdf(&mut self, icdf: &[u8], ftb: u32) -> usize {
        let mut s = self.rng;
        let d = self.val;
        let r = s >> ftb;
        let mut ret = 0usize;
        let mut t;
        loop {
            t = s;
            s = r * icdf[ret] as u32;
            if d >= s || ret + 1 >= icdf.len() {
                break;
            }
            ret += 1;
        }
        self.val = d.wrapping_sub(s);
        self.rng = t.wrapping_sub(s).max(1);
        self.normalize();
        ret
    }
    fn uint(&mut self, ft: u32) -> u32 {
        if ft <= 1 {
            return 0;
        }
        let ft1 = ft - 1;
        let ftb = ilog(ft1);
        if ftb > 8 {
            let sh = ftb - 8;
            let t = (ft1 >> sh) + 1;
            let s = self.decode(t);
            self.update(s, s + 1, t);
            let v = (s << sh) | self.bits(sh as u32);
            v.min(ft1)
        } else {
            let s = self.decode(ft);
            self.update(s, s + 1, ft);
            s
        }
    }
    pub(crate) fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let mut window = self.end_window;
        let mut avail = self.nend_bits;
        if (avail as u32) < n {
            loop {
                window |= self.byte_end() << avail;
                avail += 8;
                if avail > 24 {
                    break;
                }
            }
        }
        let ret = window & ((1u32 << n) - 1);
        window >>= n;
        avail -= n as i32;
        self.end_window = window;
        self.nend_bits = avail;
        self.nbits_total += n as i32;
        ret
    }
    pub(crate) fn tell(&self) -> i32 {
        self.nbits_total - ilog(self.rng)
    }
    fn tell_frac(&self) -> i32 {
        let nbits = self.nbits_total << BITRES;
        let mut l = ilog(self.rng);
        let mut r = self.rng >> (l - 16).max(0);
        for _ in 0..BITRES {
            r = r * r >> 15;
            let b = (r >> 16) as i32;
            l = l << 1 | b;
            r >>= b;
        }
        nbits - l
    }
    fn laplace(&mut self, fs0: u32, decay: u32) -> i32 {
        let fm = self.decode_bin(15);
        let mut v = 0i32;
        let mut fl = 0u32;
        let mut fs = fs0;
        if fm >= fs {
            v += 1;
            fl = fs;
            fs = ((32768 - 32 - fs0) * (16384 - decay) >> 15) + 1;
            while fs > 1 && fm >= fl + 2 * fs {
                fs *= 2;
                fl += fs;
                fs = ((fs - 2) * decay >> 15) + 1;
                v += 1;
            }
            if fs <= 1 {
                let di = (fm - fl) >> 1;
                v += di as i32;
                fl += 2 * di;
            }
            if fm < fl + fs {
                v = -v;
            } else {
                fl += fs;
            }
        }
        let fl = fl.min(32767);
        let fh = (fl + fs.max(1)).min(32768);
        self.update(fl, fh, 32768);
        v
    }
}

impl AllocIo for Dec<'_> {
    fn keep(&mut self) -> bool {
        self.bit_logp(1)
    }
    fn intensity(&mut self, _want: u32, ft: u32) -> u32 {
        self.uint(ft)
    }
    fn dual(&mut self, _want: bool) -> bool {
        self.bit_logp(1)
    }
}

// ---------------------------------------------------------------------------------------------------------
// Shapes.

fn isqrt(v: u32) -> u32 {
    let mut r = num::sqrt(v as f64) as u32;
    while (r as u64 + 1) * (r as u64 + 1) <= v as u64 {
        r += 1;
    }
    while (r as u64) * (r as u64) > v as u64 {
        r -= 1;
    }
    r
}

fn haar1(x: &mut [f32], n0: usize, stride: usize) {
    let h = core::f32::consts::FRAC_1_SQRT_2;
    for i in 0..stride {
        for j in 0..n0 / 2 {
            let (a, b) = (stride * 2 * j + i, stride * (2 * j + 1) + i);
            if b >= x.len() {
                continue;
            }
            let t1 = h * x[a];
            let t2 = h * x[b];
            x[a] = t1 + t2;
            x[b] = t1 - t2;
        }
    }
}

fn order(stride: usize, i: usize, hadamard: bool) -> usize {
    if hadamard && (2..=16).contains(&stride) && stride.is_power_of_two() { ORDERY[stride - 2 + i] } else { i }
}

fn deinterleave(x: &mut [f32], n0: usize, stride: usize, hadamard: bool) {
    let n = (n0 * stride).min(x.len());
    let mut t = vec![0f32; n];
    for i in 0..stride {
        for j in 0..n0 {
            let (to, from) = (order(stride, i, hadamard) * n0 + j, j * stride + i);
            if to < n && from < n {
                t[to] = x[from];
            }
        }
    }
    x[..n].copy_from_slice(&t);
}

fn interleave(x: &mut [f32], n0: usize, stride: usize, hadamard: bool) {
    let n = (n0 * stride).min(x.len());
    let mut t = vec![0f32; n];
    for i in 0..stride {
        for j in 0..n0 {
            let (to, from) = (j * stride + i, order(stride, i, hadamard) * n0 + j);
            if to < n && from < n {
                t[to] = x[from];
            }
        }
    }
    x[..n].copy_from_slice(&t);
}

fn renormalise(x: &mut [f32], gain: f32) {
    let e: f64 = 1e-15 + x.iter().map(|&v| v as f64 * v as f64).sum::<f64>();
    let g = (gain as f64 / num::sqrt(e)) as f32;
    x.iter_mut().for_each(|v| *v *= g);
}

/// One pass of the spreading rotation, along `stride`.
fn rotate1(x: &mut [f32], stride: usize, c: f32, s: f32) {
    let len = x.len();
    if len <= stride {
        return;
    }
    for i in 0..len - stride {
        let (x1, x2) = (x[i], x[i + stride]);
        x[i + stride] = c * x2 + s * x1;
        x[i] = c * x1 - s * x2;
    }
    if len >= 2 * stride + 1 {
        for i in (0..len - 2 * stride).rev() {
            let (x1, x2) = (x[i], x[i + stride]);
            x[i + stride] = c * x2 + s * x1;
            x[i] = c * x1 - s * x2;
        }
    }
}

/// Undoes the encoder's spreading of the pulses (RFC 6716 4.3.4.3).
fn unspread(x: &mut [f32], b: usize, k: u32, spread: i32) {
    let len = x.len();
    if 2 * k as usize >= len || spread == SPREAD_NONE {
        return;
    }
    let factor = [15.0f64, 10.0, 5.0][(spread - 1).clamp(0, 2) as usize];
    let gain = len as f64 / (len as f64 + factor * k as f64);
    let theta = 0.5 * gain * gain;
    let c = num::sin_cos(core::f64::consts::FRAC_PI_2 * theta).1 as f32;
    let s = num::sin_cos(core::f64::consts::FRAC_PI_2 * (1.0 - theta)).1 as f32;
    let b = b.max(1);
    let mut stride2 = 0usize;
    if len >= 8 * b {
        stride2 = 1;
        while (stride2 * stride2 + stride2) * b + (b >> 2) < len {
            stride2 += 1;
        }
    }
    let l = len / b;
    for i in 0..b {
        let part = &mut x[i * l..(i + 1) * l];
        if stride2 > 0 {
            rotate1(part, stride2, s, c);
        }
        rotate1(part, 1, c, s);
    }
}

fn pvq_decode(ec: &mut Dec, n: usize, k: u32) -> Vec<i32> {
    let kk = k as usize;
    let v = pvq_counts(n, kk);
    let w = kk + 1;
    let at = |n: usize, k: usize| v[n * w + k];
    let total = at(n, kk).min(u32::MAX as u64) as u32;
    let mut i = ec.uint(total.max(2)) as u64;
    let mut y = vec![0i32; n];
    let mut left = kk;
    for j in 0..n {
        let nn = n - j;
        let half: u64 = (0..=left).map(|u| at(nn - 1, u)).fold(0u64, |a, b| a.saturating_add(b));
        let neg = i >= half;
        if neg {
            i -= half;
        }
        // Magnitude m occupies [p_m, p_m + V(nn-1, left-m)) with p_m = sum_{u < left-m} V(nn-1, u).
        let mut m = 0usize;
        let mut p = half - at(nn - 1, left);
        while p > i && m < left {
            m += 1;
            p -= at(nn - 1, left - m);
        }
        i = i.saturating_sub(p);
        y[j] = if neg { -(m as i32) } else { m as i32 };
        left -= m;
    }
    y
}

struct Bands<'a, 'b> {
    ec: &'b mut Dec<'a>,
    remaining: i32,
    seed: u32,
    spread: i32,
    intensity: usize,
}

impl Bands<'_, '_> {
    #[allow(clippy::too_many_arguments)]
    fn band(&mut self, i: usize, x: &mut [f32], y: Option<&mut [f32]>, b: i32, bb: usize, lowband: Option<Vec<f32>>, lm: i32, want_out: bool, level: i32, gain: f32, fill: u32, tf_change: i32) -> (u32, Option<Vec<f32>>) {
        let mut n = x.len();
        let n0 = n;
        let mut b = b;
        let mut bb = bb.max(1);
        let mut n_b = n / bb;
        let mut b0 = bb;
        let long = b0 == 1;
        let mut time_divide = 0;
        let mut recombine = 0;
        let mut fill = fill;
        let mut tf = tf_change;
        let mut lowband = lowband;
        let stereo = y.is_some();
        if n == 1 {
            let one = |v: &mut f32, me: &mut Self| {
                let mut sign = 0;
                if me.remaining >= 1 << BITRES {
                    sign = me.ec.bits(1);
                    me.remaining -= 1 << BITRES;
                }
                *v = if sign != 0 { -1.0 } else { 1.0 };
            };
            one(&mut x[0], self);
            if let Some(y) = y {
                one(&mut y[0], self);
            }
            return (1, if want_out { Some(vec![x[0]]) } else { None });
        }
        if !stereo && level == 0 {
            if tf > 0 {
                recombine = tf as usize;
            }
            for k in 0..recombine {
                if let Some(l) = lowband.as_mut() {
                    haar1(l, n >> k, 1 << k);
                }
                const BI: [u32; 16] = [0, 1, 1, 1, 2, 3, 3, 3, 2, 3, 3, 3, 2, 3, 3, 3];
                fill = BI[(fill & 15) as usize] | BI[((fill >> 4) & 15) as usize] << 2;
            }
            bb >>= recombine;
            bb = bb.max(1);
            n_b <<= recombine;
            while n_b & 1 == 0 && tf < 0 {
                if let Some(l) = lowband.as_mut() {
                    haar1(l, n_b, bb);
                }
                fill |= fill << bb;
                bb <<= 1;
                n_b >>= 1;
                time_divide += 1;
                tf += 1;
            }
            b0 = bb;
            if b0 > 1 {
                if let Some(l) = lowband.as_mut() {
                    deinterleave(l, n_b >> recombine, b0 << recombine, long);
                }
            }
        }
        let n_b0 = n_b;
        let mut lm = lm;
        let mut mono_split = false;
        if !stereo {
            if let Some(cache) = cache_row(lm, i) {
                if lm != -1 && b > cache[cache[0] as usize] as i32 + 12 && n > 2 {
                    n >>= 1;
                    mono_split = true;
                    lm -= 1;
                    if bb == 1 {
                        fill = (fill & 1) | (fill << 1);
                    }
                    bb = (bb + 1) >> 1;
                }
            }
        }
        let mut cm: u32;
        let mut out: Option<Vec<f32>> = None;
        if stereo || mono_split {
            let pulse_cap = LOG_N[i] as i32 + lm * (1 << BITRES);
            let offset = (pulse_cap >> 1) - if stereo && n == 2 { 16 } else { 4 };
            let mut qn = {
                const EXP2: [i32; 8] = [16384, 17866, 19483, 21247, 23170, 25267, 27554, 30048];
                let mut n2 = 2 * n as i32 - 1;
                if stereo && n == 2 {
                    n2 -= 1;
                }
                let qb = (b - pulse_cap - (4 << BITRES)).min((b + n2 * offset) / n2).min(8 << BITRES);
                if qb < (1 << BITRES >> 1) { 1 } else { ((EXP2[(qb & 7) as usize] >> (14 - (qb >> BITRES)).clamp(0, 31)) + 1) >> 1 << 1 }
            };
            if stereo && i >= self.intensity {
                qn = 1;
            }
            let tell = self.ec.tell_frac();
            let mut itheta = 0i32;
            let mut inv = false;
            if qn != 1 {
                if stereo && n > 2 {
                    let p0 = 3;
                    let x0 = qn / 2;
                    let ft = p0 * (x0 + 1) + x0;
                    let fs = self.ec.decode(ft as u32) as i32;
                    let xv = if fs < (x0 + 1) * p0 { fs / p0 } else { x0 + 1 + (fs - (x0 + 1) * p0) };
                    let (fl, fh) = if xv <= x0 { (p0 * xv, p0 * (xv + 1)) } else { ((xv - 1 - x0) + (x0 + 1) * p0, (xv - x0) + (x0 + 1) * p0) };
                    self.ec.update(fl as u32, fh as u32, ft as u32);
                    itheta = xv;
                } else if b0 > 1 || stereo {
                    itheta = self.ec.uint((qn + 1) as u32) as i32;
                } else {
                    let half = qn >> 1;
                    let ft = (half + 1) * (half + 1);
                    let fm = self.ec.decode(ft as u32) as i32;
                    let (fl, fs);
                    if fm < (half * (half + 1) >> 1) {
                        itheta = ((isqrt(8 * fm as u32 + 1) as i32) - 1) >> 1;
                        fs = itheta + 1;
                        fl = itheta * (itheta + 1) >> 1;
                    } else {
                        itheta = (2 * (qn + 1) - isqrt((8 * (ft - fm - 1) + 1) as u32) as i32) >> 1;
                        fs = qn + 1 - itheta;
                        fl = ft - ((qn + 1 - itheta) * (qn + 2 - itheta) >> 1);
                    }
                    self.ec.update(fl as u32, (fl + fs) as u32, ft as u32);
                }
                itheta = itheta.clamp(0, qn) * 16384 / qn;
            } else if stereo {
                if b > 2 << BITRES && self.remaining > 2 << BITRES {
                    inv = self.ec.bit_logp(2);
                }
                itheta = 0;
            }
            let qalloc = self.ec.tell_frac() - tell;
            b -= qalloc;
            let orig_fill = fill;
            let (imid, iside, mut delta);
            if itheta == 0 {
                imid = 32767;
                iside = 0;
                fill &= (1u32 << bb) - 1;
                delta = -16384;
            } else if itheta == 16384 {
                imid = 0;
                iside = 32767;
                fill &= ((1u32 << bb) - 1) << bb;
                delta = 16384;
            } else {
                imid = bitexact_cos(itheta);
                iside = bitexact_cos(16384 - itheta);
                delta = frac_mul16(((n as i32) - 1) << 7, bitexact_log2tan(iside, imid));
            }
            let mid = imid as f32 / 32768.0;
            let side = iside as f32 / 32768.0;
            if n == 2 && stereo {
                let y = y.unwrap_or(&mut []);
                let sbits = if itheta != 0 && itheta != 16384 { 1 << BITRES } else { 0 };
                let mbits = b - sbits;
                let c = itheta > 8192;
                self.remaining -= qalloc + sbits;
                let mut sign = 0;
                if sbits != 0 {
                    sign = self.ec.bits(1) as i32;
                }
                let sign = (1 - 2 * sign) as f32;
                let (r, o) = if c { self.band(i, y, None, mbits, bb, lowband, lm, want_out, level, gain, orig_fill, tf) } else { self.band(i, x, None, mbits, bb, lowband, lm, want_out, level, gain, orig_fill, tf) };
                cm = r;
                out = o;
                if c {
                    if y.len() >= 2 && x.len() >= 2 {
                        x[0] = -sign * y[1];
                        x[1] = sign * y[0];
                    }
                } else if y.len() >= 2 {
                    y[0] = -sign * x[1];
                    y[1] = sign * x[0];
                }
                if y.len() >= 2 {
                    for k in 0..2 {
                        let (a, s) = (x[k] * mid, y[k] * side);
                        x[k] = a - s;
                        y[k] = a + s;
                    }
                }
                if inv {
                    y.iter_mut().for_each(|v| *v = -*v);
                }
                return (cm, out);
            }
            if b0 > 1 && !stereo && (itheta & 0x3fff) != 0 {
                if itheta > 8192 {
                    delta -= delta >> (4 - lm).clamp(0, 31);
                } else {
                    delta = 0.min(delta + (((n as i32) << BITRES) >> (5 - lm).clamp(0, 31)));
                }
            }
            let mut mbits = b.min((b - delta) / 2).max(0);
            let mut sbits = b - mbits;
            self.remaining -= qalloc;
            let (xa, xb): (&mut [f32], &mut [f32]) = if stereo {
                (x, y.unwrap_or(&mut []))
            } else {
                x.split_at_mut(n)
            };
            let low2 = if stereo { None } else { lowband.as_ref().and_then(|l| l.get(n..).map(|s| s.to_vec())) };
            let (out1, next_level) = if stereo { (want_out, 0) } else { (false, level + 1) };
            let mid_gain = if stereo { 1.0 } else { gain * mid };
            let shift = if stereo { 0 } else { b0 >> 1 };
            let mut rebalance = self.remaining;
            if mbits >= sbits {
                let (r, o) = self.band(i, xa, None, mbits, bb, lowband, lm, out1, next_level, mid_gain, fill, tf);
                cm = r;
                out = o;
                rebalance = mbits - (rebalance - self.remaining);
                if rebalance > 3 << BITRES && itheta != 0 {
                    sbits += rebalance - (3 << BITRES);
                }
                cm |= self.band(i, xb, None, sbits, bb, low2, lm, false, next_level, gain * side, fill >> bb, tf).0 << shift;
            } else {
                cm = self.band(i, xb, None, sbits, bb, low2, lm, false, next_level, gain * side, fill >> bb, tf).0 << shift;
                rebalance = sbits - (rebalance - self.remaining);
                if rebalance > 3 << BITRES && itheta != 16384 {
                    mbits += rebalance - (3 << BITRES);
                }
                let (r, o) = self.band(i, xa, None, mbits, bb, lowband, lm, out1, next_level, mid_gain, fill, tf);
                cm |= r;
                out = o;
            }
            if stereo {
                if n != 2 {
                    merge(xa, xb, mid);
                }
                if inv {
                    xb.iter_mut().for_each(|v| *v = -*v);
                }
                return (cm, out);
            }
        } else {
            let mut q = bits2pulses(i, lm, b);
            let mut curr = pulses2bits(i, lm, q);
            self.remaining -= curr;
            while self.remaining < 0 && q > 0 {
                self.remaining += curr;
                q -= 1;
                curr = pulses2bits(i, lm, q);
                self.remaining -= curr;
            }
            if q != 0 {
                let k = get_pulses(q);
                let iy = pvq_decode(self.ec, n, k);
                let ryy: f64 = iy.iter().map(|&v| (v as f64) * (v as f64)).sum();
                let g = if ryy > 0.0 { gain as f64 / num::sqrt(ryy) } else { 0.0 };
                for (o, &v) in x.iter_mut().zip(&iy) {
                    *o = (g * v as f64) as f32;
                }
                unspread(x, bb, k, self.spread);
                cm = if bb <= 1 {
                    1
                } else {
                    let nn = n / bb;
                    (0..bb).fold(0u32, |m, blk| m | (((iy[blk * nn..(blk + 1) * nn].iter().any(|&v| v != 0)) as u32) << blk))
                };
            } else {
                let mask = if bb >= 32 { u32::MAX } else { (1u32 << bb) - 1 };
                fill &= mask;
                cm = 0;
                if fill == 0 {
                    x.iter_mut().for_each(|v| *v = 0.0);
                } else {
                    match &lowband {
                        None => {
                            for v in x.iter_mut() {
                                self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                                *v = ((self.seed as i32) >> 20) as f32;
                            }
                            cm = mask;
                        }
                        Some(l) => {
                            for (j, v) in x.iter_mut().enumerate() {
                                self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                                let t = if self.seed & 0x8000 != 0 { 1.0 / 256.0 } else { -1.0 / 256.0 };
                                *v = l.get(j).copied().unwrap_or(0.0) + t;
                            }
                            cm = fill;
                        }
                    }
                    renormalise(x, gain);
                }
            }
        }
        // Back from time order and the time-frequency changes (the top level of one channel).
        if level == 0 {
            if b0 > 1 {
                interleave(x, n_b >> recombine, b0 << recombine, long);
            }
            let mut n_b = n_b0;
            let mut bq = b0;
            for _ in 0..time_divide {
                bq >>= 1;
                n_b <<= 1;
                cm |= cm >> bq;
                haar1(x, n_b, bq);
            }
            for k in 0..recombine {
                const BD: [u32; 16] = [0x00, 0x03, 0x0C, 0x0F, 0x30, 0x33, 0x3C, 0x3F, 0xC0, 0xC3, 0xCC, 0xCF, 0xF0, 0xF3, 0xFC, 0xFF];
                cm = BD[(cm & 15) as usize];
                haar1(x, n0 >> k, 1 << k);
            }
            bq <<= recombine;
            if want_out {
                let s = num::sqrt(n0 as f64) as f32;
                out = Some(x.iter().map(|&v| v * s).collect());
            }
            cm &= if bq >= 32 { u32::MAX } else { (1u32 << bq) - 1 };
        }
        (cm, out)
    }
}

fn merge(x: &mut [f32], y: &mut [f32], mid: f32) {
    let n = x.len().min(y.len());
    let mut xp = 0f64;
    let mut side = 0f64;
    for j in 0..n {
        xp += x[j] as f64 * y[j] as f64;
        side += y[j] as f64 * y[j] as f64;
    }
    let xp = mid as f64 * xp;
    let m2 = mid as f64;
    let el = m2 * m2 + side - 2.0 * xp;
    let er = m2 * m2 + side + 2.0 * xp;
    if er < 6e-4 || el < 6e-4 {
        y[..n].copy_from_slice(&x[..n]);
        return;
    }
    let lg = (1.0 / num::sqrt(el)) as f32;
    let rg = (1.0 / num::sqrt(er)) as f32;
    for j in 0..n {
        let l = mid * x[j];
        let r = y[j];
        x[j] = lg * (l - r);
        y[j] = rg * (l + r);
    }
}

// ---------------------------------------------------------------------------------------------------------
// One CELT frame.

/// The state of a CELT decoder between frames.
pub struct Celt {
    cc: usize,
    old_e: [[f32; NB]; 2],
    old_log: [[f32; NB]; 2],
    old_log2: [[f32; NB]; 2],
    overlap: [[f32; OVERLAP]; 2],
    /// Output before the de-emphasis: MAX_PERIOD samples of the past, for the post-filter.
    past: [Vec<f32>; 2],
    deemph: [f32; 2],
    seed: u32,
    pf: (usize, f32, usize),
    pf_old: (usize, f32, usize),
    ffts: [Option<Fft>; 4],
    win: [f32; OVERLAP],
}

/// A complex FFT of n points (n made of 2, 3 and 5), forward (e^{-2 pi i jk / n}).
struct Fft {
    n: usize,
    tw: Vec<(f32, f32)>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        let tw = (0..n.max(1))
            .map(|j| {
                let (s, c) = num::sin_cos(-2.0 * core::f64::consts::PI * j as f64 / n as f64);
                (c as f32, s as f32)
            })
            .collect();
        Fft { n, tw }
    }
    fn run(&self, x: &[(f32, f32)]) -> Vec<(f32, f32)> {
        self.rec(x, 1)
    }
    fn rec(&self, x: &[(f32, f32)], tws: usize) -> Vec<(f32, f32)> {
        let n = x.len();
        if n <= 1 {
            return x.to_vec();
        }
        let p = [2usize, 3, 5].into_iter().find(|p| n % p == 0).unwrap_or(n);
        let m = n / p;
        let subs: Vec<Vec<(f32, f32)>> = (0..p).map(|r| self.rec(&x.iter().skip(r).step_by(p).copied().collect::<Vec<_>>(), tws * p)).collect();
        let mut out = vec![(0f32, 0f32); n];
        for q in 0..p {
            for k in 0..m {
                let kk = k + q * m;
                let mut acc = (0f32, 0f32);
                for (r, sub) in subs.iter().enumerate() {
                    let (wr, wi) = self.tw[(r * kk * tws) % self.n];
                    let (a, b) = sub[k];
                    acc.0 += a * wr - b * wi;
                    acc.1 += a * wi + b * wr;
                }
                out[kk] = acc;
            }
        }
        out
    }
}

/// DCT-IV of x (n even) through an FFT of n/2 points.
fn dct4(x: &[f32], fft: &Fft) -> Vec<f32> {
    let n = x.len();
    let h = n / 2;
    let rot = |a: f64| {
        let (s, c) = num::sin_cos(a);
        (c as f32, s as f32)
    };
    let z: Vec<(f32, f32)> = (0..h)
        .map(|m| {
            let (re, im) = (x[2 * m], x[n - 1 - 2 * m]);
            let (c, s) = rot(-core::f64::consts::PI * (m as f64 + 0.25) / n as f64);
            (re * c - im * s, re * s + im * c)
        })
        .collect();
    let zz = fft.run(&z);
    let mut out = vec![0f32; n];
    for k in 0..h {
        let (c, s) = rot(-core::f64::consts::PI * k as f64 / n as f64);
        let (a, b) = zz[k];
        let (yr, yi) = (a * c - b * s, a * s + b * c);
        out[2 * k] = yr;
        out[n - 1 - 2 * k] = -yi;
    }
    out
}

impl Celt {
    pub fn new(channels: usize) -> Celt {
        let mut win = [0f32; OVERLAP];
        for (i, w) in win.iter_mut().enumerate() {
            let s = num::sin_cos(0.5 * core::f64::consts::PI * (i as f64 + 0.5) / OVERLAP as f64).0;
            *w = num::sin_cos(0.5 * core::f64::consts::PI * s * s).0 as f32;
        }
        Celt {
            cc: channels.clamp(1, 2),
            old_e: [[0.0; NB]; 2],
            old_log: [[-28.0; NB]; 2],
            old_log2: [[-28.0; NB]; 2],
            overlap: [[0.0; OVERLAP]; 2],
            past: [vec![0.0; MAX_PERIOD], vec![0.0; MAX_PERIOD]],
            deemph: [0.0; 2],
            seed: 0,
            pf: (0, 0.0, 0),
            pf_old: (0, 0.0, 0),
            ffts: [None, None, None, None],
            win,
        }
    }

    /// The inverse MDCT of `nc` coefficients (taken every `stride` from `x`, from `first`), added into `out`:
    /// y[n] = w(n) sum_k X[k] cos(pi/nc (n + (nc - 120)/2 + 1/2 + nc/2)(k + 1/2)), n < nc + 120, through a
    /// DCT-IV computed with an FFT of nc/2 points.
    fn imdct(&mut self, x: &[f32], first: usize, stride: usize, nc: usize, out: &mut [f32]) {
        let coef: Vec<f32> = (0..nc).map(|k| x.get(first + k * stride).copied().unwrap_or(0.0)).collect();
        let slot = match nc {
            120 => 0,
            240 => 1,
            480 => 2,
            _ => 3,
        };
        if self.ffts[slot].is_none() {
            self.ffts[slot] = Some(Fft::new(nc / 2));
        }
        let Some(fft) = self.ffts[slot].as_ref() else { return };
        let u = dct4(&coef, fft);
        let len = nc + OVERLAP;
        let n0 = (nc - OVERLAP) / 2 + nc / 2;
        let ext = |m: usize| -> f32 {
            let mut m = m % (4 * nc);
            let mut sign = 1.0;
            if m >= 2 * nc {
                m -= 2 * nc;
                sign = -sign;
            }
            if m >= nc {
                m = 2 * nc - 1 - m;
                sign = -sign;
            }
            sign * u[m]
        };
        for n in 0..len {
            let w = if n < OVERLAP {
                self.win[n]
            } else if n >= nc {
                self.win[len - 1 - n]
            } else {
                1.0
            };
            if let Some(o) = out.get_mut(n) {
                *o += ext(n + n0) * w;
            }
        }
    }

    /// Decodes one frame of `n` = 120 << lm samples per channel (`data` = the CELT bytes), with `c` coded channels
    /// and the bands up to `end`; appends to `pcm`. Gives the final range.
    pub fn frame(&mut self, data: &[u8], c: usize, lm: usize, end: usize, pcm: &mut [Vec<f32>]) -> u32 {
        let m = 1usize << lm;
        let n = 120 * m;
        let cc = self.cc;
        let c = c.clamp(1, 2);
        let lmi = lm as i32;
        if data.len() <= 1 {
            // A lost frame: silence (the standard leaves concealment to each decoder).
            for ch in 0..cc {
                pcm[ch].extend(core::iter::repeat_n(0.0, n));
            }
            self.overlap = [[0.0; OVERLAP]; 2];
            return 0;
        }
        let len = data.len().min(1275);
        let mut ec = Dec::new(&data[..len]);
        if c == 1 {
            for i in 0..NB {
                self.old_e[0][i] = self.old_e[0][i].max(self.old_e[1][i]);
            }
        }
        let total_bits = (len * 8) as i32;
        let mut tell = ec.tell();
        let silence = if tell >= total_bits {
            true
        } else if tell == 1 {
            ec.bit_logp(15)
        } else {
            false
        };
        if silence {
            tell = total_bits;
            ec.nbits_total += total_bits - ec.tell();
        }
        let (mut pitch, mut pgain, mut ptap) = (0usize, 0f32, 0usize);
        if tell + 16 <= total_bits {
            if ec.bit_logp(1) {
                let octave = ec.uint(6);
                pitch = ((16usize << octave) + ec.bits(4 + octave) as usize).saturating_sub(1);
                let qg = ec.bits(3);
                if ec.tell() + 2 <= total_bits {
                    ptap = ec.icdf(&TAPSET_ICDF, 2);
                }
                pgain = 0.09375 * (qg + 1) as f32;
            }
            tell = ec.tell();
        }
        let transient = if lm > 0 && tell + 3 <= total_bits {
            let t = ec.bit_logp(3);
            tell = ec.tell();
            t
        } else {
            false
        };
        let short = if transient { m } else { 0 };
        let intra = if tell + 3 <= total_bits { ec.bit_logp(3) } else { false };
        // Coarse energy.
        {
            let prob = &E_PROB_MODEL[(lm * 2 + intra as usize) * 42..][..42];
            let (coef, beta) = if intra { (0.0, BETA_INTRA) } else { (PRED[lm], BETA[lm]) };
            let budget = total_bits;
            let mut prev = [0f32; 2];
            for i in 0..end {
                for ch in 0..c {
                    let t = ec.tell();
                    let qi = if budget - t >= 15 {
                        let pi = 2 * i.min(20);
                        ec.laplace((prob[pi] as u32) << 7, (prob[pi + 1] as u32) << 6)
                    } else if budget - t >= 2 {
                        let s = ec.icdf(&SMALL_ENERGY_ICDF, 2) as i32;
                        (s >> 1) ^ -(s & 1)
                    } else if budget - t >= 1 {
                        -(ec.bit_logp(1) as i32)
                    } else {
                        -1
                    };
                    let q = qi as f32;
                    let old = self.old_e[ch][i].max(-9.0);
                    self.old_e[ch][i] = coef * old + prev[ch] + q;
                    prev[ch] = prev[ch] + q - beta * q;
                }
            }
        }
        // Time-frequency changes.
        let mut tf_res = [0i32; NB];
        {
            let mut budget = total_bits;
            let mut t = ec.tell();
            let mut logp = if transient { 2 } else { 4 };
            let rsv = lm > 0 && t + logp + 1 <= budget;
            budget -= rsv as i32;
            let (mut changed, mut curr) = (0, 0);
            for r in tf_res.iter_mut().take(end) {
                if t + logp <= budget {
                    curr ^= ec.bit_logp(logp as u32) as i32;
                    t = ec.tell();
                    changed |= curr;
                }
                *r = curr;
                logp = if transient { 4 } else { 5 };
            }
            let tr = 4 * transient as usize;
            let mut select = 0;
            if rsv && TF_SELECT[lm][tr + changed as usize] != TF_SELECT[lm][tr + 2 + changed as usize] {
                select = ec.bit_logp(1) as usize;
            }
            for r in tf_res.iter_mut().take(end) {
                *r = TF_SELECT[lm][tr + 2 * select + *r as usize] as i32;
            }
        }
        let spread = if ec.tell() + 4 <= total_bits { ec.icdf(&SPREAD_ICDF, 5) as i32 } else { SPREAD_NORMAL };
        let mut cap = [0i32; NB];
        for (i, cp) in cap.iter_mut().enumerate() {
            let w = band_n(i) << lm;
            *cp = (CACHE_CAPS[NB * (2 * lm + c - 1) + i] as i32 + 64) * c as i32 * w >> 2;
        }
        let mut offsets = [0i32; NB];
        let mut dyn_logp = 6;
        let mut total8 = total_bits << BITRES;
        let mut t8 = ec.tell_frac();
        for i in 0..end {
            let width = c as i32 * (band_n(i) << lm);
            let quanta = (width << BITRES).min((6 << BITRES).max(width));
            let mut loop_logp = dyn_logp;
            let mut boost = 0;
            while t8 + (loop_logp << BITRES) < total8 && boost < cap[i] {
                let flag = ec.bit_logp(loop_logp as u32);
                t8 = ec.tell_frac();
                if !flag {
                    break;
                }
                boost += quanta;
                total8 -= quanta;
                loop_logp = 1;
            }
            offsets[i] = boost;
            if boost > 0 {
                dyn_logp = (dyn_logp - 1).max(2);
            }
        }
        let trim = if t8 + (6 << BITRES) <= total8 { ec.icdf(&TRIM_ICDF, 7) as i32 } else { 5 };
        let mut bits = ((len as i32 * 8) << BITRES) - ec.tell_frac() - 1;
        let ac_rsv = if transient && lm >= 2 && bits >= (lmi + 2) << BITRES { 1 << BITRES } else { 0 };
        bits -= ac_rsv;
        let shape = Shape { end, lm: lmi, c: c as i32, trim, offsets };
        let al = allocation(&mut ec, &cap, &shape, bits, true);
        // Fine energy.
        for i in 0..end {
            let f = al.fine[i];
            if f <= 0 {
                continue;
            }
            for ch in 0..c {
                let q2 = ec.bits(f as u32);
                self.old_e[ch][i] += (q2 as f32 + 0.5) / (1 << f) as f32 - 0.5;
            }
        }
        // Shapes.
        let nn = 8 * 100 >> (3 - lm);
        let mut x = [vec![0f32; nn], vec![0f32; nn]];
        let mut masks = [[0u32; NB]; 2];
        {
            let mut norm = [vec![0f32; nn], vec![0f32; nn]];
            let bb = if short > 0 { m } else { 1 };
            let total_q = (len as i32) * (8 << BITRES) - ac_rsv;
            let mut balance = al.balance;
            let mut dual = al.dual;
            let mut lowband_offset = 0usize;
            let mut update_lowband = true;
            let mut bands = Bands { ec: &mut ec, remaining: 0, seed: self.seed, spread, intensity: al.intensity };
            for i in 0..end {
                let a = m * EBANDS[i] as usize;
                let w = m * band_n(i) as usize;
                let tell = bands.ec.tell_frac();
                if i != 0 {
                    balance -= tell;
                }
                bands.remaining = total_q - tell - 1;
                let b = if i + 1 <= al.coded {
                    let cb = balance / 3.min(al.coded as i32 - i as i32);
                    0.max(16383.min((bands.remaining + 1).min(al.pulses[i] + cb)))
                } else {
                    0
                };
                if a >= w && (update_lowband || lowband_offset == 0) {
                    lowband_offset = i;
                }
                let tf = tf_res[i];
                let mut eff: Option<usize> = None;
                let (mut x_cm, mut y_cm);
                if lowband_offset != 0 && (spread != SPREAD_AGGRESSIVE || bb > 1 || tf < 0) {
                    let e = (m * EBANDS[lowband_offset] as usize).saturating_sub(w);
                    eff = Some(e);
                    let mut fs = lowband_offset;
                    loop {
                        fs -= 1;
                        if fs == 0 || m * EBANDS[fs] as usize <= e {
                            break;
                        }
                    }
                    let mut fe = lowband_offset - 1;
                    loop {
                        fe += 1;
                        if fe >= NB || m * EBANDS[fe] as usize >= e + w {
                            break;
                        }
                    }
                    x_cm = 0;
                    y_cm = 0;
                    for f in fs..fe.max(fs + 1) {
                        x_cm |= masks[0][f];
                        y_cm |= masks[c - 1][f];
                    }
                } else {
                    x_cm = (1u32 << bb) - 1;
                    y_cm = x_cm;
                }
                if dual && i == al.intensity {
                    dual = false;
                    for j in 0..a {
                        norm[0][j] = 0.5 * (norm[0][j] + norm[1][j]);
                    }
                }
                let low = |k: usize, norm: &[Vec<f32>; 2]| eff.and_then(|e| norm[k].get(e..e + w).map(|s| s.to_vec()));
                if c == 2 && dual {
                    let (xl, xr) = x.split_at_mut(1);
                    let l0 = low(0, &norm);
                    let (r0, o0) = bands.band(i, &mut xl[0][a..a + w], None, b / 2, bb, l0, lmi, true, 0, 1.0, x_cm, tf);
                    let l1 = low(1, &norm);
                    let (r1, o1) = bands.band(i, &mut xr[0][a..a + w], None, b / 2, bb, l1, lmi, true, 0, 1.0, y_cm, tf);
                    x_cm = r0;
                    y_cm = r1;
                    if let Some(o) = o0 {
                        norm[0][a..a + w].copy_from_slice(&o[..w]);
                    }
                    if let Some(o) = o1 {
                        norm[1][a..a + w].copy_from_slice(&o[..w]);
                    }
                } else if c == 2 {
                    let (xl, xr) = x.split_at_mut(1);
                    let l0 = low(0, &norm);
                    let (r0, o0) = bands.band(i, &mut xl[0][a..a + w], Some(&mut xr[0][a..a + w]), b, bb, l0, lmi, true, 0, 1.0, x_cm | y_cm, tf);
                    x_cm = r0;
                    y_cm = r0;
                    if let Some(o) = o0 {
                        norm[0][a..a + w].copy_from_slice(&o[..w]);
                    }
                } else {
                    let l0 = low(0, &norm);
                    let (r0, o0) = bands.band(i, &mut x[0][a..a + w], None, b, bb, l0, lmi, true, 0, 1.0, x_cm | y_cm, tf);
                    x_cm = r0;
                    y_cm = r0;
                    if let Some(o) = o0 {
                        norm[0][a..a + w].copy_from_slice(&o[..w]);
                    }
                }
                masks[0][i] = x_cm & 0xFF;
                masks[c - 1][i] = y_cm & 0xFF;
                balance += al.pulses[i] + tell;
                update_lowband = b > (w as i32) << BITRES;
            }
            self.seed = bands.seed;
        }
        let ac_on = if ac_rsv > 0 { ec.bits(1) != 0 } else { false };
        // The rest of the bits: energy again.
        let mut left = total_bits - ec.tell();
        for prio in 0..2 {
            for i in 0..end {
                if left < c as i32 {
                    break;
                }
                if al.fine[i] >= MAX_FINE_BITS || al.prio[i] != prio {
                    continue;
                }
                for ch in 0..c {
                    let q2 = ec.bits(1);
                    self.old_e[ch][i] += (q2 as f32 - 0.5) / (1 << (al.fine[i] + 1)) as f32;
                    left -= 1;
                }
            }
        }
        if ac_on {
            self.anti_collapse(&mut x, &masks, lm, c, end, &al.pulses);
        }
        // Back to the spectrum.
        let mut freq = [vec![0f32; n], vec![0f32; n]];
        for ch in 0..c {
            for i in 0..end {
                let e = if silence { 0.0 } else { exp2(self.old_e[ch][i] + E_MEANS[i]) };
                let a = m * EBANDS[i] as usize;
                let b = m * EBANDS[i + 1] as usize;
                for j in a..b {
                    freq[ch][j] = x[ch][j] * e;
                }
            }
        }
        if silence {
            for e in self.old_e.iter_mut() {
                *e = [-28.0; NB];
            }
        }
        if cc == 2 && c == 1 {
            freq[1] = freq[0].clone();
        }
        if cc == 1 && c == 2 {
            for j in 0..n {
                freq[0][j] = 0.5 * (freq[0][j] + freq[1][j]);
            }
        }
        // The inverse MDCT, the post-filter, the de-emphasis.
        self.pf.0 = self.pf.0.max(15);
        self.pf_old.0 = self.pf_old.0.max(15);
        for ch in 0..cc {
            let mut xbuf = vec![0f32; n + OVERLAP];
            if short > 0 {
                for b in 0..m {
                    self.imdct(&freq[ch], b, m, 120, &mut xbuf[120 * b..]);
                }
            } else {
                self.imdct(&freq[ch], 0, 1, n, &mut xbuf);
            }
            let mut syn: Vec<f32> = Vec::with_capacity(MAX_PERIOD + n);
            syn.extend_from_slice(&self.past[ch]);
            for j in 0..n {
                syn.push(if j < OVERLAP { xbuf[j] + self.overlap[ch][j] } else { xbuf[j] });
            }
            self.overlap[ch].copy_from_slice(&xbuf[n..n + OVERLAP]);
            comb(&mut syn, MAX_PERIOD, 120, self.pf_old, self.pf, &self.win);
            if lm != 0 {
                comb(&mut syn, MAX_PERIOD + 120, n - 120, self.pf, (pitch, pgain, ptap), &self.win);
            }
            let mut mm = self.deemph[ch];
            for &v in &syn[MAX_PERIOD..] {
                let t = v + mm;
                mm = PREEMPH * t;
                pcm[ch].push(t / SCALE);
            }
            self.deemph[ch] = mm;
            let keep = syn.len() - MAX_PERIOD;
            self.past[ch].copy_from_slice(&syn[keep..]);
        }
        self.pf_old = self.pf;
        self.pf = (pitch, pgain, ptap);
        if lm != 0 {
            self.pf_old = self.pf;
        }
        if c == 1 {
            self.old_e[1] = self.old_e[0];
        }
        if !transient {
            self.old_log2 = self.old_log;
            self.old_log = self.old_e;
        } else {
            for ch in 0..2 {
                for i in 0..NB {
                    self.old_log[ch][i] = self.old_log[ch][i].min(self.old_e[ch][i]);
                }
            }
        }
        for ch in 0..2 {
            for i in end..NB {
                self.old_e[ch][i] = 0.0;
                self.old_log[ch][i] = -28.0;
                self.old_log2[ch][i] = -28.0;
            }
        }
        self.seed = ec.rng;
        ec.rng
    }

    fn anti_collapse(&mut self, x: &mut [Vec<f32>; 2], masks: &[[u32; NB]; 2], lm: usize, c: usize, end: usize, pulses: &[i32; NB]) {
        let mut seed = self.seed;
        for i in 0..end {
            let n0 = band_n(i) as usize;
            let depth = (1 + pulses[i]) / ((band_n(i)) << lm);
            let thresh = 0.5 * exp2(-0.125 * depth as f32);
            let sqrt_1 = (1.0 / num::sqrt((n0 << lm) as f64)) as f32;
            for ch in 0..c {
                let mut p1 = self.old_log[ch][i];
                let mut p2 = self.old_log2[ch][i];
                if c == 1 {
                    p1 = p1.max(self.old_log[1][i]);
                    p2 = p2.max(self.old_log2[1][i]);
                }
                let ediff = (self.old_e[ch][i] - p1.min(p2)).max(0.0);
                let mut r = 2.0 * exp2(-ediff);
                if lm == 3 {
                    r *= core::f32::consts::SQRT_2;
                }
                let r = r.min(thresh) * sqrt_1;
                let a = (EBANDS[i] as usize) << lm;
                let band = &mut x[ch][a..a + (n0 << lm)];
                let mut renorm = false;
                for k in 0..(1usize << lm) {
                    if masks[ch][i] & (1 << k) == 0 {
                        for j in 0..n0 {
                            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                            band[(j << lm) + k] = if seed & 0x8000 != 0 { r } else { -r };
                        }
                        renorm = true;
                    }
                }
                if renorm {
                    renormalise(band, 1.0);
                }
            }
        }
        self.seed = seed;
    }
}

fn exp2(x: f32) -> f32 {
    if !x.is_finite() {
        return if x > 0.0 { f32::MAX } else { 0.0 };
    }
    let x = x.clamp(-120.0, 120.0) as f64;
    let i = if x >= 0.0 { x as i64 } else { x as i64 - 1 };
    let f = x - i as f64;
    // 2^f = e^(f ln2), series
    let t = f * core::f64::consts::LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..18 {
        term *= t / k as f64;
        sum += term;
    }
    let p = f64::from_bits(((i + 1023).clamp(1, 2046) as u64) << 52);
    (sum * p) as f32
}

/// The pitch post-filter (RFC 6716 4.3.7.1), in place on `y[at..at + n]`, going from `from` to `to`.
fn comb(y: &mut [f32], at: usize, n: usize, from: (usize, f32, usize), to: (usize, f32, usize), win: &[f32; OVERLAP]) {
    const G: [[f32; 3]; 3] = [[0.306_640_63, 0.217_041_02, 0.129_638_67], [0.463_867_19, 0.268_066_4, 0.0], [0.799_804_7, 0.100_097_66, 0.0]];
    let (t0, g0, s0) = from;
    let (t1, g1, s1) = to;
    if g0 == 0.0 && g1 == 0.0 {
        return;
    }
    let (t0, t1) = (t0.clamp(15, MAX_PERIOD - 3), t1.clamp(15, MAX_PERIOD - 3));
    let (a0, a1, a2) = (g0 * G[s0.min(2)][0], g0 * G[s0.min(2)][1], g0 * G[s0.min(2)][2]);
    let (b0, b1, b2) = (g1 * G[s1.min(2)][0], g1 * G[s1.min(2)][1], g1 * G[s1.min(2)][2]);
    for i in 0..n {
        let k = at + i;
        if k >= y.len() || k < t0 + 2 || k < t1 + 2 {
            continue;
        }
        let tail1 = y[k - t1] * b0 + (y[k - t1 - 1] + y[k - t1 + 1]) * b1 + (y[k - t1 - 2] + y[k - t1 + 2]) * b2;
        let v = if i < OVERLAP {
            let f = win[i] * win[i];
            let tail0 = y[k - t0] * a0 + (y[k - t0 - 1] + y[k - t0 + 1]) * a1 + (y[k - t0 - 2] + y[k - t0 + 2]) * a2;
            y[k] + (1.0 - f) * tail0 + f * tail1
        } else {
            y[k] + tail1
        };
        y[k] = v;
    }
}

// ---------------------------------------------------------------------------------------------------------
// Packets (RFC 6716, 3) and files.

/// The frames of a packet: (TOC, lengths); `None` = broken.
fn frames(p: &[u8]) -> Option<(u8, Vec<&[u8]>)> {
    let toc = *p.first()?;
    let body = &p[1..];
    let len_of = |b: &[u8]| -> Option<(usize, usize)> {
        let a = *b.first()? as usize;
        if a < 252 { Some((a, 1)) } else { Some((a + 4 * *b.get(1)? as usize, 2)) }
    };
    let out = match toc & 3 {
        0 => vec![body],
        1 => {
            if body.len() % 2 != 0 {
                return None;
            }
            let h = body.len() / 2;
            vec![&body[..h], &body[h..]]
        }
        2 => {
            let (l, k) = len_of(body)?;
            let rest = body.get(k..)?;
            if l > rest.len() {
                return None;
            }
            vec![&rest[..l], &rest[l..]]
        }
        _ => {
            let b = *body.first()?;
            let count = (b & 63) as usize;
            if count == 0 {
                return None;
            }
            let mut at = 1;
            let mut pad = 0usize;
            if b & 64 != 0 {
                loop {
                    let v = *body.get(at)? as usize;
                    at += 1;
                    if v == 255 {
                        pad += 254;
                    } else {
                        pad += v;
                        break;
                    }
                }
            }
            let mut lens = Vec::new();
            if b & 128 != 0 {
                for _ in 0..count - 1 {
                    let (l, k) = len_of(body.get(at..)?)?;
                    at += k;
                    lens.push(l);
                }
            }
            let data = body.get(at..)?;
            let data = data.get(..data.len().checked_sub(pad)?)?;
            let mut out = Vec::new();
            if b & 128 != 0 {
                let mut q = 0;
                for &l in &lens {
                    out.push(data.get(q..q + l)?);
                    q += l;
                }
                out.push(data.get(q..)?);
            } else {
                if data.len() % count != 0 {
                    return None;
                }
                let l = data.len() / count;
                for k in 0..count {
                    out.push(&data[k * l..(k + 1) * l]);
                }
            }
            out
        }
    };
    if out.iter().any(|f| f.len() > 1275) {
        return None;
    }
    Some((toc, out))
}

/// A decoder of an Opus stream (CELT packets only).
pub struct Decoder {
    celt: Celt,
    pub channels: usize,
    /// The final range of the last packet (as `OPUS_GET_FINAL_RANGE`).
    pub final_range: u32,
}

impl Decoder {
    pub fn new(channels: usize) -> Decoder {
        Decoder { celt: Celt::new(channels), channels: channels.clamp(1, 2), final_range: 0 }
    }
    /// Decodes one packet, appending its samples (48 kHz) to `pcm`. `false` = a SILK or hybrid packet, or a
    /// broken one (nothing is added).
    pub fn packet(&mut self, p: &[u8], pcm: &mut [Vec<f32>]) -> bool {
        if pcm.len() < self.channels {
            return false;
        }
        let Some((toc, fr)) = frames(p) else { return false };
        let config = (toc >> 3) as usize;
        if config < 16 {
            return false;
        }
        let lm = (config - 16) % 4;
        if fr.len() * (120 << lm) > 5760 {
            return false;
        }
        let end = [13, 17, 19, 21][(config - 16) / 4];
        let c = if toc & 4 != 0 { 2 } else { 1 };
        for f in fr {
            self.final_range = self.celt.frame(f, c, lm, end, pcm);
        }
        true
    }
}

fn head(p: &[u8]) -> Option<(usize, usize, f32)> {
    if !p.starts_with(b"OpusHead") || p.len() < 19 || p[8] & 0xF0 != 0 {
        return None;
    }
    let ch = p[9] as usize;
    if !(1..=2).contains(&ch) || p[18] != 0 {
        return None;
    }
    let pre = u16::from_le_bytes([p[10], p[11]]) as usize;
    let gain = i16::from_le_bytes([p[16], p[17]]) as f32;
    let g = exp2(gain / 256.0 * core::f32::consts::LOG2_10 / 20.0);
    Some((ch, pre, g))
}

pub fn is_ogg_opus(b: &[u8]) -> bool {
    crate::ogg::is_ogg(b) && crate::ogg::stream(b, |p| p.starts_with(b"OpusHead"), 64).is_some()
}

/// A whole Ogg Opus file.
pub fn decode_ogg(b: &[u8], limit: Limit) -> Option<Sound> {
    let packets = crate::ogg::stream(b, |p| p.starts_with(b"OpusHead"), usize::MAX)?;
    let (ch, pre, gain) = head(&packets.first()?.data)?;
    let mut d = Decoder::new(ch);
    let mut out = vec![Vec::new(); ch];
    let most = limit.samples / ch;
    let mut last = None;
    for p in packets.iter().skip(2) {
        if !d.packet(&p.data, &mut out) {
            return None;
        }
        if let Some(g) = p.granule.filter(|&g| g >= 0) {
            last = Some(g as usize);
        }
        if out[0].len() > most + pre {
            break;
        }
    }
    finish(out, pre, last, gain, most)
}

fn finish(mut out: Vec<Vec<f32>>, pre: usize, last: Option<usize>, gain: f32, most: usize) -> Option<Sound> {
    let total = out[0].len();
    let keep = last.map_or(total, |g| g.min(total)).saturating_sub(pre).min(most);
    for c in out.iter_mut() {
        c.drain(..pre.min(c.len()));
        c.truncate(keep);
        if gain != 1.0 {
            c.iter_mut().for_each(|v| *v *= gain);
        }
    }
    if out[0].is_empty() {
        return None;
    }
    Some(Sound { rate: 48_000, samples: Samples::Float(out) })
}

// WebM / Matroska: just what is needed to find the Opus track and its blocks.

fn vint(b: &[u8], at: usize, keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.get(at)?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    let mut v = if keep_marker { first as u64 } else { (first as u32 & (0xFF >> len)) as u64 };
    for k in 1..len {
        v = v << 8 | *b.get(at + k)? as u64;
    }
    let unknown = !keep_marker && v == (1u64 << (7 * len)) - 1;
    Some((if unknown { u64::MAX } else { v }, len))
}

pub fn is_webm_opus(b: &[u8]) -> bool {
    b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) && b.windows(6).take(1 << 16).any(|w| w == b"A_OPUS")
}

/// The Opus track of a WebM (or Matroska) file.
pub fn decode_webm(b: &[u8], limit: Limit) -> Option<Sound> {
    let mut track = None::<u64>;
    let mut head_data: Option<&[u8]> = None;
    let mut blocks: Vec<&[u8]> = Vec::new();
    let mut codec_delay_ns = None::<u64>;
    // Walk the elements; containers are entered, the rest is skipped.
    let containers = [0x18538067u64, 0x1654AE6B, 0xAE, 0x1F43B675, 0xA0];
    let mut at = 0;
    let mut entry: (Option<u64>, bool, Option<&[u8]>, Option<u64>) = (None, false, None, None);
    while at < b.len() {
        let Some((id, il)) = vint(b, at, true) else { break };
        let Some((size, sl)) = vint(b, at + il, false) else { break };
        let body = at + il + sl;
        if containers.contains(&id) {
            if id == 0xAE {
                entry = (None, false, None, None);
            }
            at = body;
            continue;
        }
        let Some(end) = (if size == u64::MAX { None } else { body.checked_add(size as usize) }) else { break };
        let data = b.get(body..end.min(b.len()))?;
        match id {
            0xD7 => entry.0 = Some(data.iter().fold(0u64, |a, &x| a << 8 | x as u64)),
            0x86 => entry.1 = data == b"A_OPUS",
            0x63A2 => entry.2 = Some(data),
            0x56AA => entry.3 = Some(data.iter().fold(0u64, |a, &x| a << 8 | x as u64)),
            0xA3 | 0xA1 => {
                if let (Some(t), Some((n, l))) = (track, vint(data, 0, false)) {
                    // (track, 16-bit time, flags; no lacing in what recorders write)
                    if n == t && data.len() >= l + 3 && data[l + 2] & 0x06 == 0 {
                        blocks.push(&data[l + 3..]);
                    }
                }
            }
            _ => {}
        }
        if entry.1 && track.is_none() && entry.0.is_some() && entry.2.is_some() {
            track = entry.0;
            head_data = entry.2;
            codec_delay_ns = entry.3;
        }
        at = end;
    }
    let (ch, pre, gain) = head(head_data?)?;
    let pre = codec_delay_ns.map_or(pre, |ns| (ns * 48 / 1_000_000) as usize);
    let mut d = Decoder::new(ch);
    let mut out = vec![Vec::new(); ch];
    let most = limit.samples / ch;
    for p in blocks {
        if !d.packet(p, &mut out) {
            return None;
        }
        if out[0].len() > most + pre {
            break;
        }
    }
    finish(out, pre, None, gain, most)
}
