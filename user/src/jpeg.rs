//! JPEG pictures (P6-TUF-15, the image viewer): baseline and extended sequential Huffman JPEG, 8-bit samples, one
//! (grey) or three (YCbCr) components, any sampling factors (4:4:4, 4:2:2, 4:2:0...), restart markers; P6-TUF-92
//! (navigator N1): progressive Huffman JPEG too (spectral selection and successive approximation, Annex G).
//! Arithmetic-coded and lossless files are refused with a clear message. Pictures larger than `png::MAX_PIXELS` are scaled down
//! by a whole factor (the samples are decoded at full size first: ~1.5 bytes per pixel for 4:2:0).
//! Written from the public specification (ITU-T T.81 = ISO/IEC 10918-1: markers, Huffman decoding F.2.2, the IDCT
//! A.3.3, the progressive scans G.1.2) and JFIF 1.02 (YCbCr to RGB); no code from libjpeg or other decoders.
//! Included with `#[path]` together with `png.rs` (it returns a `png::Picture`).

use crate::png::{MAX_PIXELS, Picture};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Zigzag index -> position in the 8x8 block (row * 8 + column), Figure A.6.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42,
    49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// cos(j * pi / 16) for j = 0..=8.
const COS16: [f32; 9] = [1.0, 0.980_785_3, 0.923_879_5, 0.831_469_6, 0.707_106_8, 0.555_570_2, 0.382_683_4, 0.195_090_3, 0.0];

pub fn is_jpeg(data: &[u8]) -> bool {
    data.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// A Huffman table in the form of F.2.2.3: for each code length, the smallest and largest code and where its values
/// start.
#[derive(Clone, Default)]
struct Huffman {
    min: [i32; 17],
    max: [i32; 18],
    first: [usize; 17],
    values: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8; 16], values: Vec<u8>) -> Huffman {
        let mut h = Huffman { values, ..Default::default() };
        let (mut code, mut k) = (0i32, 0usize);
        for l in 1..=16 {
            let n = counts[l - 1] as usize;
            h.first[l] = k;
            h.min[l] = code;
            code += n as i32;
            k += n;
            h.max[l] = if n == 0 { -1 } else { code - 1 };
            code <<= 1;
        }
        h.max[17] = i32::MAX;
        h
    }
}

#[derive(Clone)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    td: usize,
    ta: usize,
    pred: i32,
    /// The samples, `blocks_w * 8` wide (whole blocks, padded).
    plane: Vec<u8>,
    /// Progressive files: the coefficients of every block (natural order, not yet multiplied by the quantizer),
    /// filled in over several scans and turned into samples at the end.
    coefs: Vec<i16>,
    blocks_w: usize,
    blocks_h: usize,
}

/// The entropy-coded data: bytes with 0xFF 0x00 stuffing, read bit by bit; a marker stops it (zeros after).
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u32,
    count: u32,
}

impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        if self.count == 0 {
            let mut byte = 0u32;
            if self.pos < self.data.len() {
                let b = self.data[self.pos];
                if b == 0xFF {
                    match self.data.get(self.pos + 1) {
                        Some(0x00) => {
                            self.pos += 2;
                            byte = 0xFF;
                        }
                        _ => {} // a marker: leave it, read zeros
                    }
                } else {
                    self.pos += 1;
                    byte = b as u32;
                }
            }
            self.acc = byte;
            self.count = 8;
        }
        self.count -= 1;
        (self.acc >> self.count) & 1
    }

    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| (v << 1) | self.bit())
    }

    /// F.2.2.3 DECODE.
    fn decode(&mut self, h: &Huffman) -> Result<u8, String> {
        let mut code = self.bit() as i32;
        let mut l = 1;
        while code > h.max[l] {
            code = (code << 1) | self.bit() as i32;
            l += 1;
            if l > 16 {
                return Err(String::from("JPEG stricat: cod Huffman necunoscut"));
            }
        }
        h.values.get(h.first[l] + (code - h.min[l]) as usize).copied().ok_or_else(|| String::from("JPEG stricat: tabel Huffman scurt"))
    }

    /// F.2.2.1 RECEIVE and EXTEND.
    fn extend(&mut self, s: u8) -> i32 {
        if s == 0 {
            return 0;
        }
        let v = self.bits(s as u32) as i32;
        if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
    }

    /// After a restart interval: drop the rest of the byte and the RSTn marker.
    fn restart(&mut self) {
        self.count = 0;
        while self.pos + 1 < self.data.len() && !(self.data[self.pos] == 0xFF && (0xD0..=0xD7).contains(&self.data[self.pos + 1])) {
            self.pos += 1;
        }
        self.pos = (self.pos + 2).min(self.data.len());
    }
}

/// The 8x8 inverse DCT (A.3.3) as two passes of eight 1-D transforms; `m[x][u]` = C(u) cos((2x+1) u pi / 16) / 2.
fn idct_matrix() -> [[f32; 8]; 8] {
    let mut m = [[0f32; 8]; 8];
    for (x, row) in m.iter_mut().enumerate() {
        for (u, cell) in row.iter_mut().enumerate() {
            let k = ((2 * x + 1) * u) % 32;
            let k = if k > 16 { 32 - k } else { k };
            let c = if k <= 8 { COS16[k] } else { -COS16[16 - k] };
            *cell = c * if u == 0 { core::f32::consts::FRAC_1_SQRT_2 } else { 1.0 } / 2.0;
        }
    }
    m
}

fn idct(coef: &[f32; 64], m: &[[f32; 8]; 8], out: &mut [u8], stride: usize) {
    let mut tmp = [0f32; 64];
    for y in 0..8 {
        for x in 0..8 {
            tmp[y * 8 + x] = (0..8).map(|u| m[x][u] * coef[y * 8 + u]).sum();
        }
    }
    for x in 0..8 {
        for y in 0..8 {
            let v: f32 = (0..8).map(|v| m[y][v] * tmp[v * 8 + x]).sum::<f32>() + 128.0;
            out[y * stride + x] = if v <= 0.0 { 0 } else if v >= 255.0 { 255 } else { (v + 0.5) as u8 };
        }
    }
}

fn be16(d: &[u8], at: usize) -> Result<usize, String> {
    match (d.get(at), d.get(at + 1)) {
        (Some(&a), Some(&b)) => Ok((a as usize) << 8 | b as usize),
        _ => Err(String::from("JPEG taiat")),
    }
}

pub fn decode(data: &[u8]) -> Result<Picture, String> {
    if !is_jpeg(data) {
        return Err(String::from("nu e JPEG"));
    }
    let mut quant = [[0f32; 64]; 4];
    let mut dc: [Huffman; 4] = Default::default();
    let mut ac: [Huffman; 4] = Default::default();
    let mut comps: Vec<Component> = Vec::new();
    let (mut width, mut height, mut restart) = (0usize, 0usize, 0usize);
    let (mut hmax, mut vmax) = (1usize, 1usize);
    let m = idct_matrix();
    let mut pos = 2;
    let mut frame_seen = false;
    let mut progressive = false;
    loop {
        // The next marker (fill bytes 0xFF may precede it).
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        let Some(&marker) = data.get(pos) else { break };
        pos += 1;
        match marker {
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            0xD9 => break,
            _ => {}
        }
        let len = be16(data, pos)?;
        let seg = data.get(pos + 2..pos + len).ok_or_else(|| String::from("JPEG taiat"))?;
        pos += len;
        match marker {
            0xC0 | 0xC1 | 0xC2 => {
                progressive = marker == 0xC2;
                if seg.len() < 6 || seg[0] != 8 {
                    return Err(String::from("JPEG cu esantioane de 12 biti: nu e suportat"));
                }
                height = be16(seg, 1)?;
                width = be16(seg, 3)?;
                let n = seg[5] as usize;
                if width == 0 || height == 0 {
                    return Err(String::from("JPEG fara marime (DNL): nu e suportat"));
                }
                if n != 1 && n != 3 {
                    return Err(format!("JPEG cu {} componente (CMYK?): nu e suportat", n));
                }
                for i in 0..n {
                    let c = seg.get(6 + i * 3..9 + i * 3).ok_or_else(|| String::from("JPEG taiat"))?;
                    let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) || c[2] > 3 {
                        return Err(String::from("JPEG stricat: esantionare gresita"));
                    }
                    comps.push(Component { id: c[0], h, v, tq: c[2] as usize, td: 0, ta: 0, pred: 0, plane: Vec::new(), coefs: Vec::new(), blocks_w: 0, blocks_h: 0 });
                }
                hmax = comps.iter().map(|c| c.h).max().unwrap_or(1);
                vmax = comps.iter().map(|c| c.v).max().unwrap_or(1);
                let (mcus_x, mcus_y) = (width.div_ceil(8 * hmax), height.div_ceil(8 * vmax));
                let samples: usize = comps.iter().map(|c| mcus_x * c.h * 64 * mcus_y * c.v).sum();
                if samples > 4 * MAX_PIXELS * 3 {
                    return Err(format!("JPEG prea mare: {}x{}", width, height));
                }
                for c in comps.iter_mut() {
                    c.blocks_w = mcus_x * c.h;
                    c.blocks_h = mcus_y * c.v;
                    c.plane = vec![0u8; c.blocks_w * 8 * c.blocks_h * 8];
                    if progressive {
                        c.coefs = vec![0i16; c.blocks_w * c.blocks_h * 64];
                    }
                }
                frame_seen = true;
            }
            0xC6 | 0xCA | 0xCE => return Err(String::from("JPEG progresiv diferential sau aritmetic: nu e suportat")),
            0xC3 | 0xC5 | 0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err(String::from("JPEG fara pierderi sau aritmetic: nu e suportat")),
            0xC4 => {
                let mut at = 0;
                while at < seg.len() {
                    let (class, id) = (seg[at] >> 4, (seg[at] & 15) as usize);
                    let counts: [u8; 16] = seg.get(at + 1..at + 17).and_then(|s| s.try_into().ok()).ok_or_else(|| String::from("JPEG taiat"))?;
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    let values = seg.get(at + 17..at + 17 + total).ok_or_else(|| String::from("JPEG taiat"))?.to_vec();
                    if id > 3 || class > 1 {
                        return Err(String::from("JPEG stricat: tabel Huffman gresit"));
                    }
                    let t = Huffman::new(&counts, values);
                    if class == 0 { dc[id] = t } else { ac[id] = t }
                    at += 17 + total;
                }
            }
            0xDB => {
                let mut at = 0;
                while at < seg.len() {
                    let (wide, id) = (seg[at] >> 4 == 1, (seg[at] & 15) as usize);
                    if id > 3 {
                        return Err(String::from("JPEG stricat: tabel de cuantizare gresit"));
                    }
                    for k in 0..64 {
                        quant[id][k] = if wide { be16(seg, at + 1 + 2 * k)? as f32 } else { *seg.get(at + 1 + k).ok_or_else(|| String::from("JPEG taiat"))? as f32 };
                    }
                    at += 1 + if wide { 128 } else { 64 };
                }
            }
            0xDD => restart = be16(seg, 0)?,
            0xDA => {
                if !frame_seen {
                    return Err(String::from("JPEG stricat: date inainte de cadru"));
                }
                let ns = *seg.first().ok_or_else(|| String::from("JPEG taiat"))? as usize;
                let mut in_scan = Vec::new();
                for i in 0..ns {
                    let (id, t) = (seg.get(1 + 2 * i).copied(), seg.get(2 + 2 * i).copied());
                    let (Some(id), Some(t)) = (id, t) else { return Err(String::from("JPEG taiat")) };
                    let c = comps.iter().position(|c| c.id == id).ok_or_else(|| String::from("JPEG stricat: componenta necunoscuta"))?;
                    comps[c].td = (t >> 4) as usize & 3;
                    comps[c].ta = (t & 15) as usize & 3;
                    comps[c].pred = 0;
                    in_scan.push(c);
                }
                let mut bits = Bits { data, pos, acc: 0, count: 0 };
                if progressive {
                    let at = 1 + 2 * ns;
                    let (ss, se, a) = match (seg.get(at), seg.get(at + 1), seg.get(at + 2)) {
                        (Some(&ss), Some(&se), Some(&a)) => (ss as usize, se as usize, a),
                        _ => return Err(String::from("JPEG taiat")),
                    };
                    let p = Prog { ss, se, ah: (a >> 4) as u32, al: (a & 15) as u32 };
                    if se > 63 || ss > se || (ss == 0 && se != 0) || (ss > 0 && ns != 1) || p.al > 13 {
                        return Err(String::from("JPEG progresiv stricat: scanare gresita"));
                    }
                    prog_scan(&mut bits, &mut comps, &in_scan, &dc, &ac, (width, height, hmax, vmax, restart), p)?;
                } else {
                    scan(&mut bits, &mut comps, &in_scan, &quant, &dc, &ac, &m, (width, height, hmax, vmax, restart))?;
                }
                pos = bits.pos;
            }
            _ => {} // APPn, COM and the rest: skipped
        }
    }
    if !frame_seen || comps.is_empty() {
        return Err(String::from("JPEG fara imagine"));
    }
    if progressive {
        // The coefficients gathered over all scans, multiplied by the quantizer, through the IDCT.
        let mut f = [0f32; 64];
        for c in comps.iter_mut() {
            let q = &quant[c.tq];
            let stride = c.blocks_w * 8;
            for by in 0..c.blocks_h {
                for bx in 0..c.blocks_w {
                    let b = &c.coefs[(by * c.blocks_w + bx) * 64..][..64];
                    for k in 0..64 {
                        f[ZIGZAG[k]] = b[ZIGZAG[k]] as f32 * q[k];
                    }
                    let at = by * 8 * stride + bx * 8;
                    idct(&f, &m, &mut c.plane[at..], stride);
                }
            }
            c.coefs = Vec::new();
        }
    }
    // A whole-factor reduction for pictures larger than the limit.
    let mut step = 1;
    while (width / step) * (height / step) > MAX_PIXELS {
        step += 1;
    }
    let (w, h) = (width / step, height / step);
    let mut pixels = vec![0u32; w * h];
    // A component sampled less often (chroma in 4:2:0) is read between its samples (bilinear, sample centres as in
    // JFIF), so colour edges stay smooth instead of 2x2 squares.
    let sample = |c: &Component, sx: usize, sy: usize| -> f32 {
        let stride = c.blocks_w * 8;
        if c.h == hmax && c.v == vmax {
            return c.plane[sy * stride + sx] as f32;
        }
        let (valid_w, valid_h) = ((width * c.h).div_ceil(hmax), (height * c.v).div_ceil(vmax));
        let fx = ((sx as f32 + 0.5) * c.h as f32 / hmax as f32 - 0.5).max(0.0);
        let fy = ((sy as f32 + 0.5) * c.v as f32 / vmax as f32 - 0.5).max(0.0);
        let (x0, y0) = ((fx as usize).min(valid_w - 1), (fy as usize).min(valid_h - 1));
        let (x1, y1) = ((x0 + 1).min(valid_w - 1), (y0 + 1).min(valid_h - 1));
        let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
        let p = |x: usize, y: usize| c.plane[y * stride + x] as f32;
        let top = p(x0, y0) * (1.0 - ax) + p(x1, y0) * ax;
        let bottom = p(x0, y1) * (1.0 - ax) + p(x1, y1) * ax;
        top * (1.0 - ay) + bottom * ay
    };
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x * step, y * step);
            let sample = |c: &Component| sample(c, sx, sy);
            pixels[y * w + x] = if comps.len() == 1 {
                let g = sample(&comps[0]) as u32;
                g << 16 | g << 8 | g
            } else {
                let (yy, cb, cr) = (sample(&comps[0]), sample(&comps[1]) - 128.0, sample(&comps[2]) - 128.0);
                let clamp = |v: f32| if v <= 0.0 { 0 } else if v >= 255.0 { 255 } else { (v + 0.5) as u32 };
                let r = clamp(yy + 1.402 * cr);
                let g = clamp(yy - 0.344_136 * cb - 0.714_136 * cr);
                let b = clamp(yy + 1.772 * cb);
                r << 16 | g << 8 | b
            };
        }
    }
    let colour = if comps.len() == 1 { "gri" } else { "color" };
    let sub = if comps.len() == 3 { format!(", {}x{}", hmax, vmax) } else { String::new() };
    let prog = if progressive { " progresiv" } else { "" };
    let kind = if step > 1 { format!("JPEG{} {}{}, micsorat 1/{}", prog, colour, sub, step) } else { format!("JPEG{} {}{}", prog, colour, sub) };
    Ok(Picture { width: w, height: h, pixels, kind })
}

/// One scan: interleaved (MCUs of every component's h x v blocks) or, with one component, block by block over the
/// component's own size (A.2.2).
#[allow(clippy::too_many_arguments)]
fn scan(
    bits: &mut Bits,
    comps: &mut [Component],
    in_scan: &[usize],
    quant: &[[f32; 64]; 4],
    dc: &[Huffman; 4],
    ac: &[Huffman; 4],
    m: &[[f32; 8]; 8],
    (width, height, hmax, vmax, restart): (usize, usize, usize, usize, usize),
) -> Result<(), String> {
    let mut coef = [0f32; 64];
    let mut block = |bits: &mut Bits, c: &mut Component, bx: usize, by: usize| -> Result<(), String> {
        coef.fill(0.0);
        let q = &quant[c.tq];
        let t = bits.decode(&dc[c.td])?;
        c.pred += bits.extend(t);
        coef[0] = c.pred as f32 * q[0];
        let mut k = 1;
        while k < 64 {
            let rs = bits.decode(&ac[c.ta])?;
            let (r, s) = ((rs >> 4) as usize, rs & 15);
            if s == 0 {
                if r == 15 {
                    k += 16;
                    continue;
                }
                break;
            }
            k += r;
            if k > 63 {
                return Err(String::from("JPEG stricat: bloc prea lung"));
            }
            coef[ZIGZAG[k]] = bits.extend(s) as f32 * q[k];
            k += 1;
        }
        let stride = c.blocks_w * 8;
        let at = by * 8 * stride + bx * 8;
        idct(&coef, m, &mut c.plane[at..], stride);
        Ok(())
    };
    let mut done = 0usize;
    let mut maybe_restart = |bits: &mut Bits, comps: &mut [Component], done: &mut usize, total: usize| {
        *done += 1;
        if restart > 0 && *done % restart == 0 && *done < total {
            bits.restart();
            for &c in in_scan {
                comps[c].pred = 0;
            }
        }
    };
    if in_scan.len() == 1 {
        let c = in_scan[0];
        let bw = (width * comps[c].h).div_ceil(hmax).div_ceil(8);
        let bh = (height * comps[c].v).div_ceil(vmax).div_ceil(8);
        for by in 0..bh {
            for bx in 0..bw {
                block(bits, &mut comps[c], bx, by)?;
                maybe_restart(bits, comps, &mut done, bw * bh);
            }
        }
    } else {
        let (mx, my) = (width.div_ceil(8 * hmax), height.div_ceil(8 * vmax));
        for y in 0..my {
            for x in 0..mx {
                for &c in in_scan {
                    let (h, v) = (comps[c].h, comps[c].v);
                    for j in 0..v {
                        for i in 0..h {
                            block(bits, &mut comps[c], x * h + i, y * v + j)?;
                        }
                    }
                }
                maybe_restart(bits, comps, &mut done, mx * my);
            }
        }
    }
    Ok(())
}

/// A progressive scan's band (`ss..=se` in zigzag order) and bit position: `ah` = the bit refined before (0 on the
/// first pass), `al` = the bit this scan brings.
#[derive(Clone, Copy)]
struct Prog {
    ss: usize,
    se: usize,
    ah: u32,
    al: u32,
}

/// Adds the bit of a refinement scan to a coefficient that is already non-zero (G.1.2.3).
fn refine(bits: &mut Bits, v: &mut i16, p1: i16) {
    if bits.bit() == 1 && *v & p1 == 0 {
        *v += if *v >= 0 { p1 } else { -p1 };
    }
}

/// One scan of a progressive file (G.1.2): DC first / refinement (interleaved or not), AC first / refinement (always
/// one component), with end-of-band runs over several blocks.
fn prog_scan(
    bits: &mut Bits,
    comps: &mut [Component],
    in_scan: &[usize],
    dc: &[Huffman; 4],
    ac: &[Huffman; 4],
    (width, height, hmax, vmax, restart): (usize, usize, usize, usize, usize),
    p: Prog,
) -> Result<(), String> {
    let mut eobrun = 0u32;
    let p1: i16 = 1 << p.al;
    let mut block = |bits: &mut Bits, c: &mut Component, bx: usize, by: usize, eobrun: &mut u32| -> Result<(), String> {
        let at = (by * c.blocks_w + bx) * 64;
        let Some(b) = c.coefs.get_mut(at..at + 64) else { return Ok(()) };
        if p.ss == 0 {
            // DC.
            if p.ah == 0 {
                let t = bits.decode(&dc[c.td])?;
                c.pred += bits.extend(t);
                b[0] = (c.pred << p.al) as i16;
            } else if bits.bit() == 1 {
                b[0] |= p1;
            }
            return Ok(());
        }
        if p.ah == 0 {
            // AC, first pass.
            if *eobrun > 0 {
                *eobrun -= 1;
                return Ok(());
            }
            let mut k = p.ss;
            while k <= p.se {
                let rs = bits.decode(&ac[c.ta])?;
                let (r, s) = ((rs >> 4) as u32, rs & 15);
                if s == 0 {
                    if r < 15 {
                        *eobrun = (1 << r) - 1 + if r > 0 { bits.bits(r) } else { 0 };
                        break;
                    }
                    k += 16;
                    continue;
                }
                k += r as usize;
                if k > 63 {
                    return Err(String::from("JPEG progresiv stricat: bloc prea lung"));
                }
                b[ZIGZAG[k]] = (bits.extend(s) << p.al) as i16;
                k += 1;
            }
            return Ok(());
        }
        // AC, refinement: new coefficients of +-1 << al, and one more bit for those already non-zero.
        let mut k = p.ss;
        if *eobrun == 0 {
            while k <= p.se {
                let rs = bits.decode(&ac[c.ta])?;
                let (mut r, s) = ((rs >> 4) as u32, rs & 15);
                let mut val = 0i16;
                if s != 0 {
                    val = if bits.bit() == 1 { p1 } else { -p1 };
                } else if r != 15 {
                    *eobrun = (1 << r) + if r > 0 { bits.bits(r) } else { 0 };
                    break;
                }
                while k <= p.se {
                    let z = ZIGZAG[k];
                    if b[z] != 0 {
                        refine(bits, &mut b[z], p1);
                    } else {
                        if r == 0 {
                            if val != 0 {
                                b[z] = val;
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
            while k <= p.se {
                let z = ZIGZAG[k];
                if b[z] != 0 {
                    refine(bits, &mut b[z], p1);
                }
                k += 1;
            }
            *eobrun -= 1;
        }
        Ok(())
    };
    let mut done = 0usize;
    let mut after = |bits: &mut Bits, comps: &mut [Component], done: &mut usize, total: usize, eobrun: &mut u32| {
        *done += 1;
        if restart > 0 && *done % restart == 0 && *done < total {
            bits.restart();
            *eobrun = 0;
            for &c in in_scan {
                comps[c].pred = 0;
            }
        }
    };
    if in_scan.len() == 1 {
        let c = in_scan[0];
        let bw = (width * comps[c].h).div_ceil(hmax).div_ceil(8);
        let bh = (height * comps[c].v).div_ceil(vmax).div_ceil(8);
        for by in 0..bh {
            for bx in 0..bw {
                block(bits, &mut comps[c], bx, by, &mut eobrun)?;
                after(bits, comps, &mut done, bw * bh, &mut eobrun);
            }
        }
    } else {
        let (mx, my) = (width.div_ceil(8 * hmax), height.div_ceil(8 * vmax));
        for y in 0..my {
            for x in 0..mx {
                for &c in in_scan {
                    let (h, v) = (comps[c].h, comps[c].v);
                    for j in 0..v {
                        for i in 0..h {
                            block(bits, &mut comps[c], x * h + i, y * v + j, &mut eobrun)?;
                        }
                    }
                }
                after(bits, comps, &mut done, mx * my, &mut eobrun);
            }
        }
    }
    Ok(())
}
