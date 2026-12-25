//! JPEG pictures (ITU-T T.81 | ISO/IEC 10918-1, with the JFIF 1.02 colours): the decoder for the sequential
//! (baseline and extended, 8 bits) and progressive Huffman kinds, and a baseline encoder for `<canvas>`.
//! Never panics; the decoder takes the most pixels it may make.

use alloc::vec;
use alloc::vec::Vec;

/// Natural order of the coefficients that come one after the other in the file (T.81 figure 5).
const ZIGZAG: [u8; 64] = zigzag();

const fn zigzag() -> [u8; 64] {
    let mut z = [0u8; 64];
    let (mut x, mut y, mut i) = (0i32, 0i32, 0usize);
    while i < 64 {
        z[i] = (y * 8 + x) as u8;
        i += 1;
        if (x + y) % 2 == 0 {
            // Up and to the right.
            if x == 7 {
                y += 1;
            } else if y == 0 {
                x += 1;
            } else {
                x += 1;
                y -= 1;
            }
        } else if y == 7 {
            x += 1;
        } else if x == 0 {
            y += 1;
        } else {
            x -= 1;
            y += 1;
        }
    }
    z
}

/// A decoded picture: `w × h` pixels, RGBA, alpha always 255.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

pub fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 3 && b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff
}

/// `C(u)/2 · cos((2x+1)uπ/16)`, by `[x][u]`: the same for the forward and the inverse transform.
fn basis() -> [[f32; 8]; 8] {
    let mut m = [[0f32; 8]; 8];
    for (x, row) in m.iter_mut().enumerate() {
        for (u, v) in row.iter_mut().enumerate() {
            let c = if u == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            let (_, cos) = crate::num::sin_cos((2 * x + 1) as f64 * u as f64 * core::f64::consts::PI / 16.0);
            *v = (c / 2.0 * cos) as f32;
        }
    }
    m
}

fn round_i32(v: f32) -> i32 {
    if v >= 0.0 { (v + 0.5) as i32 } else { (v - 0.5) as i32 }
}

fn clamp8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

// ---------------------------------------------------------------------------------------------- decoding

#[derive(Clone)]
struct Huffman {
    /// For the first 9 bits: (length, value); length 0 = longer code.
    fast: Vec<(u8, u8)>,
    /// Per length 1..=16: the largest code (or -1), the index of its first value, the first code.
    max: [i32; 17],
    first_index: [i32; 17],
    first_code: [i32; 17],
    values: Vec<u8>,
}

const FAST: u32 = 9;

impl Huffman {
    fn new(counts: &[u8; 16], values: &[u8]) -> Option<Huffman> {
        let mut h = Huffman { fast: vec![(0, 0); 1 << FAST], max: [-1; 17], first_index: [0; 17], first_code: [0; 17], values: values.to_vec() };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16usize {
            let n = counts[len - 1] as usize;
            h.first_index[len] = k as i32;
            h.first_code[len] = code;
            for _ in 0..n {
                if code >= 1 << len {
                    return None;
                }
                if len as u32 <= FAST {
                    let shift = FAST - len as u32;
                    let from = (code as usize) << shift;
                    for e in &mut h.fast[from..from + (1 << shift)] {
                        *e = (len as u8, *values.get(k)?);
                    }
                }
                code += 1;
                k += 1;
            }
            if n > 0 {
                h.max[len] = code - 1;
            }
            code <<= 1;
        }
        (k == values.len()).then_some(h)
    }
}

/// The bits of one entropy-coded segment. Past its end (a marker or the end of the file) it gives ones, as the
/// padding does, and `ended` is set.
struct Bits<'a> {
    b: &'a [u8],
    at: usize,
    hold: u64,
    n: u32,
    /// The marker that ended the segment.
    marker: Option<u8>,
    /// Bytes of padding given since then.
    pad: u32,
}

impl<'a> Bits<'a> {
    fn fill(&mut self) {
        while self.n <= 56 {
            let mut v = 0xff;
            if self.marker.is_some() {
                self.pad += 1;
            } else {
                match self.b.get(self.at) {
                    None => self.marker = Some(0xd9),
                    Some(&0xff) => {
                        // Skip fill bytes.
                        let mut j = self.at + 1;
                        while self.b.get(j) == Some(&0xff) {
                            j += 1;
                        }
                        match self.b.get(j) {
                            Some(&0) => {
                                self.at = j + 1;
                            }
                            Some(&m) => {
                                self.marker = Some(m);
                                self.at = j - 1;
                            }
                            None => {
                                self.marker = Some(0xd9);
                                self.at = j;
                            }
                        }
                    }
                    Some(&x) => {
                        v = x;
                        self.at += 1;
                    }
                }
            }
            self.hold |= (v as u64) << (56 - self.n);
            self.n += 8;
        }
    }
    fn peek(&mut self, n: u32) -> u32 {
        if self.n < n {
            self.fill();
        }
        (self.hold >> (64 - n)) as u32
    }
    fn skip(&mut self, n: u32) {
        self.hold <<= n;
        self.n -= n.min(self.n);
    }
    fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek(n);
        self.skip(n);
        v
    }
    fn bit(&mut self) -> bool {
        self.bits(1) == 1
    }
    /// A value of `s` bits, made signed (T.81 F.2.2.1, EXTEND).
    fn signed(&mut self, s: u32) -> i32 {
        if s == 0 {
            return 0;
        }
        let s = s.min(16);
        let v = self.bits(s) as i32;
        if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
    }
    fn decode(&mut self, h: &Huffman) -> u8 {
        let top = self.peek(16) as i32;
        let (len, v) = h.fast[(top >> (16 - FAST)) as usize];
        if len > 0 {
            self.skip(len as u32);
            return v;
        }
        for len in FAST as usize + 1..=16 {
            let code = top >> (16 - len);
            if code <= h.max[len] {
                self.skip(len as u32);
                let i = h.first_index[len] + code - h.first_code[len];
                return h.values.get(i as usize).copied().unwrap_or(0);
            }
        }
        // Not a code: the segment is broken.
        self.skip(16);
        0
    }
    /// Drops what is held and goes past the marker that ended the segment, if it is a restart.
    fn restart(&mut self) {
        self.hold = 0;
        self.n = 0;
        if let Some(m) = self.marker {
            if (0xd0..=0xd7).contains(&m) {
                self.at += 2;
                self.marker = None;
                self.pad = 0;
            }
        } else {
            // Look for the next restart marker.
            while self.at + 1 < self.b.len() {
                if self.b[self.at] == 0xff && (0xd0..=0xd7).contains(&self.b[self.at + 1]) {
                    self.at += 2;
                    return;
                }
                if self.b[self.at] == 0xff && self.b[self.at + 1] != 0 && self.b[self.at + 1] != 0xff {
                    self.marker = Some(self.b[self.at + 1]);
                    return;
                }
                self.at += 1;
            }
            self.marker = Some(0xd9);
        }
    }
}

#[derive(Clone)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    /// Blocks in a row and in a column, MCUs counted whole.
    bw: usize,
    bh: usize,
    /// Its own size in pixels.
    pw: usize,
    ph: usize,
    coef: Vec<i16>,
    dc: i32,
}

struct Frame {
    w: usize,
    h: usize,
    progressive: bool,
    hmax: usize,
    vmax: usize,
    mcux: usize,
    mcuy: usize,
    comps: Vec<Component>,
}

/// Decodes a JPEG file. `None` = not one, a kind not known here (arithmetic, lossless, 12 bits), more than
/// `max_pixels`, or broken before its picture began. A picture broken later is given with what was there.
pub fn decode(b: &[u8], max_pixels: usize) -> Option<Picture> {
    if !is_jpeg(b) {
        return None;
    }
    let mut q = [[1u16; 64]; 4];
    let mut dc: [Option<Huffman>; 4] = [None, None, None, None];
    let mut ac: [Option<Huffman>; 4] = [None, None, None, None];
    let mut frame: Option<Frame> = None;
    let mut restart = 0usize;
    let mut adobe: Option<u8> = None;
    let mut jfif = false;
    let mut eobrun = 0u32;
    let mut i = 2;
    let mut scans = 0;
    loop {
        // The next marker.
        while b.get(i).is_some_and(|&x| x != 0xff) {
            i += 1;
        }
        while b.get(i) == Some(&0xff) {
            i += 1;
        }
        let Some(&m) = b.get(i) else { break };
        i += 1;
        if m == 0xd9 {
            break;
        }
        if (0xd0..=0xd7).contains(&m) || m == 0x01 || m == 0xd8 || m == 0 {
            continue;
        }
        let len = u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize;
        if len < 2 {
            break;
        }
        let end = (i + len).min(b.len());
        let seg = &b[i + 2..end];
        i = end;
        match m {
            0xdb => {
                let mut s = seg;
                while let Some(&pq) = s.first() {
                    let (precise, t) = (pq >> 4, (pq & 15) as usize);
                    let n = if precise == 0 { 64 } else { 128 };
                    if t > 3 || s.len() < 1 + n {
                        break;
                    }
                    for k in 0..64 {
                        let v = if precise == 0 { s[1 + k] as u16 } else { u16::from_be_bytes([s[1 + 2 * k], s[2 + 2 * k]]) };
                        q[t][ZIGZAG[k] as usize] = v.max(1);
                    }
                    s = &s[1 + n..];
                }
            }
            0xc4 => {
                let mut s = seg;
                while s.len() >= 17 {
                    let (class, t) = (s[0] >> 4, (s[0] & 15) as usize);
                    let counts: [u8; 16] = s[1..17].try_into().ok()?;
                    let n: usize = counts.iter().map(|&c| c as usize).sum();
                    if t > 3 || class > 1 || s.len() < 17 + n || n > 256 {
                        break;
                    }
                    let h = Huffman::new(&counts, &s[17..17 + n]);
                    if class == 0 { dc[t] = h } else { ac[t] = h }
                    s = &s[17 + n..];
                }
            }
            0xdd => restart = u16::from_be_bytes([*seg.first()?, *seg.get(1)?]) as usize,
            0xe0 => jfif |= seg.starts_with(b"JFIF\0"),
            0xee => {
                if seg.starts_with(b"Adobe") && seg.len() >= 12 {
                    adobe = Some(seg[11]);
                }
            }
            0xc0..=0xc2 => {
                if frame.is_some() || seg.len() < 6 || seg[0] != 8 {
                    return None;
                }
                let h = u16::from_be_bytes([seg[1], seg[2]]) as usize;
                let w = u16::from_be_bytes([seg[3], seg[4]]) as usize;
                let n = seg[5] as usize;
                if w == 0 || h == 0 || !(n == 1 || n == 3 || n == 4) || seg.len() < 6 + 3 * n || w.checked_mul(h)? > max_pixels {
                    return None;
                }
                let mut comps = Vec::new();
                for k in 0..n {
                    let c = &seg[6 + 3 * k..9 + 3 * k];
                    let (hs, vs) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&hs) || !(1..=4).contains(&vs) || c[2] > 3 {
                        return None;
                    }
                    comps.push(Component { id: c[0], h: hs, v: vs, tq: c[2] as usize, bw: 0, bh: 0, pw: 0, ph: 0, coef: Vec::new(), dc: 0 });
                }
                let hmax = comps.iter().map(|c| c.h).max()?;
                let vmax = comps.iter().map(|c| c.v).max()?;
                let (mcux, mcuy) = (w.div_ceil(8 * hmax), h.div_ceil(8 * vmax));
                let mut blocks = 0usize;
                for c in &mut comps {
                    c.pw = (w * c.h).div_ceil(hmax);
                    c.ph = (h * c.v).div_ceil(vmax);
                    c.bw = mcux * c.h;
                    c.bh = mcuy * c.v;
                    blocks = blocks.checked_add(c.bw.checked_mul(c.bh)?)?;
                }
                // At most 8 blocks of coefficients for each pixel allowed (4 components at full size need 4).
                if blocks.checked_mul(64)? > max_pixels.saturating_mul(8).max(64 * 64) {
                    return None;
                }
                for c in &mut comps {
                    c.coef = vec![0; c.bw * c.bh * 64];
                }
                frame = Some(Frame { w, h, progressive: m == 0xc2, hmax, vmax, mcux, mcuy, comps });
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xda => {
                let f = frame.as_mut()?;
                let n = *seg.first()? as usize;
                if n == 0 || n > 4 || seg.len() < 1 + 2 * n + 3 {
                    break;
                }
                let mut list = Vec::new();
                for k in 0..n {
                    let (id, t) = (seg[1 + 2 * k], seg[2 + 2 * k]);
                    let c = f.comps.iter().position(|c| c.id == id)?;
                    list.push((c, (t >> 4) as usize & 3, (t & 15) as usize & 3));
                }
                let p = &seg[1 + 2 * n..];
                let (ss, se, ah, al) = (p[0] as usize, p[1] as usize, (p[2] >> 4) as u32, (p[2] & 15) as u32);
                let mut bits = Bits { b, at: i, hold: 0, n: 0, marker: None, pad: 0 };
                let ok = scan(f, &list, &dc, &ac, (ss, se, ah, al), restart, &mut bits, &mut eobrun);
                scans += 1;
                // Go on from the marker that ended the segment.
                i = bits.at.min(b.len());
                if !ok {
                    break;
                }
            }
            _ => {}
        }
    }
    let f = frame?;
    if scans == 0 {
        return None;
    }
    Some(finish(f, &q, adobe, jfif))
}

type Tables = [Option<Huffman>; 4];

/// One scan (T.81 F.2 for the sequential kinds, G.1.2 for the progressive one). `false` = it cannot be read.
#[allow(clippy::too_many_arguments)]
fn scan(f: &mut Frame, list: &[(usize, usize, usize)], dc: &Tables, ac: &Tables, (ss, se, ah, al): (usize, usize, u32, u32), restart: usize, bits: &mut Bits, eobrun: &mut u32) -> bool {
    if !f.progressive && (ss != 0 || se != 63 || ah != 0 || al != 0) {
        return false;
    }
    if f.progressive && (se > 63 || ss > se || (ss == 0 && se != 0) || (ss > 0 && list.len() != 1) || al > 13) {
        return false;
    }
    let need_dc = ss == 0 && ah == 0;
    let need_ac = se > 0;
    for &(c, td, ta) in list {
        if (need_dc && dc[td].is_none()) || (need_ac && ac[ta].is_none()) {
            return false;
        }
        f.comps[c].dc = 0;
    }
    *eobrun = 0;
    let empty = Huffman { fast: vec![(0, 0); 1 << FAST], max: [-1; 17], first_index: [0; 17], first_code: [0; 17], values: Vec::new() };
    // Which blocks, in order: for one component its own blocks, else the MCUs.
    let one = list.len() == 1;
    let (units_x, units_y) = if one {
        let c = &f.comps[list[0].0];
        (c.pw.div_ceil(8), c.ph.div_ceil(8))
    } else {
        (f.mcux, f.mcuy)
    };
    let total = units_x * units_y;
    let mut left = restart;
    for unit in 0..total {
        if restart > 0 {
            if left == 0 {
                bits.restart();
                for &(c, ..) in list {
                    f.comps[c].dc = 0;
                }
                *eobrun = 0;
                left = restart;
            }
            left -= 1;
        }
        let (ux, uy) = (unit % units_x, unit / units_x);
        for &(ci, td, ta) in list {
            let c = &mut f.comps[ci];
            let (hd, vd) = if one { (1, 1) } else { (c.h, c.v) };
            for by in 0..vd {
                for bx in 0..hd {
                    let (x, y) = (ux * hd + bx, uy * vd + by);
                    if x >= c.bw || y >= c.bh {
                        continue;
                    }
                    let at = (y * c.bw + x) * 64;
                    let Some(block) = c.coef.get_mut(at..at + 64) else { return false };
                    let d = dc[td].as_ref().unwrap_or(&empty);
                    let a = ac[ta].as_ref().unwrap_or(&empty);
                    if !f.progressive {
                        let t = bits.decode(d) as u32;
                        c.dc = c.dc.wrapping_add(bits.signed(t));
                        block[0] = c.dc as i16;
                        let mut k = 1;
                        while k < 64 {
                            let rs = bits.decode(a);
                            let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
                            if s == 0 {
                                if r != 15 {
                                    break;
                                }
                                k += 16;
                                continue;
                            }
                            k += r;
                            if k > 63 {
                                break;
                            }
                            block[ZIGZAG[k] as usize] = bits.signed(s) as i16;
                            k += 1;
                        }
                    } else if ss == 0 {
                        if ah == 0 {
                            let t = bits.decode(d) as u32;
                            c.dc = c.dc.wrapping_add(bits.signed(t));
                            block[0] = (c.dc.wrapping_shl(al)) as i16;
                        } else if bits.bit() {
                            block[0] |= (1i32 << al) as i16;
                        }
                    } else if ah == 0 {
                        progressive_ac_first(bits, a, block, ss, se, al, eobrun);
                    } else {
                        progressive_ac_refine(bits, a, block, ss, se, al, eobrun);
                    }
                }
            }
        }
        if bits.pad > 256 && bits.marker.is_some_and(|m| !(0xd0..=0xd7).contains(&m)) {
            // The data ended early: keep what came.
            return true;
        }
    }
    // Leave the reader on the marker that ends the scan.
    if bits.marker.is_none() {
        while bits.at + 1 < bits.b.len() && !(bits.b[bits.at] == 0xff && bits.b[bits.at + 1] != 0 && bits.b[bits.at + 1] != 0xff) {
            bits.at += 1;
        }
    }
    true
}

fn progressive_ac_first(bits: &mut Bits, a: &Huffman, block: &mut [i16], ss: usize, se: usize, al: u32, eobrun: &mut u32) {
    if *eobrun > 0 {
        *eobrun -= 1;
        return;
    }
    let mut k = ss;
    while k <= se {
        let rs = bits.decode(a);
        let (r, s) = ((rs >> 4) as u32, (rs & 15) as u32);
        if s == 0 {
            if r < 15 {
                *eobrun = (1u32 << r) - 1 + bits.bits(r);
                break;
            }
            k += 16;
            continue;
        }
        k += r as usize;
        if k > 63 {
            break;
        }
        block[ZIGZAG[k] as usize] = bits.signed(s).wrapping_shl(al) as i16;
        k += 1;
    }
}

fn progressive_ac_refine(bits: &mut Bits, a: &Huffman, block: &mut [i16], ss: usize, se: usize, al: u32, eobrun: &mut u32) {
    let (p1, m1) = ((1i32 << al) as i16, (-1i32 << al) as i16);
    let correct = |bits: &mut Bits, v: &mut i16| {
        if bits.bit() && *v & p1 == 0 {
            *v = v.wrapping_add(if *v >= 0 { p1 } else { m1 });
        }
    };
    let mut k = ss;
    if *eobrun == 0 {
        while k <= se {
            let rs = bits.decode(a);
            let (mut r, s) = ((rs >> 4) as u32, (rs & 15) as u32);
            let mut new = 0i16;
            if s != 0 {
                new = if bits.bit() { p1 } else { m1 };
            } else if r != 15 {
                *eobrun = (1u32 << r) + bits.bits(r);
                break;
            }
            while k <= se {
                let v = &mut block[ZIGZAG[k] as usize];
                if *v != 0 {
                    correct(bits, v);
                } else {
                    if r == 0 {
                        if new != 0 {
                            *v = new;
                        }
                        k += 1;
                        break;
                    }
                    r -= 1;
                }
                k += 1;
            }
        }
    }
    if *eobrun > 0 {
        while k <= se {
            let v = &mut block[ZIGZAG[k] as usize];
            if *v != 0 {
                correct(bits, v);
            }
            k += 1;
        }
        *eobrun -= 1;
    }
}

/// The coefficients made into pixels: dequantized, transformed back, brought to full size, made RGB.
fn finish(f: Frame, q: &[[u16; 64]; 4], adobe: Option<u8>, jfif: bool) -> Picture {
    let m = basis();
    let mut planes: Vec<(Vec<u8>, usize, usize)> = Vec::new();
    for c in &f.comps {
        let (stride, rows) = (c.bw * 8, c.bh * 8);
        let mut out = vec![0u8; stride * rows];
        let t = &q[c.tq];
        let mut tmp = [0f32; 64];
        for by in 0..c.bh {
            for bx in 0..c.bw {
                let at = (by * c.bw + bx) * 64;
                let block = &c.coef[at..at + 64];
                let mut px = [128u8; 64];
                if block[1..].iter().all(|&v| v == 0) {
                    let v = clamp8(round_i32(block[0] as f32 * t[0] as f32 / 8.0) + 128);
                    px = [v; 64];
                } else {
                    // Rows: tmp[y][x] = Σu M[x][u] F[y][u]; then columns.
                    for y in 0..8 {
                        for x in 0..8 {
                            let mut s = 0f32;
                            for u in 0..8 {
                                s += m[x][u] * (block[y * 8 + u] as f32 * t[y * 8 + u] as f32);
                            }
                            tmp[y * 8 + x] = s;
                        }
                    }
                    for x in 0..8 {
                        for y in 0..8 {
                            let mut s = 0f32;
                            for v in 0..8 {
                                s += m[y][v] * tmp[v * 8 + x];
                            }
                            px[y * 8 + x] = clamp8(round_i32(s) + 128);
                        }
                    }
                }
                for y in 0..8 {
                    let o = (by * 8 + y) * stride + bx * 8;
                    out[o..o + 8].copy_from_slice(&px[y * 8..y * 8 + 8]);
                }
            }
        }
        // Brought to the size of the picture.
        let full = if c.h == f.hmax && c.v == f.vmax {
            out
        } else {
            upsample(&out, stride, c.pw, c.ph, f.w, f.h, c.h, c.v, f.hmax, f.vmax)
        };
        let stride = if full.len() == f.w * f.h { f.w } else { stride };
        planes.push((full, stride, 0));
    }
    let (w, h) = (f.w, f.h);
    let mut rgba = vec![255u8; w * h * 4];
    let at = |p: &(Vec<u8>, usize, usize), x: usize, y: usize| p.0.get(y * p.1 + x).copied().unwrap_or(0) as f32;
    let rgb_ids = f.comps.len() == 3 && f.comps[0].id == b'R' && f.comps[1].id == b'G' && f.comps[2].id == b'B';
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            let ycc = |a: f32, cb: f32, cr: f32| {
                let (cb, cr) = (cb - 128.0, cr - 128.0);
                [round_i32(a + 1.402 * cr), round_i32(a - 0.344_136 * cb - 0.714_136 * cr), round_i32(a + 1.772 * cb)].map(clamp8)
            };
            let px = match planes.len() {
                1 => {
                    let v = at(&planes[0], x, y) as u8;
                    [v, v, v]
                }
                3 => {
                    let (a, b2, c) = (at(&planes[0], x, y), at(&planes[1], x, y), at(&planes[2], x, y));
                    if adobe == Some(0) || (adobe.is_none() && !jfif && rgb_ids) { [a as u8, b2 as u8, c as u8] } else { ycc(a, b2, c) }
                }
                _ => {
                    let (a, b2, c, k) = (at(&planes[0], x, y), at(&planes[1], x, y), at(&planes[2], x, y), at(&planes[3], x, y));
                    // YCCK: the colour part is YCbCr of the inks' complements (T.872 / Adobe).
                    let cmy = if adobe == Some(2) { ycc(a, b2, c).map(|v| 255.0 - v as f32) } else { [a, b2, c] };
                    // Adobe writes the inks inverted (255 = none); without its mark they are taken as they are.
                    let (cmy, k) = if adobe.is_some() { (cmy, k) } else { (cmy.map(|v| 255.0 - v), 255.0 - k) };
                    cmy.map(|v| clamp8(round_i32(v * k / 255.0)))
                }
            };
            rgba[o..o + 3].copy_from_slice(&px);
        }
    }
    Picture { w: w as u32, h: h as u32, rgba }
}

/// A plane of `pw × ph` (in a buffer `stride` wide) made `w × h`. Twice as wide or high: the samples sit between
/// the pixels (JFIF), so each new one is 3/4 the nearer sample and 1/4 the farther; other ratios repeat samples.
#[allow(clippy::too_many_arguments)]
fn upsample(p: &[u8], stride: usize, pw: usize, ph: usize, w: usize, h: usize, ch: usize, cv: usize, hmax: usize, vmax: usize) -> Vec<u8> {
    let get = |x: isize, y: isize| -> i32 {
        let x = x.clamp(0, pw.max(1) as isize - 1) as usize;
        let y = y.clamp(0, ph.max(1) as isize - 1) as usize;
        p.get(y * stride + x).copied().unwrap_or(0) as i32
    };
    let mut out = vec![0u8; w * h];
    let twice_x = hmax == 2 * ch;
    let twice_y = vmax == 2 * cv;
    let same_x = hmax == ch;
    let same_y = vmax == cv;
    for y in 0..h {
        for x in 0..w {
            let v = if (twice_x || same_x) && (twice_y || same_y) && !(same_x && same_y) {
                // Weights 3:1 on the axes that are twice as dense.
                let (sx, nx) = if twice_x { ((x / 2) as isize, if x % 2 == 0 { -1 } else { 1 }) } else { (x as isize, 0) };
                let (sy, ny) = if twice_y { ((y / 2) as isize, if y % 2 == 0 { -1 } else { 1 }) } else { (y as isize, 0) };
                let col = |xx: isize| if twice_y { 3 * get(xx, sy) + get(xx, sy + ny) } else { 4 * get(xx, sy) };
                let s = if twice_x { 3 * col(sx) + col(sx + nx) } else { 4 * col(sx) };
                (s + 8) >> 4
            } else {
                get((x * ch / hmax) as isize, (y * cv / vmax) as isize)
            };
            out[y * w + x] = v.clamp(0, 255) as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------- encoding

// The example tables of T.81 annex K (K.1, K.3), in the natural order (quantization) and as BITS / HUFFVAL.
const Q_LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120,
    101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const Q_CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72,
    0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
    0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
    0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1,
    0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a,
    0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// (code, length) of every value of a table (T.81 annex C).
fn codes(bits: &[u8; 16], values: &[u8]) -> [(u16, u8); 256] {
    let mut out = [(0u16, 0u8); 256];
    let (mut code, mut k) = (0u32, 0usize);
    for (len, &n) in bits.iter().enumerate() {
        for _ in 0..n {
            if let Some(&v) = values.get(k) {
                out[v as usize] = (code as u16, len as u8 + 1);
            }
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

struct Writer {
    out: Vec<u8>,
    hold: u32,
    n: u32,
}

impl Writer {
    fn put(&mut self, v: u32, n: u32) {
        if n == 0 {
            return;
        }
        self.hold = (self.hold << n) | (v & ((1 << n) - 1));
        self.n += n;
        while self.n >= 8 {
            let byte = (self.hold >> (self.n - 8)) as u8;
            self.out.push(byte);
            if byte == 0xff {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.hold &= (1 << self.n) - 1;
    }
    fn code(&mut self, c: (u16, u8)) {
        self.put(c.0 as u32, c.1 as u32);
    }
    fn end(&mut self) {
        if self.n > 0 {
            self.put(0x7f, 8 - self.n);
        }
    }
}

/// Bits needed for |v| (the "category" of T.81 F.1.2.1).
fn size_of(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

/// Encodes `w × h` RGB pixels (3 bytes each) as a baseline JFIF file, chroma halved both ways.
/// `quality` from 0 to 1 scales the example tables of T.81 annex K. `None` = too big for JPEG, or no pixels.
pub fn encode(w: u32, h: u32, rgb: &[u8], quality: f64) -> Option<Vec<u8>> {
    let (wu, hu) = (w as usize, h as usize);
    if w == 0 || h == 0 || w > 65535 || h > 65535 || rgb.len() < wu.checked_mul(hu)?.checked_mul(3)? {
        return None;
    }
    let q = if quality.is_nan() { 92 } else { ((quality.clamp(0.0, 1.0) * 100.0 + 0.5) as u32).clamp(1, 100) };
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let table = |base: &[u8; 64]| -> [u8; 64] { core::array::from_fn(|i| ((base[i] as u32 * scale + 50) / 100).clamp(1, 255) as u8) };
    let (ql, qc) = (table(&Q_LUMA), table(&Q_CHROMA));
    let mut out = Vec::with_capacity(wu * hu / 4 + 1024);
    out.extend([0xff, 0xd8]);
    out.extend([0xff, 0xe0, 0, 16]);
    out.extend(b"JFIF\0");
    out.extend([1, 1, 0, 0, 1, 0, 1, 0, 0]);
    for (t, tab) in [(0u8, &ql), (1, &qc)] {
        out.extend([0xff, 0xdb, 0, 67, t]);
        out.extend((0..64).map(|k| tab[ZIGZAG[k] as usize]));
    }
    out.extend([0xff, 0xc0, 0, 17, 8]);
    out.extend((h as u16).to_be_bytes());
    out.extend((w as u16).to_be_bytes());
    out.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    for (class, bits, values) in [(0x00u8, &DC_LUMA_BITS, &DC_VALUES[..]), (0x10, &AC_LUMA_BITS, &AC_LUMA_VALUES[..]), (0x01, &DC_CHROMA_BITS, &DC_VALUES[..]), (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALUES[..])] {
        let len = 2 + 1 + 16 + values.len();
        out.extend([0xff, 0xc4]);
        out.extend((len as u16).to_be_bytes());
        out.push(class);
        out.extend(bits);
        out.extend(values);
    }
    out.extend([0xff, 0xda, 0, 12, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    let tables = [(codes(&DC_LUMA_BITS, &DC_VALUES), codes(&AC_LUMA_BITS, &AC_LUMA_VALUES)), (codes(&DC_CHROMA_BITS, &DC_VALUES), codes(&AC_CHROMA_BITS, &AC_CHROMA_VALUES))];
    let m = basis();
    let mut wr = Writer { out, hold: 0, n: 0 };
    let mut pred = [0i32; 3];
    let px = |x: usize, y: usize| -> [f32; 3] {
        let (x, y) = (x.min(wu - 1), y.min(hu - 1));
        let o = (y * wu + x) * 3;
        let (r, g, b) = (rgb[o] as f32, rgb[o + 1] as f32, rgb[o + 2] as f32);
        [0.299 * r + 0.587 * g + 0.114 * b, -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0, 0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0]
    };
    let mut block = |wr: &mut Writer, samples: &[f32; 64], comp: usize, quant: &[u8; 64]| {
        // F = Mᵀ f M, quantized.
        let mut tmp = [0f32; 64];
        for y in 0..8 {
            for u in 0..8 {
                tmp[y * 8 + u] = (0..8).map(|x| m[x][u] * (samples[y * 8 + x] - 128.0)).sum();
            }
        }
        let mut z = [0i32; 64];
        for v in 0..8 {
            for u in 0..8 {
                let f: f32 = (0..8).map(|y| m[y][v] * tmp[y * 8 + u]).sum();
                z[v * 8 + u] = round_i32(f / quant[v * 8 + u] as f32);
            }
        }
        let (dc, ac) = &tables[comp.min(1)];
        let diff = z[0] - pred[comp];
        pred[comp] = z[0];
        let s = size_of(diff);
        wr.code(dc[s as usize]);
        wr.put(if diff < 0 { (diff - 1) as u32 } else { diff as u32 }, s);
        let mut run = 0;
        for k in 1..64 {
            let v = z[ZIGZAG[k] as usize];
            if v == 0 {
                run += 1;
                continue;
            }
            while run >= 16 {
                wr.code(ac[0xf0]);
                run -= 16;
            }
            let s = size_of(v).min(10);
            wr.code(ac[(run << 4 | s) as usize]);
            wr.put(if v < 0 { (v - 1) as u32 } else { v as u32 }, s);
            run = 0;
        }
        if run > 0 {
            wr.code(ac[0]);
        }
    };
    let mut ys = [[0f32; 64]; 4];
    let mut cb = [0f32; 64];
    let mut cr = [0f32; 64];
    for my in 0..hu.div_ceil(16) {
        for mx in 0..wu.div_ceil(16) {
            let mut c2 = [[[0f32; 3]; 16]; 16];
            for (dy, row) in c2.iter_mut().enumerate() {
                for (dx, v) in row.iter_mut().enumerate() {
                    *v = px(mx * 16 + dx, my * 16 + dy);
                }
            }
            for (k, yb) in ys.iter_mut().enumerate() {
                let (ox, oy) = ((k % 2) * 8, (k / 2) * 8);
                for i in 0..64 {
                    yb[i] = c2[oy + i / 8][ox + i % 8][0];
                }
            }
            for i in 0..64 {
                let (x, y) = ((i % 8) * 2, (i / 8) * 2);
                let avg = |c: usize| (c2[y][x][c] + c2[y][x + 1][c] + c2[y + 1][x][c] + c2[y + 1][x + 1][c]) / 4.0;
                cb[i] = avg(1);
                cr[i] = avg(2);
            }
            for yb in &ys {
                block(&mut wr, yb, 0, &ql);
            }
            block(&mut wr, &cb, 1, &qc);
            block(&mut wr, &cr, 2, &qc);
        }
    }
    wr.end();
    let mut out = wr.out;
    out.extend([0xff, 0xd9]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_whole() {
        for (bits, values) in [(&AC_LUMA_BITS, &AC_LUMA_VALUES), (&AC_CHROMA_BITS, &AC_CHROMA_VALUES)] {
            assert_eq!(bits.iter().map(|&b| b as usize).sum::<usize>(), 162);
            let mut seen = [false; 256];
            for &v in values.iter() {
                assert!(!seen[v as usize]);
                seen[v as usize] = true;
            }
            assert!(seen[0] && seen[0xf0]);
            for r in 0..16 {
                for s in 1..=10 {
                    assert!(seen[r << 4 | s], "{r} {s}");
                }
            }
        }
        assert_eq!(DC_CHROMA_BITS.iter().map(|&b| b as usize).sum::<usize>(), 12);
        assert_eq!(DC_LUMA_BITS.iter().map(|&b| b as usize).sum::<usize>(), 12);
        let mut z = [false; 64];
        for &k in &ZIGZAG {
            z[k as usize] = true;
        }
        assert!(z.iter().all(|&v| v));
        assert_eq!(&ZIGZAG[..10], &[0, 1, 8, 16, 9, 2, 3, 10, 17, 24]);
    }

    #[test]
    fn round_trip() {
        let (w, h) = (37u32, 21u32);
        let mut rgb = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgb.extend([(x * 6) as u8, (y * 11) as u8, ((x + y) * 3) as u8]);
            }
        }
        let f = encode(w, h, &rgb, 0.95).unwrap();
        let p = decode(&f, 1 << 20).unwrap();
        assert_eq!((p.w, p.h), (w, h));
        let mut worst = 0;
        for i in 0..(w * h) as usize {
            for c in 0..3 {
                worst = worst.max((p.rgba[i * 4 + c] as i32 - rgb[i * 3 + c] as i32).abs());
            }
        }
        assert!(worst < 24, "{worst}");
    }
}
