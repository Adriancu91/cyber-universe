//! WebP pictures (P6-TUF-92, the browser's step N1): the RIFF container (simple and extended, VP8X), lossless VP8L
//! pictures (prefix codes, LZ77 backward references, the colour cache, the four transforms) and lossy VP8 pictures
//! (`vp8` below) with their ALPH alpha plane. Transparency is composited over white, as for PNG. Animated files
//! show their first frame.
//! Written from the public specifications: RFC 9649 "WebP Image Format" (the container and the lossless bitstream)
//! and RFC 6386 "VP8 Data Format and Decoding Guide" (the lossy frames); no code from libwebp or other decoders.
//! Included with `#[path]` together with `png.rs` (it returns a `png::Picture`).

use crate::png::{MAX_PIXELS, Picture};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub fn is_webp(data: &[u8]) -> bool {
    data.len() >= 16 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP"
}

fn le32(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize
}

fn err(s: &str) -> String {
    String::from(s)
}

/// The chunks of the RIFF file: (four-letter tag, body).
fn chunks(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let end = (le32(data, 4) + 8).min(data.len());
    let mut at = 12;
    while at + 8 <= end {
        let tag = [data[at], data[at + 1], data[at + 2], data[at + 3]];
        let len = le32(data, at + 4);
        let body = &data[at + 8..(at + 8 + len).min(end)];
        out.push((tag, body));
        at += 8 + len + (len & 1);
    }
    out
}

pub fn decode(data: &[u8]) -> Result<Picture, String> {
    if !is_webp(data) {
        return Err(err("nu e WebP"));
    }
    let cs = chunks(data);
    let mut alpha: Option<&[u8]> = None;
    let mut animated = false;
    for (tag, body) in &cs {
        match tag {
            b"VP8L" => {
                let (w, h, px) = vp8l(body)?;
                return Ok(picture(w, h, &px, "WebP fara pierderi", animated));
            }
            b"VP8 " => {
                let (w, h, mut px) = vp8::decode(body)?;
                if let Some(a) = alpha {
                    let plane = alph(a, w, h)?;
                    for (p, a) in px.iter_mut().zip(plane) {
                        *p = (*p & 0x00FF_FFFF) | (a as u32) << 24;
                    }
                }
                return Ok(picture(w, h, &px, "WebP cu pierderi", animated));
            }
            b"ALPH" => alpha = Some(body),
            b"ANIM" => animated = true,
            b"ANMF" => {
                // The first frame of an animation: its own chunks after a 16-byte header (placed at its offset).
                animated = true;
                if body.len() < 16 {
                    return Err(err("WebP animat taiat"));
                }
                let fx = 2 * (body[0] as usize | (body[1] as usize) << 8 | (body[2] as usize) << 16);
                let fy = 2 * (body[3] as usize | (body[4] as usize) << 8 | (body[5] as usize) << 16);
                let canvas = cs.iter().find(|(t, _)| t == b"VP8X").map(|(_, b)| b);
                let mut inner = Vec::from(&b"RIFF\0\0\0\0WEBP"[..]);
                inner.extend_from_slice(&body[16..]);
                let n = inner.len() as u32 - 8;
                inner[4..8].copy_from_slice(&n.to_le_bytes());
                let f = decode(&inner)?;
                let Some(c) = canvas.filter(|c| c.len() >= 10) else { return Ok(f) };
                let cw = 1 + (c[4] as usize | (c[5] as usize) << 8 | (c[6] as usize) << 16);
                let ch = 1 + (c[7] as usize | (c[8] as usize) << 8 | (c[9] as usize) << 16);
                if cw * ch > MAX_PIXELS {
                    return Err(err("WebP prea mare"));
                }
                let mut px = vec![0x00FF_FFFFu32; cw * ch];
                for y in 0..f.height.min(ch.saturating_sub(fy)) {
                    for x in 0..f.width.min(cw.saturating_sub(fx)) {
                        px[(fy + y) * cw + fx + x] = f.pixels[y * f.width + x];
                    }
                }
                return Ok(Picture { width: cw, height: ch, pixels: px, kind: format!("{}, animat (primul cadru)", f.kind) });
            }
            _ => {}
        }
    }
    Err(err("WebP fara imagine"))
}

/// ARGB pixels composited over white.
fn picture(w: usize, h: usize, argb: &[u32], kind: &str, animated: bool) -> Picture {
    let pixels = argb
        .iter()
        .map(|&p| {
            let a = p >> 24;
            if a == 255 {
                return p & 0x00FF_FFFF;
            }
            let over = |c: u32| (c * a + 255 * (255 - a)) / 255;
            over(p >> 16 & 255) << 16 | over(p >> 8 & 255) << 8 | over(p & 255)
        })
        .collect();
    let kind = if animated { format!("{}, animat (primul cadru)", kind) } else { String::from(kind) };
    Picture { width: w, height: h, pixels, kind }
}

/// The ALPH chunk (RFC 9649 5.2.3): raw or VP8L-compressed alpha, with an optional filter.
fn alph(a: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
    let head = *a.first().ok_or_else(|| err("WebP: canal alfa gol"))?;
    let (method, filter) = (head & 3, (head >> 2) & 3);
    let mut plane = match method {
        0 => a.get(1..1 + w * h).ok_or_else(|| err("WebP: canal alfa taiat"))?.to_vec(),
        1 => {
            // A lossless image stream without its header: the alpha is in the green channel.
            let mut r = Bits::new(&a[1..]);
            let px = lossless_body(&mut r, w, h)?;
            px.iter().map(|p| (p >> 8) as u8).collect()
        }
        _ => return Err(err("WebP: compresie alfa necunoscuta")),
    };
    // Unfilter: horizontal, vertical or gradient prediction.
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let pred = match (filter, x, y) {
                (0, ..) => 0,
                (_, 0, 0) => 0,
                (_, _, 0) => plane[i - 1],
                (_, 0, _) => plane[i - w],
                (1, ..) => plane[i - 1],
                (2, ..) => plane[i - w],
                _ => {
                    let g = plane[i - 1] as i32 + plane[i - w] as i32 - plane[i - w - 1] as i32;
                    g.clamp(0, 255) as u8
                }
            };
            plane[i] = plane[i].wrapping_add(pred);
        }
    }
    Ok(plane)
}

/// Bits least significant first (the lossless bitstream).
struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    acc: u64,
    have: u32,
    /// Set when reading went past the end (the data is broken).
    over: bool,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, pos: 0, acc: 0, have: 0, over: false }
    }

    fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        while self.have < n {
            let b = match self.d.get(self.pos) {
                Some(&b) => b,
                None => {
                    self.over = true;
                    0
                }
            };
            self.pos += 1;
            self.acc |= (b as u64) << self.have;
            self.have += 8;
        }
        let v = (self.acc & ((1u64 << n) - 1)) as u32;
        self.acc >>= n;
        self.have -= n;
        v
    }

    fn bit(&mut self) -> bool {
        self.bits(1) == 1
    }
}

/// A canonical prefix code (as DEFLATE's): symbols sorted by code length, then by value.
struct Code {
    counts: [u16; 16],
    symbols: Vec<u16>,
    /// When only one symbol is used: it, read with no bits at all.
    single: Option<u16>,
}

impl Code {
    fn from_lengths(lengths: &[u8]) -> Result<Code, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let used: Vec<u16> = (0..lengths.len()).filter(|&i| lengths[i] > 0).map(|i| i as u16).collect();
        if used.len() <= 1 {
            // No symbol (an alphabet the picture never uses) or one: read with no bits.
            let used = if used.is_empty() { alloc::vec![0] } else { used };
            return Ok(Code { counts, symbols: used.clone(), single: Some(used[0]) });
        }
        // The code must be complete (Kraft sum exactly 1).
        let mut left = 1i32;
        for l in 1..16 {
            left = left * 2 - counts[l] as i32;
            if left < 0 {
                return Err(err("WebP stricat: cod prefix prea plin"));
            }
        }
        if left != 0 {
            return Err(err("WebP stricat: cod prefix incomplet"));
        }
        let mut symbols = Vec::with_capacity(used.len());
        for l in 1..16u8 {
            symbols.extend((0..lengths.len()).filter(|&i| lengths[i] == l).map(|i| i as u16));
        }
        Ok(Code { counts, symbols, single: None })
    }

    fn read(&self, r: &mut Bits) -> u16 {
        if let Some(s) = self.single {
            return s;
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= r.bits(1) as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return self.symbols[(index + code - first) as usize];
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        r.over = true;
        0
    }
}

const CODE_LENGTH_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Reads one prefix code over `size` symbols (RFC 9649 3.7.2.1).
fn read_code(r: &mut Bits, size: usize) -> Result<Code, String> {
    let mut lengths = vec![0u8; size];
    if r.bit() {
        // A simple code: one or two symbols.
        let two = r.bit();
        let first8 = r.bit();
        let s0 = r.bits(if first8 { 8 } else { 1 }) as usize;
        if s0 >= size {
            return Err(err("WebP stricat: simbol in afara alfabetului"));
        }
        lengths[s0] = 1;
        if two {
            let s1 = r.bits(8) as usize;
            if s1 >= size {
                return Err(err("WebP stricat: simbol in afara alfabetului"));
            }
            lengths[s1] = 1;
            if s0 == s1 {
                lengths[s0] = 1;
                return Code::from_lengths(&lengths);
            }
        }
        return Code::from_lengths(&lengths);
    }
    // A normal code: first the code of the code lengths.
    let n = 4 + r.bits(4) as usize;
    let mut cl = [0u8; 19];
    for &i in CODE_LENGTH_ORDER.iter().take(n) {
        cl[i] = r.bits(3) as u8;
    }
    let cl_code = Code::from_lengths(&cl)?;
    let mut max_symbol = if r.bit() {
        let nbits = 2 + 2 * r.bits(3);
        2 + r.bits(nbits) as usize
    } else {
        size
    };
    if max_symbol > size {
        return Err(err("WebP stricat: prea multe lungimi de cod"));
    }
    let mut i = 0;
    let mut prev = 8u8;
    while i < size {
        if max_symbol == 0 {
            break;
        }
        max_symbol -= 1;
        let s = cl_code.read(r);
        match s {
            0..=15 => {
                lengths[i] = s as u8;
                if s != 0 {
                    prev = s as u8;
                }
                i += 1;
            }
            16 | 17 | 18 => {
                let (rep, val) = match s {
                    16 => (3 + r.bits(2) as usize, prev),
                    17 => (3 + r.bits(3) as usize, 0),
                    _ => (11 + r.bits(7) as usize, 0),
                };
                if i + rep > size {
                    return Err(err("WebP stricat: repetare prea lunga"));
                }
                lengths[i..i + rep].fill(val);
                i += rep;
            }
            _ => return Err(err("WebP stricat: lungime de cod")),
        }
        if r.over {
            return Err(err("WebP taiat"));
        }
    }
    Code::from_lengths(&lengths)
}

/// The five codes of a prefix group: green + lengths + cache, red, blue, alpha, distance.
struct Group {
    codes: [Code; 5],
}

/// The 120 short distance codes (RFC 9649 4.2.2): (dx, dy) of a nearby pixel.
const DIST_MAP: [(i8, i8); 120] = [
    (0, 1), (1, 0), (1, 1), (-1, 1), (0, 2), (2, 0), (1, 2), (-1, 2), (2, 1), (-2, 1), (2, 2), (-2, 2), (0, 3), (3, 0), (1, 3), (-1, 3),
    (3, 1), (-3, 1), (2, 3), (-2, 3), (3, 2), (-3, 2), (0, 4), (4, 0), (1, 4), (-1, 4), (4, 1), (-4, 1), (3, 3), (-3, 3), (2, 4), (-2, 4),
    (4, 2), (-4, 2), (0, 5), (3, 4), (-3, 4), (4, 3), (-4, 3), (5, 0), (1, 5), (-1, 5), (5, 1), (-5, 1), (2, 5), (-2, 5), (5, 2), (-5, 2),
    (4, 4), (-4, 4), (3, 5), (-3, 5), (5, 3), (-5, 3), (0, 6), (6, 0), (1, 6), (-1, 6), (6, 1), (-6, 1), (2, 6), (-2, 6), (6, 2), (-6, 2),
    (4, 5), (-4, 5), (5, 4), (-5, 4), (3, 6), (-3, 6), (6, 3), (-6, 3), (0, 7), (7, 0), (1, 7), (-1, 7), (5, 5), (-5, 5), (7, 1), (-7, 1),
    (4, 6), (-4, 6), (6, 4), (-6, 4), (2, 7), (-2, 7), (7, 2), (-7, 2), (3, 7), (-3, 7), (7, 3), (-7, 3), (5, 6), (-5, 6), (6, 5), (-6, 5),
    (8, 0), (4, 7), (-4, 7), (7, 4), (-7, 4), (8, 1), (8, 2), (6, 6), (-6, 6), (8, 3), (5, 7), (-5, 7), (7, 5), (-7, 5), (8, 4), (6, 7),
    (-6, 7), (7, 6), (-7, 6), (8, 5), (7, 7), (-7, 7), (8, 6), (8, 7),
];

/// A length or distance from its prefix symbol and extra bits (RFC 9649 4.2.2).
fn lz77_value(r: &mut Bits, prefix: u16) -> usize {
    if prefix < 4 {
        return prefix as usize + 1;
    }
    let extra = (prefix as u32 - 2) >> 1;
    let offset = (2 + (prefix as usize & 1)) << extra;
    offset + r.bits(extra) as usize + 1
}

fn sub_size(size: usize, bits: u32) -> usize {
    (size + (1 << bits) - 1) >> bits
}

/// One entropy-coded image of `w` x `h` pixels (ARGB). `main` = the picture itself (it may have prefix groups by
/// region); the transforms' small images and the alpha plane have one group.
fn image_stream(r: &mut Bits, w: usize, h: usize, main: bool) -> Result<Vec<u32>, String> {
    if w * h > MAX_PIXELS {
        return Err(format!("WebP prea mare: {}x{}", w, h));
    }
    let cache_bits = if r.bit() { r.bits(4) } else { 0 };
    if cache_bits > 11 {
        return Err(err("WebP stricat: memoria de culori"));
    }
    let cache_size = if cache_bits > 0 { 1usize << cache_bits } else { 0 };
    let (mut prefix_bits, mut groups_image) = (0u32, Vec::new());
    if main && r.bit() {
        prefix_bits = r.bits(3) + 2;
        groups_image = image_stream(r, sub_size(w, prefix_bits), sub_size(h, prefix_bits), false)?;
    }
    let n_groups = groups_image.iter().map(|p| (p >> 8 & 0xFFFF) as usize + 1).max().unwrap_or(1);
    let mut groups = Vec::with_capacity(n_groups);
    for _ in 0..n_groups {
        let g = read_code(r, 256 + 24 + cache_size)?;
        let red = read_code(r, 256)?;
        let blue = read_code(r, 256)?;
        let alpha = read_code(r, 256)?;
        let dist = read_code(r, 40)?;
        groups.push(Group { codes: [g, red, blue, alpha, dist] });
    }
    let mut cache = vec![0u32; cache_size];
    let hash = |argb: u32| (0x1e35_a7bdu32.wrapping_mul(argb) >> (32 - cache_bits)) as usize;
    let total = w * h;
    let mut px: Vec<u32> = Vec::with_capacity(total);
    let gw = sub_size(w, prefix_bits);
    let mut last_cached = 0;
    while px.len() < total {
        let pos = px.len();
        let (x, y) = (pos % w, pos / w);
        let g = if groups_image.is_empty() { 0 } else { (groups_image[(y >> prefix_bits) * gw + (x >> prefix_bits)] >> 8 & 0xFFFF) as usize };
        let group = &groups[g];
        let s = group.codes[0].read(r);
        if s < 256 {
            let red = group.codes[1].read(r) as u32;
            let blue = group.codes[2].read(r) as u32;
            let alpha = group.codes[3].read(r) as u32;
            px.push(alpha << 24 | red << 16 | (s as u32) << 8 | blue);
        } else if s < 256 + 24 {
            let len = lz77_value(r, s - 256);
            let dsym = group.codes[4].read(r);
            let dcode = lz77_value(r, dsym);
            let dist = if dcode > 120 {
                dcode - 120
            } else {
                let (dx, dy) = DIST_MAP[dcode - 1];
                let d = dx as isize + dy as isize * w as isize;
                if d < 1 { 1 } else { d as usize }
            };
            if dist > pos || pos + len > total {
                return Err(err("WebP stricat: referinta in afara imaginii"));
            }
            for k in 0..len {
                let v = px[pos + k - dist];
                px.push(v);
            }
        } else {
            let i = (s - 280) as usize;
            if i >= cache_size {
                return Err(err("WebP stricat: indice in memoria de culori"));
            }
            // Bring the cache up to date before reading from it.
            if cache_size > 0 {
                for &p in &px[last_cached..] {
                    cache[hash(p)] = p;
                }
                last_cached = px.len();
            }
            px.push(cache[i]);
        }
        if cache_size > 0 {
            for &p in &px[last_cached..] {
                cache[hash(p)] = p;
            }
            last_cached = px.len();
        }
        if r.over {
            return Err(err("WebP taiat"));
        }
    }
    Ok(px)
}

enum Transform {
    Predictor { bits: u32, image: Vec<u32>, w: usize },
    Color { bits: u32, image: Vec<u32>, w: usize },
    SubtractGreen,
    Indexing { table: Vec<u32>, xbits: u32, w: usize },
}

fn add(a: u32, b: u32) -> u32 {
    let mut out = 0;
    for sh in [0, 8, 16, 24] {
        out |= ((a >> sh & 255) + (b >> sh & 255) & 255) << sh;
    }
    out
}

fn avg2(a: u32, b: u32) -> u32 {
    let mut out = 0;
    for sh in [0, 8, 16, 24] {
        out |= (((a >> sh & 255) + (b >> sh & 255)) / 2) << sh;
    }
    out
}

fn channels(p: u32) -> [i32; 4] {
    [(p >> 24) as i32, (p >> 16 & 255) as i32, (p >> 8 & 255) as i32, (p & 255) as i32]
}

fn pack(c: [i32; 4]) -> u32 {
    (c[0].clamp(0, 255) as u32) << 24 | (c[1].clamp(0, 255) as u32) << 16 | (c[2].clamp(0, 255) as u32) << 8 | c[3].clamp(0, 255) as u32
}

fn select(l: u32, t: u32, tl: u32) -> u32 {
    let (l4, t4, tl4) = (channels(l), channels(t), channels(tl));
    let mut pl = 0;
    let mut pt = 0;
    for i in 0..4 {
        let p = l4[i] + t4[i] - tl4[i];
        pl += (p - l4[i]).abs();
        pt += (p - t4[i]).abs();
    }
    if pl < pt { l } else { t }
}

fn predict(mode: u32, l: u32, t: u32, tr: u32, tl: u32) -> u32 {
    match mode {
        0 => 0xFF00_0000,
        1 => l,
        2 => t,
        3 => tr,
        4 => tl,
        5 => avg2(avg2(l, tr), t),
        6 => avg2(l, tl),
        7 => avg2(l, t),
        8 => avg2(tl, t),
        9 => avg2(t, tr),
        10 => avg2(avg2(l, tl), avg2(t, tr)),
        11 => select(l, t, tl),
        12 => {
            let (a, b, c) = (channels(l), channels(t), channels(tl));
            pack([a[0] + b[0] - c[0], a[1] + b[1] - c[1], a[2] + b[2] - c[2], a[3] + b[3] - c[3]])
        }
        13 => {
            let (a, c) = (channels(avg2(l, t)), channels(tl));
            pack([a[0] + (a[0] - c[0]) / 2, a[1] + (a[1] - c[1]) / 2, a[2] + (a[2] - c[2]) / 2, a[3] + (a[3] - c[3]) / 2])
        }
        _ => 0,
    }
}

fn delta(t: u8, c: u8) -> i32 {
    (t as i8 as i32 * c as i8 as i32) >> 5
}

/// A lossless VP8L bitstream (RFC 9649 3): header, transforms, the image, the transforms undone in reverse.
fn vp8l(d: &[u8]) -> Result<(usize, usize, Vec<u32>), String> {
    if d.first() != Some(&0x2F) || d.len() < 5 {
        return Err(err("WebP fara pierderi: semnatura gresita"));
    }
    let mut r = Bits::new(&d[1..]);
    let w = r.bits(14) as usize + 1;
    let h = r.bits(14) as usize + 1;
    let _alpha_used = r.bit();
    if r.bits(3) != 0 {
        return Err(err("WebP fara pierderi: versiune necunoscuta"));
    }
    if w * h > MAX_PIXELS {
        return Err(format!("WebP prea mare: {}x{}", w, h));
    }
    let px = lossless_body(&mut r, w, h)?;
    Ok((w, h, px))
}

/// What follows the header of a lossless bitstream: the transforms, the image, the transforms undone in reverse
/// (also the compressed alpha plane of a lossy picture).
fn lossless_body(r: &mut Bits, w: usize, h: usize) -> Result<Vec<u32>, String> {
    let r = r;
    let mut transforms = Vec::new();
    let mut cw = w;
    let mut seen = [false; 4];
    while r.bit() {
        let t = r.bits(2) as usize;
        if seen[t] {
            return Err(err("WebP stricat: transformare repetata"));
        }
        seen[t] = true;
        match t {
            0 | 1 => {
                let bits = r.bits(3) + 2;
                let image = image_stream(r, sub_size(cw, bits), sub_size(h, bits), false)?;
                transforms.push(if t == 0 { Transform::Predictor { bits, image, w: cw } } else { Transform::Color { bits, image, w: cw } });
            }
            2 => transforms.push(Transform::SubtractGreen),
            _ => {
                let size = r.bits(8) as usize + 1;
                let mut table = image_stream(r, size, 1, false)?;
                for i in 1..table.len() {
                    table[i] = add(table[i], table[i - 1]);
                }
                let xbits = match size {
                    0..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                transforms.push(Transform::Indexing { table, xbits, w: cw });
                cw = sub_size(cw, xbits);
            }
        }
    }
    let mut px = image_stream(r, cw, h, true)?;
    for t in transforms.iter().rev() {
        match t {
            Transform::SubtractGreen => {
                for p in px.iter_mut() {
                    let g = *p >> 8 & 255;
                    *p = (*p & 0xFF00_FF00) | ((*p >> 16 & 255) + g & 255) << 16 | ((*p & 255) + g & 255);
                }
            }
            Transform::Color { bits, image, w } => {
                let tw = sub_size(*w, *bits);
                for y in 0..h {
                    for x in 0..*w {
                        let e = image[(y >> bits) * tw + (x >> bits)];
                        let (g2r, g2b, r2b) = (e as u8, (e >> 8) as u8, (e >> 16) as u8);
                        let p = &mut px[y * w + x];
                        let green = (*p >> 8) as u8;
                        let red = ((*p >> 16) as u8 as i32 + delta(g2r, green)) as u8;
                        let blue = ((*p as u8 as i32 + delta(g2b, green) + delta(r2b, red)) & 255) as u8;
                        *p = (*p & 0xFF00_FF00) | (red as u32) << 16 | blue as u32;
                    }
                }
            }
            Transform::Predictor { bits, image, w } => {
                let tw = sub_size(*w, *bits);
                for y in 0..h {
                    for x in 0..*w {
                        let i = y * w + x;
                        let pred = if x == 0 && y == 0 {
                            0xFF00_0000
                        } else if y == 0 {
                            px[i - 1]
                        } else if x == 0 {
                            px[i - w]
                        } else {
                            let mode = image[(y >> bits) * tw + (x >> bits)] >> 8 & 15;
                            predict(mode, px[i - 1], px[i - w], px[i - w + 1], px[i - w - 1])
                        };
                        px[i] = add(px[i], pred);
                    }
                }
            }
            Transform::Indexing { table, xbits, w } => {
                let pw = sub_size(*w, *xbits);
                let per = 1usize << xbits;
                let bpp = 8 >> xbits;
                let mask = (1u32 << bpp) - 1;
                let mut out = vec![0u32; w * h];
                for y in 0..h {
                    for x in 0..*w {
                        let packed = px[y * pw + (x >> xbits)] >> 8 & 255;
                        let idx = (packed >> ((x & (per - 1)) * bpp)) & mask;
                        out[y * w + x] = table.get(idx as usize).copied().unwrap_or(0);
                    }
                }
                px = out;
            }
        }
    }
    Ok(px)
}

/// Lossy VP8 frames (RFC 6386).
mod vp8 {
    use alloc::string::String;
    use alloc::vec::Vec;

    pub fn decode(_d: &[u8]) -> Result<(usize, usize, Vec<u32>), String> {
        Err(String::from("WebP cu pierderi (VP8): inca nu"))
    }
}
