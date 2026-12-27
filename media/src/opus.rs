//! Writing Opus sound (IETF RFC 6716): the CELT layer only, 20 ms frames at 48 kHz, one or two channels, a
//! fixed number of bytes per packet. Every choice the encoder makes is one the standard's decoder reads back
//! (the range coder, the band energies, the allocation, the PVQ shapes); see `PROVENIENTA.md` for what was
//! followed from the text and what from the reference decoder of appendix A.
//!
//! [`Encoder::encode`] takes 960 samples per channel and gives one packet; [`ogg_file`] wraps packets in an
//! Ogg Opus file (RFC 7845). WebM wrapping is in [`crate::webm`].

use alloc::vec;
use alloc::vec::Vec;

use crate::num;
use crate::opus_tables::*;

/// Samples per channel in one packet (20 ms at 48 kHz).
pub const FRAME: usize = 960;
/// Samples the decoder gives before the first input sample (the MDCT overlap); the `pre_skip` of the stream.
pub const DELAY: usize = 120;

pub(crate) const NB: usize = 21;
pub(crate) const OVERLAP: usize = 120;
pub(crate) const BITRES: i32 = 3;
pub(crate) const MAX_FINE_BITS: i32 = 8;
const FINE_OFFSET: i32 = 21;
const QTHETA_OFFSET: i32 = 4;
pub(crate) const PREEMPH: f32 = 0.850_006_1;
pub(crate) const SCALE: f32 = 32768.0;

pub(crate) const TRIM_ICDF: [u8; 11] = [126, 124, 119, 109, 87, 41, 19, 9, 4, 2, 0];
pub(crate) const SPREAD_ICDF: [u8; 4] = [25, 23, 2, 0];
pub(crate) const SMALL_ENERGY_ICDF: [u8; 3] = [2, 1, 0];
/// The prediction of the coarse energies from the frame before, and of a band from the one below, by frame size.
const PRED_COEF: [f32; 4] = [29440.0 / 32768.0, 26112.0 / 32768.0, 21248.0 / 32768.0, 16384.0 / 32768.0];
const BETA_COEF: [f32; 4] = [30147.0 / 32768.0, 22282.0 / 32768.0, 12124.0 / 32768.0, 6554.0 / 32768.0];
const BETA_INTRA: f32 = 4915.0 / 32768.0;

pub(crate) fn ilog(x: u32) -> i32 {
    32 - x.leading_zeros() as i32
}

// ---------------------------------------------------------------------------------------------------------
// The range encoder (RFC 6716, 5.1), with raw bits packed from the end of the buffer.

struct Range {
    buf: Vec<u8>,
    storage: u32,
    offs: u32,
    end_offs: u32,
    end_window: u32,
    nend_bits: i32,
    nbits_total: i32,
    val: u32,
    rng: u32,
    rem: i32,
    ext: u32,
    error: bool,
}

pub(crate) const CODE_TOP: u32 = 1 << 31;
pub(crate) const CODE_BOT: u32 = 1 << 23;

impl Range {
    fn new(storage: usize) -> Range {
        Range {
            buf: vec![0; storage],
            storage: storage as u32,
            offs: 0,
            end_offs: 0,
            end_window: 0,
            nend_bits: 0,
            nbits_total: 33,
            val: 0,
            rng: CODE_TOP,
            rem: -1,
            ext: 0,
            error: false,
        }
    }

    fn write(&mut self, b: u32) {
        if self.offs + self.end_offs >= self.storage {
            self.error = true;
            return;
        }
        self.buf[self.offs as usize] = b as u8;
        self.offs += 1;
    }

    fn write_end(&mut self, b: u32) {
        if self.offs + self.end_offs >= self.storage {
            self.error = true;
            return;
        }
        self.end_offs += 1;
        let at = (self.storage - self.end_offs) as usize;
        self.buf[at] = b as u8;
    }

    fn carry_out(&mut self, c: i32) {
        if c != 255 {
            let carry = c >> 8;
            if self.rem >= 0 {
                self.write((self.rem + carry) as u32);
            }
            if self.ext > 0 {
                let sym = ((255 + carry) & 255) as u32;
                while self.ext > 0 {
                    self.write(sym);
                    self.ext -= 1;
                }
            }
            self.rem = c & 255;
        } else {
            self.ext += 1;
        }
    }

    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.carry_out((self.val >> 23) as i32);
            self.val = (self.val << 8) & (CODE_TOP - 1);
            self.rng <<= 8;
            self.nbits_total += 8;
        }
    }

    fn encode(&mut self, fl: u32, fh: u32, ft: u32) {
        let r = self.rng / ft;
        if fl > 0 {
            self.val = self.val.wrapping_add(self.rng - r * (ft - fl));
            self.rng = r * (fh - fl);
        } else {
            self.rng -= r * (ft - fh);
        }
        self.normalize();
    }

    fn bit_logp(&mut self, bit: bool, logp: u32) {
        let s = self.rng >> logp;
        let r = self.rng - s;
        if bit {
            self.val = self.val.wrapping_add(r);
            self.rng = s;
        } else {
            self.rng = r;
        }
        self.normalize();
    }

    fn icdf(&mut self, s: usize, icdf: &[u8], ftb: u32) {
        let r = self.rng >> ftb;
        if s > 0 {
            self.val = self.val.wrapping_add(self.rng - r * icdf[s - 1] as u32);
            self.rng = r * (icdf[s - 1] as u32 - icdf[s] as u32);
        } else {
            self.rng -= r * icdf[s] as u32;
        }
        self.normalize();
    }

    /// `fl` in 0..ft, all equally likely (ft > 1).
    fn uint(&mut self, fl: u32, ft: u32) {
        let ft1 = ft - 1;
        let mut ftb = ilog(ft1);
        if ftb > 8 {
            ftb -= 8;
            let t = (ft1 >> ftb) + 1;
            let hi = fl >> ftb;
            self.encode(hi, hi + 1, t);
            self.bits(fl & ((1u32 << ftb) - 1), ftb as u32);
        } else {
            self.encode(fl, fl + 1, ft);
        }
    }

    fn bits(&mut self, fl: u32, bits: u32) {
        let mut window = self.end_window;
        let mut used = self.nend_bits;
        if used + bits as i32 > 32 {
            loop {
                self.write_end(window & 255);
                window >>= 8;
                used -= 8;
                if used < 8 {
                    break;
                }
            }
        }
        window |= fl << used;
        used += bits as i32;
        self.end_window = window;
        self.nend_bits = used;
        self.nbits_total += bits as i32;
    }

    fn tell(&self) -> i32 {
        self.nbits_total - ilog(self.rng)
    }

    fn tell_frac(&self) -> i32 {
        let nbits = self.nbits_total << BITRES;
        let mut l = ilog(self.rng);
        let mut r = self.rng >> (l - 16);
        for _ in 0..BITRES {
            r = r * r >> 15;
            let b = (r >> 16) as i32;
            l = l << 1 | b;
            r >>= b;
        }
        nbits - l
    }

    fn done(&mut self) {
        let mut l = 32 - ilog(self.rng);
        let mut msk = (CODE_TOP - 1) >> l;
        let mut end = self.val.wrapping_add(msk) & !msk;
        if (end | msk) >= self.val.wrapping_add(self.rng) {
            l += 1;
            msk >>= 1;
            end = self.val.wrapping_add(msk) & !msk;
        }
        while l > 0 {
            self.carry_out((end >> 23) as i32);
            end = (end << 8) & (CODE_TOP - 1);
            l -= 8;
        }
        if self.rem > 0 || self.ext > 0 {
            self.carry_out(0);
        }
        let mut window = self.end_window;
        let mut used = self.nend_bits;
        while used >= 8 {
            self.write_end(window & 255);
            window >>= 8;
            used -= 8;
        }
        if !self.error {
            let a = self.offs as usize;
            let b = (self.storage - self.end_offs) as usize;
            for x in &mut self.buf[a..b] {
                *x = 0;
            }
            if used > 0 {
                if self.end_offs >= self.storage {
                    self.error = true;
                } else {
                    let free = -l;
                    if self.offs + self.end_offs >= self.storage && free < used {
                        window &= (1u32 << free.max(0)) - 1;
                        self.error = true;
                    }
                    let at = (self.storage - self.end_offs - 1) as usize;
                    self.buf[at] |= window as u8;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// Coarse energy: the Laplace distribution of RFC 6716 4.3.2.1, written as the interval of each value.

pub(crate) fn laplace_interval(v: i32, fs0: u32, decay: u32) -> Option<(u32, u32)> {
    if v == 0 {
        return Some((0, fs0));
    }
    let a = v.unsigned_abs();
    let mut fl = fs0;
    let mut fs = ((32768 - 32 - fs0) * (16384 - decay) >> 15) + 1;
    let mut i = 1u32;
    while fs > 1 && i < a {
        fs *= 2;
        fl += fs;
        fs = ((fs - 2) * decay >> 15) + 1;
        i += 1;
    }
    if i < a {
        fl = fl.checked_add(2 * (a - i))?;
    }
    let fl = if v < 0 { fl } else { fl + fs };
    if fl + fs > 32768 { None } else { Some((fl, fs)) }
}

// ---------------------------------------------------------------------------------------------------------
// The allocation (RFC 6716 4.3.3), the same computation as the decoder's.

pub(crate) fn band_n(i: usize) -> i32 {
    (EBANDS[i + 1] - EBANDS[i]) as i32
}

pub(crate) fn cache_row(lm: i32, band: usize) -> Option<&'static [u8]> {
    let idx = *CACHE_INDEX.get(((lm + 1) as usize) * NB + band)?;
    if idx < 0 {
        return None;
    }
    CACHE_BITS.get(idx as usize..)
}

pub(crate) fn bits2pulses(band: usize, lm: i32, bits: i32) -> i32 {
    let Some(cache) = cache_row(lm, band) else { return 0 };
    let mut lo = 0usize;
    let mut hi = cache[0] as usize;
    let bits = bits - 1;
    for _ in 0..6 {
        let mid = (lo + hi + 1) >> 1;
        if cache[mid] as i32 >= bits {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let lo_bits = if lo == 0 { -1 } else { cache[lo] as i32 };
    if bits - lo_bits <= cache[hi] as i32 - bits { lo as i32 } else { hi as i32 }
}

pub(crate) fn pulses2bits(band: usize, lm: i32, q: i32) -> i32 {
    if q == 0 {
        return 0;
    }
    match cache_row(lm, band) {
        Some(c) => c[q as usize] as i32 + 1,
        None => 0,
    }
}

pub(crate) fn get_pulses(i: i32) -> u32 {
    if i < 8 { i as u32 } else { ((8 + (i & 7)) << ((i >> 3) - 1)) as u32 }
}

pub(crate) struct Alloc {
    pub coded: usize,
    pub pulses: [i32; NB],
    pub fine: [i32; NB],
    pub prio: [i32; NB],
    pub balance: i32,
    pub intensity: usize,
    pub dual: bool,
}

/// The three choices of the allocation that are written in the stream: the encoder says them, the decoder reads them.
pub(crate) trait AllocIo {
    /// Keep this band and all below it (true), or skip it.
    fn keep(&mut self) -> bool;
    /// The first intensity-stereo band, 0..ft; `want` = the encoder's wish.
    fn intensity(&mut self, want: u32, ft: u32) -> u32;
    fn dual(&mut self, want: bool) -> bool;
}

impl AllocIo for Range {
    fn keep(&mut self) -> bool {
        // Our choice: keep every band the budget can reach.
        self.bit_logp(true, 1);
        true
    }
    fn intensity(&mut self, want: u32, ft: u32) -> u32 {
        self.uint(want, ft);
        want
    }
    fn dual(&mut self, want: bool) -> bool {
        self.bit_logp(want, 1);
        want
    }
}

pub(crate) struct Shape {
    pub end: usize,
    pub lm: i32,
    pub c: i32,
    pub trim: i32,
    pub offsets: [i32; NB],
}

/// `want_dual`: for two channels, code them one after the other where the budget allows.
pub(crate) fn allocation(ec: &mut dyn AllocIo, cap: &[i32; NB], sh: &Shape, total: i32, want_dual: bool) -> Alloc {
    #[allow(non_snake_case)]
    let (end, c, LMV) = (sh.end, sh.c, sh.lm);
    let mut total = total.max(0);
    let skip_rsv = if total >= 1 << BITRES { 1 << BITRES } else { 0 };
    total -= skip_rsv;
    let mut intensity_rsv = 0;
    let mut dual_rsv = 0;
    if c == 2 {
        intensity_rsv = LOG2_FRAC[end] as i32;
        if intensity_rsv > total {
            intensity_rsv = 0;
        } else {
            total -= intensity_rsv;
            dual_rsv = if total >= 1 << BITRES { 1 << BITRES } else { 0 };
            total -= dual_rsv;
        }
    }
    let alloc_trim = sh.trim;
    let mut thresh = [0i32; NB];
    let mut trim_offset = [0i32; NB];
    for j in 0..end {
        let n = band_n(j);
        thresh[j] = (c << BITRES).max((3 * n << LMV << BITRES) >> 4);
        trim_offset[j] = c * n * (alloc_trim - 5 - LMV) * (end as i32 - j as i32 - 1) * (1 << (LMV + BITRES)) >> 6;
        if n << LMV == 1 {
            trim_offset[j] -= c << BITRES;
        }
    }
    let vec_at = |v: usize, j: usize| BAND_ALLOCATION[v * NB + j] as i32;
    let mut lo = 1i32;
    let mut hi = 11 - 1;
    while lo <= hi {
        let mut done = false;
        let mut psum = 0;
        let mid = (lo + hi) >> 1;
        for j in (0..end).rev() {
            let n = band_n(j);
            let mut bitsj = c * n * vec_at(mid as usize, j) << LMV >> 2;
            if bitsj > 0 {
                bitsj = (bitsj + trim_offset[j]).max(0);
            }
            bitsj += sh.offsets[j];
            if bitsj >= thresh[j] || done {
                done = true;
                psum += bitsj.min(cap[j]);
            } else if bitsj >= c << BITRES {
                psum += c << BITRES;
            }
        }
        if psum > total {
            hi = mid - 1;
        } else {
            lo = mid + 1;
        }
    }
    hi = lo;
    lo -= 1;
    let mut bits1 = [0i32; NB];
    let mut bits2 = [0i32; NB];
    let mut skip_start = 0usize;
    for j in 0..end {
        let n = band_n(j);
        let mut b1 = c * n * vec_at(lo as usize, j) << LMV >> 2;
        let mut b2 = if hi >= 11 { cap[j] } else { c * n * vec_at(hi as usize, j) << LMV >> 2 };
        if b1 > 0 {
            b1 = (b1 + trim_offset[j]).max(0);
        }
        if b2 > 0 {
            b2 = (b2 + trim_offset[j]).max(0);
        }
        if lo > 0 {
            b1 += sh.offsets[j];
        }
        b2 += sh.offsets[j];
        if sh.offsets[j] > 0 {
            skip_start = j;
        }
        bits1[j] = b1;
        bits2[j] = (b2 - b1).max(0);
    }
    interp(ec, skip_start, &bits1, &bits2, &thresh, cap, total, skip_rsv, intensity_rsv, dual_rsv, c, end, LMV, want_dual)
}

#[allow(clippy::too_many_arguments)]
fn interp(
    ec: &mut dyn AllocIo,
    skip_start: usize,
    bits1: &[i32; NB],
    bits2: &[i32; NB],
    thresh: &[i32; NB],
    cap: &[i32; NB],
    total: i32,
    skip_rsv: i32,
    intensity_rsv: i32,
    dual_rsv: i32,
    c: i32,
    end: usize,
    lm: i32,
    want_dual: bool,
) -> Alloc {
    let start = 0usize;
    let mut total = total;
    let mut intensity_rsv = intensity_rsv;
    let mut dual_rsv = dual_rsv;
    let alloc_floor = c << BITRES;
    let stereo = (c > 1) as i32;
    let log_m = lm << BITRES;
    let eb = |j: usize| EBANDS[j] as i32;
    let mut lo = 0;
    let mut hi = 1 << 6;
    for _ in 0..6 {
        let mid = (lo + hi) >> 1;
        let mut psum = 0;
        let mut done = false;
        for j in (start..end).rev() {
            let tmp = bits1[j] + (mid * bits2[j] >> 6);
            if tmp >= thresh[j] || done {
                done = true;
                psum += tmp.min(cap[j]);
            } else if tmp >= alloc_floor {
                psum += alloc_floor;
            }
        }
        if psum > total {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let mut psum = 0;
    let mut done = false;
    let mut bits = [0i32; NB];
    for j in (start..end).rev() {
        let mut tmp = bits1[j] + (lo * bits2[j] >> 6);
        if tmp < thresh[j] && !done {
            tmp = if tmp >= alloc_floor { alloc_floor } else { 0 };
        } else {
            done = true;
        }
        tmp = tmp.min(cap[j]);
        bits[j] = tmp;
        psum += tmp;
    }
    let mut coded = end;
    loop {
        let j = coded - 1;
        if j <= skip_start {
            total += skip_rsv;
            break;
        }
        let mut left = total - psum;
        let percoeff = left / (eb(coded) - eb(start));
        left -= (eb(coded) - eb(start)) * percoeff;
        let rem = (left - (eb(j) - eb(start))).max(0);
        let band_width = eb(coded) - eb(j);
        let band_bits = bits[j] + percoeff * band_width + rem;
        let mut band_bits = band_bits;
        if band_bits >= thresh[j].max(alloc_floor + (1 << BITRES)) {
            if ec.keep() {
                break;
            }
            psum += 1 << BITRES;
            band_bits -= 1 << BITRES;
        }
        psum -= bits[j] + intensity_rsv;
        if intensity_rsv > 0 {
            intensity_rsv = LOG2_FRAC[j - start] as i32;
        }
        psum += intensity_rsv;
        if band_bits >= alloc_floor {
            psum += alloc_floor;
            bits[j] = alloc_floor;
        } else {
            bits[j] = 0;
        }
        coded -= 1;
    }
    // Intensity: either all bands coded one channel after the other (intensity = coded, dual), or all in
    // intensity stereo (intensity = start) when the dual flag cannot be sent.
    let mut intensity = 0usize;
    let mut dual = false;
    if intensity_rsv > 0 {
        let want = if want_dual && dual_rsv > 0 { coded } else { start };
        intensity = start + ec.intensity((want - start) as u32, (coded + 1 - start) as u32) as usize;
    }
    if intensity <= start {
        total += dual_rsv;
        dual_rsv = 0;
    }
    if dual_rsv > 0 {
        dual = ec.dual(true);
    }
    let mut left = total - psum;
    let percoeff = left / (eb(coded) - eb(start));
    left -= (eb(coded) - eb(start)) * percoeff;
    for j in start..coded {
        bits[j] += percoeff * (eb(j + 1) - eb(j));
    }
    for j in start..coded {
        let tmp = left.min(eb(j + 1) - eb(j));
        bits[j] += tmp;
        left -= tmp;
    }
    let mut fine = [0i32; NB];
    let mut prio = [0i32; NB];
    let mut balance = 0;
    for j in start..coded {
        let n0 = eb(j + 1) - eb(j);
        let n = n0 << lm;
        bits[j] += balance;
        let mut excess;
        if n > 1 {
            excess = (bits[j] - cap[j]).max(0);
            bits[j] -= excess;
            let den = c * n + if c == 2 && n > 2 && !dual && j < intensity { 1 } else { 0 };
            let nclogn = den * (LOG_N[j] as i32 + log_m);
            let mut offset = (nclogn >> 1) - den * FINE_OFFSET;
            if n == 2 {
                offset += den << BITRES >> 2;
            }
            if bits[j] + offset < den * 2 << BITRES {
                offset += nclogn >> 2;
            } else if bits[j] + offset < den * 3 << BITRES {
                offset += nclogn >> 3;
            }
            fine[j] = ((bits[j] + offset + (den << (BITRES - 1))) / (den << BITRES)).max(0);
            if c * fine[j] > bits[j] >> BITRES {
                fine[j] = bits[j] >> stereo >> BITRES;
            }
            fine[j] = fine[j].min(MAX_FINE_BITS);
            prio[j] = (fine[j] * (den << BITRES) >= bits[j] + offset) as i32;
            bits[j] -= c * fine[j] << BITRES;
        } else {
            excess = (bits[j] - (c << BITRES)).max(0);
            bits[j] -= excess;
            fine[j] = 0;
            prio[j] = 1;
        }
        if excess > 0 {
            let extra_fine = (excess >> (stereo + BITRES)).min(MAX_FINE_BITS - fine[j]);
            fine[j] += extra_fine;
            let extra_bits = extra_fine * c << BITRES;
            prio[j] = (extra_bits >= excess - balance) as i32;
            excess -= extra_bits;
        }
        balance = excess;
    }
    for j in coded..end {
        fine[j] = bits[j] >> stereo >> BITRES;
        bits[j] = 0;
        prio[j] = (fine[j] < 1) as i32;
    }
    Alloc { coded, pulses: bits, fine, prio, balance, intensity, dual }
}

// ---------------------------------------------------------------------------------------------------------
// Shapes: PVQ (RFC 6716 4.3.4), band splitting with the angle theta.

pub(crate) fn frac_mul16(a: i32, b: i32) -> i32 {
    (16384 + (a as i16 as i32) * (b as i16 as i32)) >> 15
}

pub(crate) fn bitexact_cos(x: i32) -> i32 {
    let tmp = (4096 + x * x) >> 13;
    let x2 = tmp;
    let x2 = (32767 - x2) + frac_mul16(x2, -7651 + frac_mul16(x2, 8277 + frac_mul16(-626, x2)));
    1 + x2
}

pub(crate) fn bitexact_log2tan(isin: i32, icos: i32) -> i32 {
    let lc = ilog(icos as u32);
    let ls = ilog(isin as u32);
    let icos = icos << (15 - lc);
    let isin = isin << (15 - ls);
    (ls - lc) * (1 << 11) + frac_mul16(isin, frac_mul16(isin, -2597) + 7932) - frac_mul16(icos, frac_mul16(icos, -2597) + 7932)
}

fn compute_qn(n: i32, b: i32, offset: i32, pulse_cap: i32) -> i32 {
    const EXP2: [i32; 8] = [16384, 17866, 19483, 21247, 23170, 25267, 27554, 30048];
    let n2 = 2 * n - 1;
    let qb = (b - pulse_cap - (4 << BITRES)).min((b + n2 * offset) / n2).min(8 << BITRES);
    if qb < (1 << BITRES >> 1) {
        1
    } else {
        let qn = EXP2[(qb & 7) as usize] >> (14 - (qb >> BITRES));
        (qn + 1) >> 1 << 1
    }
}

/// Angle of the split (0 = all in `a`, 16384 = all in `b`), in 1/16384 of a quarter turn.
fn split_theta(a: &[f32], b: &[f32]) -> i32 {
    let ea: f64 = a.iter().map(|&x| x as f64 * x as f64).sum();
    let eb: f64 = b.iter().map(|&x| x as f64 * x as f64).sum();
    let t = num::atan2_pos(num::sqrt(eb), num::sqrt(ea)) / core::f64::consts::FRAC_PI_2;
    ((t * 16384.0 + 0.5) as i32).clamp(0, 16384)
}

/// The number of codewords V(n, k) for all n <= nmax, k <= kmax (saturating), row by row.
pub(crate) fn pvq_counts(nmax: usize, kmax: usize) -> Vec<u64> {
    let w = kmax + 1;
    let mut v = vec![0u64; (nmax + 1) * w];
    v[0] = 1;
    for n in 1..=nmax {
        v[n * w] = 1;
        for k in 1..=kmax {
            let s = v[(n - 1) * w + k].saturating_add(v[n * w + k - 1]).saturating_add(v[(n - 1) * w + k - 1]);
            v[n * w + k] = s;
        }
    }
    v
}

/// Finds the K-pulse vector closest in direction to `x` and writes its index.
fn pvq_encode(ec: &mut Range, x: &[f32], k: u32) {
    let n = x.len();
    let mut y = vec![0i32; n];
    let sum: f64 = x.iter().map(|&v| (v as f64).abs()).sum();
    if !(sum > 1e-20) {
        y[0] = k as i32;
    } else {
        let mut used = 0u32;
        if k as usize > n / 2 {
            let s = (k as f64 - 1.0).max(0.0) / sum;
            for j in 0..n {
                let p = ((x[j] as f64).abs() * s) as u32;
                y[j] = p as i32;
                used += p;
            }
        }
        let mut rxy: f64 = (0..n).map(|j| y[j] as f64 * (x[j] as f64).abs()).sum();
        let mut ryy: f64 = (0..n).map(|j| (y[j] * y[j]) as f64).sum();
        while used < k {
            let mut best = 0usize;
            let mut best_num = -1.0f64;
            let mut best_den = 1.0f64;
            for j in 0..n {
                let num_j = rxy + (x[j] as f64).abs();
                let den_j = ryy + 2.0 * y[j] as f64 + 1.0;
                // maximise num^2 / den
                if num_j * num_j * best_den > best_num * best_num * den_j || best_num < 0.0 {
                    best = j;
                    best_num = num_j;
                    best_den = den_j;
                }
            }
            rxy += (x[best] as f64).abs();
            ryy += 2.0 * y[best] as f64 + 1.0;
            y[best] += 1;
            used += 1;
        }
        for j in 0..n {
            if x[j] < 0.0 {
                y[j] = -y[j];
            }
        }
    }
    let kk = k as usize;
    let v = pvq_counts(n, kk);
    let w = kk + 1;
    let at = |n: usize, k: usize| v[n * w + k];
    let total = at(n, kk);
    let mut idx: u64 = 0;
    let mut left = kk;
    for j in 0..n {
        let nn = n - j;
        let m = y[j].unsigned_abs() as usize;
        let below: u64 = (0..left - m).map(|u| at(nn - 1, u)).fold(0u64, |a, b| a.saturating_add(b));
        if m > 0 && y[j] < 0 {
            let half: u64 = (0..=left).map(|u| at(nn - 1, u)).fold(0u64, |a, b| a.saturating_add(b));
            idx = idx.saturating_add(half);
        }
        idx = idx.saturating_add(below);
        left -= m;
    }
    if total < 2 || total > u32::MAX as u64 || idx >= total {
        ec.error = true;
        return;
    }
    ec.uint(idx as u32, total as u32);
}

/// One channel's band (or half of one), as `quant_band` reads it for a single channel with long blocks.
fn quant_mono(ec: &mut Range, band: usize, x: &[f32], b: i32, remaining: &mut i32, lm: i32) {
    let n = x.len();
    let mut b = b;
    if n == 1 {
        if *remaining >= 1 << BITRES {
            ec.bits((x[0] < 0.0) as u32, 1);
            *remaining -= 1 << BITRES;
        }
        return;
    }
    let can_split = match cache_row(lm, band) {
        Some(cache) => lm != -1 && b > cache[cache[0] as usize] as i32 + 12 && n > 2,
        None => false,
    };
    if can_split {
        let half = n / 2;
        let lm = lm - 1;
        let (xa, xb) = x.split_at(half);
        let pulse_cap = LOG_N[band] as i32 + lm * (1 << BITRES);
        let offset = (pulse_cap >> 1) - QTHETA_OFFSET;
        let qn = compute_qn(half as i32, b, offset, pulse_cap);
        let tell = ec.tell_frac();
        let mut itheta = 0;
        if qn != 1 {
            let raw = split_theta(xa, xb);
            let q = (raw * qn + 8192) >> 14;
            let ft = ((qn >> 1) + 1) * ((qn >> 1) + 1);
            let fs = if q <= qn >> 1 { q + 1 } else { qn + 1 - q };
            let fl = if q <= qn >> 1 { q * (q + 1) >> 1 } else { ft - ((qn + 1 - q) * (qn + 2 - q) >> 1) };
            ec.encode(fl as u32, (fl + fs) as u32, ft as u32);
            itheta = q * 16384 / qn;
        }
        let qalloc = ec.tell_frac() - tell;
        b -= qalloc;
        let delta = if itheta == 0 {
            -16384
        } else if itheta == 16384 {
            16384
        } else {
            let imid = bitexact_cos(itheta);
            let iside = bitexact_cos(16384 - itheta);
            frac_mul16(((half as i32) - 1) << 7, bitexact_log2tan(iside, imid))
        };
        let mut mbits = b.min((b - delta) / 2).max(0);
        let mut sbits = b - mbits;
        *remaining -= qalloc;
        let mut rebalance = *remaining;
        if mbits >= sbits {
            quant_mono(ec, band, xa, mbits, remaining, lm);
            rebalance = mbits - (rebalance - *remaining);
            if rebalance > 3 << BITRES && itheta != 0 {
                sbits += rebalance - (3 << BITRES);
            }
            quant_mono(ec, band, xb, sbits, remaining, lm);
        } else {
            quant_mono(ec, band, xb, sbits, remaining, lm);
            rebalance = sbits - (rebalance - *remaining);
            if rebalance > 3 << BITRES && itheta != 16384 {
                mbits += rebalance - (3 << BITRES);
            }
            quant_mono(ec, band, xa, mbits, remaining, lm);
        }
        return;
    }
    let mut q = bits2pulses(band, lm, b);
    let mut curr = pulses2bits(band, lm, q);
    *remaining -= curr;
    while *remaining < 0 && q > 0 {
        *remaining += curr;
        q -= 1;
        curr = pulses2bits(band, lm, q);
        *remaining -= curr;
    }
    if q != 0 {
        pvq_encode(ec, x, get_pulses(q));
    }
}

/// A band of two channels in intensity stereo: the sum is coded, plus one bit for an inverted right channel.
fn quant_intensity(ec: &mut Range, band: usize, l: &[f32], r: &[f32], el: f32, er: f32, b: i32, remaining: &mut i32, lm: i32) {
    let n = l.len();
    // (A band of one coefficient: only the two signs.)
    if n == 1 {
        for v in [l[0], r[0]] {
            if *remaining >= 1 << BITRES {
                ec.bits((v < 0.0) as u32, 1);
                *remaining -= 1 << BITRES;
            }
        }
        return;
    }
    let mut b = b;
    let tell = ec.tell_frac();
    let sum: Vec<f32> = (0..n).map(|j| l[j] + r[j]).collect();
    let diff: Vec<f32> = (0..n).map(|j| l[j] - r[j]).collect();
    let mut inv = split_theta(&sum, &diff) > 8192;
    if b > 2 << BITRES && *remaining > 2 << BITRES {
        ec.bit_logp(inv, 2);
    } else {
        inv = false;
    }
    let qalloc = ec.tell_frac() - tell;
    b -= qalloc;
    *remaining -= qalloc;
    let mbits = b.min((b + 16384) / 2).max(0);
    let norm = num::sqrt((el as f64) * (el as f64) + (er as f64) * (er as f64) + 1e-15) as f32;
    let sgn = if inv { -1.0 } else { 1.0 };
    let mid: Vec<f32> = (0..n).map(|j| (el * l[j] + sgn * er * r[j]) / norm).collect();
    quant_mono(ec, band, &mid, mbits, remaining, lm);
}

// ---------------------------------------------------------------------------------------------------------
// The encoder.

/// An Opus encoder (CELT, frames of 2.5, 5, 10 or 20 ms, 48 kHz, fixed bit rate).
pub struct Encoder {
    channels: usize,
    /// The frame size: 120 << `lm` samples.
    lm: i32,
    n: usize,
    bytes: usize,
    hist: [[f32; OVERLAP]; 2],
    pre: [f32; 2],
    old_e: [[f32; NB]; 2],
    first: bool,
    /// The fast MDCT: the twiddles of the complex FFT of n / 2 points, and those before and after it.
    tw: Vec<(f64, f64)>,
    pre_tw: Vec<(f64, f64)>,
    post: Vec<(f64, f64)>,
    win: [f32; OVERLAP],
    /// The range coder's final state of the last packet (what a decoder reports as its final range).
    pub final_range: u32,
    /// Two channels coded one after the other (true) or as their mix per band, with the balance kept only by
    /// the band energies (intensity stereo, false). Set by [`Encoder::new`] from the bit rate.
    pub dual: bool,
    /// Variable bit rate: a silent frame takes 3 bytes, not the whole packet (the others stay of fixed size).
    pub vbr: bool,
    /// The last packet was a silent frame.
    pub was_silent: bool,
}

impl Encoder {
    /// `channels` 1 or 2; `bitrate` in bits per second (clamped to 12 000 per channel … 510 000); frames of 20 ms.
    pub fn new(channels: u8, bitrate: u32) -> Option<Encoder> {
        Encoder::with_frame(channels, bitrate, 3)
    }

    /// The same, with frames of 120 << `lm` samples (`lm` 0 … 3: 2.5, 5, 10, 20 ms).
    pub fn with_frame(channels: u8, bitrate: u32, lm: u8) -> Option<Encoder> {
        if (channels != 1 && channels != 2) || lm > 3 {
            return None;
        }
        let c = channels as u32;
        let n = 120usize << lm;
        let bitrate = bitrate.clamp(12_000 * c, 510_000);
        let bytes = ((bitrate as u64 * n as u64 / 384_000) as usize).clamp(8, 1275);
        let h = n / 2;
        let pi = core::f64::consts::PI;
        let turn = |a: f64| {
            let (s, c) = num::sin_cos(a);
            (c, -s)
        };
        let tw: Vec<(f64, f64)> = (0..h).map(|e| turn(2.0 * pi * e as f64 / h as f64)).collect();
        let pre_tw: Vec<(f64, f64)> = (0..h).map(|m| turn(pi * (4 * m + 1) as f64 / (4 * n) as f64)).collect();
        let post: Vec<(f64, f64)> = (0..h).map(|m| turn(pi * m as f64 / n as f64)).collect();
        let mut win = [0f32; OVERLAP];
        for (i, w) in win.iter_mut().enumerate() {
            let s = num::sin_cos(0.5 * core::f64::consts::PI * (i as f64 + 0.5) / OVERLAP as f64).0;
            *w = num::sin_cos(0.5 * core::f64::consts::PI * s * s).0 as f32;
        }
        Some(Encoder {
            channels: channels as usize,
            lm: lm as i32,
            n,
            bytes,
            hist: [[0.0; OVERLAP]; 2],
            pre: [0.0; 2],
            old_e: [[0.0; NB]; 2],
            first: true,
            tw,
            pre_tw,
            post,
            win,
            final_range: 0,
            // (Two channels coded apart from 32 kbit/s up.)
            dual: bytes * 960 >= 80 * n,
            vbr: false,
            was_silent: false,
        })
    }

    pub fn channels(&self) -> u8 {
        self.channels as u8
    }

    /// Bytes in every packet.
    pub fn packet_size(&self) -> usize {
        self.bytes
    }

    /// Samples per channel in a frame.
    pub fn frame(&self) -> usize {
        self.n
    }

    /// The MDCT of one frame: `seg` = 120 samples of the previous frame, then `n` new ones.
    /// X[k] = 2/N sum z[i] cos(pi/N (i + N - 60 + 1/2)(k + 1/2)), k < N: z set at its place in 2N samples (y[j] =
    /// z[j - N/2 + 60]), folded to a DCT-IV of N points ((a, b, c, d) -> (-c' - d, a - b'), ' = reversed), which is a
    /// complex FFT of N/2 points between two turns.
    fn mdct(&self, seg: &[f32], out: &mut [f32]) {
        let n = self.n;
        let h = n / 2;
        let off = h - OVERLAP / 2;
        let mut z = [0f64; FRAME + OVERLAP];
        for i in 0..n + OVERLAP {
            let w = if i < OVERLAP {
                self.win[i]
            } else if i >= n {
                self.win[n + OVERLAP - 1 - i]
            } else {
                1.0
            };
            z[i] = (seg[i] * w) as f64;
        }
        let y = |j: usize| if j >= off && j - off < n + OVERLAP { z[j - off] } else { 0.0 };
        let u = |i: usize| if i < h { -y(n + h - 1 - i) - y(n + h + i) } else { y(i - h) - y(n - 1 - (i - h)) };
        let v: Vec<(f64, f64)> = (0..h)
            .map(|m| {
                let (re, im) = (u(2 * m), u(n - 1 - 2 * m));
                let (c, s) = self.pre_tw[m];
                (re * c - im * s, re * s + im * c)
            })
            .collect();
        let f = fft(&v, &self.tw, 1);
        let top = (EBANDS[NB] as usize) << self.lm;
        let scale = 1.0 / h as f64;
        for m in 0..h {
            let (re, im) = f[m];
            let (c, s) = self.post[m];
            let (wr, wi) = (re * c - im * s, re * s + im * c);
            out[2 * m] = (wr * scale) as f32;
            out[n - 1 - 2 * m] = (-wi * scale) as f32;
        }
        for o in out.iter_mut().take(n).skip(top) {
            *o = 0.0;
        }
    }

    /// Encodes one frame, [`Encoder::frame`] samples per channel (interleaved, between -1 and 1; anything else is
    /// clipped or zeroed), into one packet.
    pub fn encode(&mut self, pcm: &[f32]) -> Vec<u8> {
        let cc = self.channels;
        let (lm, nn) = (self.lm, self.n);
        let mut x = [[0f32; FRAME]; 2];
        let mut segs = [[0f32; FRAME + OVERLAP]; 2];
        let mut silent = true;
        for c in 0..cc {
            let mut seg = [0f32; FRAME + OVERLAP];
            seg[..OVERLAP].copy_from_slice(&self.hist[c]);
            let mut m = self.pre[c];
            for i in 0..nn {
                let v = pcm.get(i * cc + c).copied().unwrap_or(0.0);
                let v = if v.is_finite() { v.clamp(-2.0, 2.0) * SCALE } else { 0.0 };
                seg[OVERLAP + i] = v - PREEMPH * m;
                m = v;
            }
            self.pre[c] = m;
            if seg.iter().any(|v| v.abs() > 1e-3) {
                silent = false;
            }
            self.hist[c].copy_from_slice(&seg[nn..nn + OVERLAP]);
            segs[c] = seg;
        }
        // (A silent frame needs no transform.)
        if !silent {
            for c in 0..cc {
                let (seg, out) = (&segs[c], &mut x[c]);
                self.mdct(seg, out);
            }
        }
        let c = cc;
        self.was_silent = silent;
        // (A silent frame in a variable bit rate: the silence flag alone, 15 bits, in two bytes.)
        let len = if silent && self.vbr { 2 } else { self.bytes - 1 };
        let mut ec = Range::new(len);
        let total_bits = (len * 8) as i32;
        // (The configurations 28 … 31: CELT only, full band, 2.5 … 20 ms.)
        let toc = ((28 + lm as u8) << 3) | if c == 2 { 4 } else { 0 };
        if c == 1 {
            for i in 0..NB {
                self.old_e[0][i] = self.old_e[0][i].max(self.old_e[1][i]);
            }
        }
        // Silence flag.
        if ec.tell() == 1 {
            ec.bit_logp(silent, 15);
        }
        if silent {
            for e in self.old_e.iter_mut() {
                *e = [-28.0; NB];
            }
            ec.done();
            self.final_range = ec.rng;
            let mut p = Vec::with_capacity(len + 1);
            p.push(toc);
            p.extend_from_slice(&ec.buf);
            return p;
        }
        // Energies and shapes.
        let mut band_e = [[0f32; NB]; 2];
        let mut log_e = [[0f32; NB]; 2];
        for ch in 0..c {
            for i in 0..NB {
                let a = (EBANDS[i] as usize) << lm;
                let b = (EBANDS[i + 1] as usize) << lm;
                let s: f64 = x[ch][a..b].iter().map(|&v| v as f64 * v as f64).sum();
                let e = num::sqrt(1e-27 + s);
                band_e[ch][i] = e as f32;
                log_e[ch][i] = (num::log2(e) as f32 - E_MEANS[i]).clamp(-30.0, 40.0);
                let g = (1.0 / e.max(1e-15)) as f32;
                for v in &mut x[ch][a..b] {
                    *v *= g;
                }
            }
        }
        if total_bits >= ec.tell() + 16 {
            ec.bit_logp(false, 1); // no post-filter
        }
        if lm > 0 && ec.tell() + 3 <= total_bits {
            ec.bit_logp(false, 3); // not transient
        }
        let intra = self.first && ec.tell() + 3 <= total_bits;
        if ec.tell() + 3 <= total_bits {
            ec.bit_logp(intra, 3);
        }
        self.first = false;
        self.coarse(&mut ec, &log_e, intra, c, total_bits);
        // tf_change: all zero.
        {
            let mut budget = total_bits;
            let mut tell = ec.tell();
            let mut logp = 4;
            // (The bit of tf_select is kept back only for frames longer than 2.5 ms.)
            let rsv = (lm > 0 && tell + logp + 1 <= budget) as i32;
            budget -= rsv;
            for _ in 0..NB {
                if tell + logp <= budget {
                    ec.bit_logp(false, logp as u32);
                    tell = ec.tell();
                }
                logp = 5;
            }
        }
        if ec.tell() + 4 <= total_bits {
            ec.icdf(0, &SPREAD_ICDF, 5); // no spreading rotation
        }
        let mut cap = [0i32; NB];
        for i in 0..NB {
            let n = band_n(i) << lm;
            cap[i] = (CACHE_CAPS[NB * (2 * lm as usize + c - 1) + i] as i32 + 64) * c as i32 * n >> 2;
        }
        let total8 = total_bits << BITRES;
        let mut tell = ec.tell_frac();
        for i in 0..NB {
            if tell + (6 << BITRES) < total8 && 0 < cap[i] {
                ec.bit_logp(false, 6); // no boost
                tell = ec.tell_frac();
            }
        }
        if tell + (6 << BITRES) <= total8 {
            ec.icdf(5, &TRIM_ICDF, 7);
        }
        let bits = ((len as i32 * 8) << BITRES) - ec.tell_frac() - 1;
        let shape = Shape { end: NB, lm, c: c as i32, trim: 5, offsets: [0; NB] };
        let al = allocation(&mut ec, &cap, &shape, bits, self.dual);
        // Fine energy.
        for i in 0..NB {
            let f = al.fine[i];
            if f <= 0 {
                continue;
            }
            for ch in 0..c {
                let err = log_e[ch][i] - self.old_e[ch][i];
                let q2 = (((err + 0.5) * (1 << f) as f32) as i32).clamp(0, (1 << f) - 1);
                ec.bits(q2 as u32, f as u32);
                self.old_e[ch][i] += (q2 as f32 + 0.5) / (1 << f) as f32 - 0.5;
            }
        }
        // Shapes.
        let total_q = (len as i32) * (8 << BITRES);
        let mut balance = al.balance;
        for i in 0..NB {
            let n = (band_n(i) << lm) as usize;
            let a = (EBANDS[i] as usize) << lm;
            let tell = ec.tell_frac();
            if i != 0 {
                balance -= tell;
            }
            let mut remaining = total_q - tell - 1;
            let b = if i < al.coded {
                let cb = balance / 3.min(al.coded as i32 - i as i32);
                0.max(16383.min((remaining + 1).min(al.pulses[i] + cb)))
            } else {
                0
            };
            // (A band of one coefficient has its sign coded whenever a bit is left, even with nothing given to it.)
            if b > 0 || n == 1 {
                if c == 1 {
                    quant_mono(&mut ec, i, &x[0][a..a + n], b, &mut remaining, lm);
                } else if al.dual && i < al.intensity {
                    quant_mono(&mut ec, i, &x[0][a..a + n], b / 2, &mut remaining, lm);
                    quant_mono(&mut ec, i, &x[1][a..a + n], b / 2, &mut remaining, lm);
                } else {
                    let (l, r) = (&x[0][a..a + n], &x[1][a..a + n]);
                    quant_intensity(&mut ec, i, l, r, band_e[0][i], band_e[1][i], b, &mut remaining, lm);
                }
            }
            balance += al.pulses[i] + tell;
        }
        // The bits left go to the energies again.
        let mut left = total_bits - ec.tell();
        for prio in 0..2 {
            for i in 0..NB {
                if left < c as i32 {
                    break;
                }
                if al.fine[i] >= MAX_FINE_BITS || al.prio[i] != prio {
                    continue;
                }
                for ch in 0..c {
                    let err = log_e[ch][i] - self.old_e[ch][i];
                    let q2 = (err >= 0.0) as i32;
                    ec.bits(q2 as u32, 1);
                    self.old_e[ch][i] += (q2 as f32 - 0.5) / (1 << (al.fine[i] + 1)) as f32;
                    left -= 1;
                }
            }
        }
        if c == 1 {
            self.old_e[1] = self.old_e[0];
        }
        ec.done();
        self.final_range = ec.rng;
        let mut p = Vec::with_capacity(self.bytes);
        p.push(toc);
        p.extend_from_slice(&ec.buf);
        p
    }

    fn coarse(&mut self, ec: &mut Range, log_e: &[[f32; NB]; 2], intra: bool, c: usize, total_bits: i32) {
        let lm = self.lm as usize;
        let prob = &E_PROB_MODEL[(lm * 2 + intra as usize) * 42..][..42];
        let (coef, beta) = if intra { (0.0, BETA_INTRA) } else { (PRED_COEF[lm], BETA_COEF[lm]) };
        let budget = total_bits;
        let mut prev = [0f32; 2];
        for i in 0..NB {
            for ch in 0..c {
                let tell = ec.tell();
                let old = self.old_e[ch][i].max(-9.0);
                let f = log_e[ch][i] - coef * old - prev[ch];
                let mut qi = num_floor(f + 0.5).clamp(-60, 60);
                // Keep some room for the rest of the frame.
                let left = budget - tell;
                let bands_left = ((NB - i) * c) as i32;
                if left < 24 + 6 * bands_left {
                    qi = qi.clamp(-1, 1);
                } else if left < 48 + 12 * bands_left {
                    qi = qi.clamp(-3, 3);
                }
                if budget - tell >= 15 {
                    let pi = 2 * i.min(20);
                    let fs0 = (prob[pi] as u32) << 7;
                    let decay = (prob[pi + 1] as u32) << 6;
                    loop {
                        if let Some((fl, fs)) = laplace_interval(qi, fs0, decay) {
                            ec.encode(fl, fl + fs, 32768);
                            break;
                        }
                        qi -= qi.signum();
                    }
                } else if budget - tell >= 2 {
                    qi = qi.clamp(-1, 1);
                    let s = if qi == 0 { 0 } else if qi < 0 { 1 } else { 2 };
                    ec.icdf(s, &SMALL_ENERGY_ICDF, 2);
                } else if budget - tell >= 1 {
                    qi = qi.clamp(-1, 0);
                    ec.bit_logp(qi == -1, 1);
                } else {
                    qi = -1;
                }
                let q = qi as f32;
                self.old_e[ch][i] = coef * old + prev[ch] + q;
                prev[ch] = prev[ch] + q - beta * q;
            }
        }
    }
}

/// A complex FFT (forward) of `x`, whose length divides that of the table `tw` (W^e = e^(-2 pi i e / len)) by `step`:
/// split by the smallest of 2, 3, 5 (or done directly), the parts made, then put together.
fn fft(x: &[(f64, f64)], tw: &[(f64, f64)], step: usize) -> Vec<(f64, f64)> {
    let n = x.len();
    if n <= 1 {
        return x.to_vec();
    }
    let p = [2usize, 3, 5].into_iter().find(|p| n % p == 0).unwrap_or(n);
    let q = n / p;
    let parts: Vec<Vec<(f64, f64)>> = if q == 1 {
        x.iter().map(|&c| vec![c]).collect()
    } else {
        (0..p).map(|r| fft(&(0..q).map(|t| x[t * p + r]).collect::<Vec<_>>(), tw, step * p)).collect()
    };
    let mut out = vec![(0.0, 0.0); n];
    for (k, o) in out.iter_mut().enumerate() {
        let (mut ar, mut ai) = (0.0, 0.0);
        for (r, part) in parts.iter().enumerate() {
            let (xr, xi) = part[k % q];
            let (c, s) = tw.get((r * k % n) * step).copied().unwrap_or((1.0, 0.0));
            ar += xr * c - xi * s;
            ai += xr * s + xi * c;
        }
        *o = (ar, ai);
    }
    out
}

fn num_floor(x: f32) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let t = x as i32;
    if (t as f32) > x { t - 1 } else { t }
}

/// An Ogg Opus file (RFC 7845) of `packets` (each 20 ms); the last `trim` samples of the last packet are cut
/// (the granule counts every decoded sample, the first `DELAY` too).
pub fn ogg_file(channels: u8, packets: &[Vec<u8>], trim: usize) -> Vec<u8> {
    ogg_file_of(channels, packets, trim, FRAME)
}

/// The same, with packets of `frame` samples each.
pub fn ogg_file_of(channels: u8, packets: &[Vec<u8>], trim: usize, frame: usize) -> Vec<u8> {
    let serial: u32 = 0x4359_4255; // "CYBU"
    let mut out = Vec::new();
    let mut seq = 0u32;
    let mut head = Vec::new();
    head.extend_from_slice(b"OpusHead");
    head.push(1);
    head.push(channels);
    head.extend_from_slice(&(DELAY as u16).to_le_bytes());
    head.extend_from_slice(&48_000u32.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes());
    head.push(0);
    page(&mut out, serial, &mut seq, 2, 0, &[&head]);
    let mut tags = Vec::new();
    tags.extend_from_slice(b"OpusTags");
    let vendor = b"Cyber Universe";
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes());
    page(&mut out, serial, &mut seq, 0, 0, &[&tags]);
    let mut granule = 0u64;
    let mut i = 0;
    while i < packets.len() {
        // Up to 50 packets (1 s) per page, at most 255 lacing values.
        let mut group: Vec<&[u8]> = Vec::new();
        let mut lacing = 0;
        while i < packets.len() && group.len() < 50 {
            let l = packets[i].len() / 255 + 1;
            if lacing + l > 255 {
                break;
            }
            lacing += l;
            group.push(&packets[i]);
            granule += frame as u64;
            i += 1;
        }
        if group.is_empty() {
            break;
        }
        let last = i == packets.len();
        let g = if last { granule.saturating_sub(trim as u64) } else { granule };
        page(&mut out, serial, &mut seq, if last { 4 } else { 0 }, g, &group);
    }
    out
}

fn page(out: &mut Vec<u8>, serial: u32, seq: &mut u32, kind: u8, granule: u64, packets: &[&[u8]]) {
    let start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0);
    out.push(kind);
    out.extend_from_slice(&granule.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    *seq += 1;
    let crc_at = out.len();
    out.extend_from_slice(&[0; 4]);
    let mut lacing = Vec::new();
    for p in packets {
        let mut l = p.len();
        while l >= 255 {
            lacing.push(255u8);
            l -= 255;
        }
        lacing.push(l as u8);
    }
    out.push(lacing.len() as u8);
    out.extend_from_slice(&lacing);
    for p in packets {
        out.extend_from_slice(p);
    }
    let crc = crate::ogg::crc(&out[start..]);
    out[crc_at..crc_at + 4].copy_from_slice(&crc.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laplace_covers_the_range() {
        // Every interval lies inside 32768 and the intervals of successive values do not overlap.
        let (fs0, decay) = ((72u32) << 7, (127u32) << 6);
        let mut seen = Vec::new();
        for v in -40..=40 {
            if let Some((fl, fs)) = laplace_interval(v, fs0, decay) {
                assert!(fl + fs <= 32768 && fs > 0);
                seen.push((fl, fl + fs));
            }
        }
        seen.sort();
        for w in seen.windows(2) {
            assert!(w[0].1 <= w[1].0);
        }
    }

    #[test]
    fn pvq_index_is_inside() {
        let mut ec = Range::new(64);
        pvq_encode(&mut ec, &[0.5, -0.5, 0.1, 0.0], 5);
        assert!(!ec.error);
    }
}
