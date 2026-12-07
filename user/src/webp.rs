//! WebP pictures (P6-TUF-92, the browser's step N1): the RIFF container (simple and extended, VP8X), lossless VP8L
//! pictures (prefix codes, LZ77 backward references, the colour cache, the four transforms) and lossy VP8 pictures
//! (`vp8` below, RFC 6386) with their ALPH alpha plane. Transparency is composited over white, as for PNG. Animated files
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

/// Lossy VP8 key frames (RFC 6386): the boolean entropy decoder, the frame header, the per-macroblock modes, the
/// DCT/WHT coefficient tokens, intra prediction, the inverse transforms, the loop filters and the YUV to RGB
/// conversion. Written from the text of the RFC (sections 7, 9, 11-15, 19); the constant tables come from it too,
/// extracted by tools/vp8-tabele.py into webp_tabele.rs.
mod vp8 {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    include!("webp_tabele.rs");

    fn err(s: &str) -> String {
        format!("WebP cu pierderi stricat: {}", s)
    }

    /// The boolean entropy decoder (RFC 6386 section 7); past the end of its data it reads zeros.
    struct Bool<'a> {
        d: &'a [u8],
        pos: usize,
        value: u32,
        range: u32,
        count: u32,
    }

    impl<'a> Bool<'a> {
        fn new(d: &'a [u8]) -> Bool<'a> {
            let b = |i: usize| d.get(i).copied().unwrap_or(0) as u32;
            Bool { d, pos: 2, value: b(0) << 8 | b(1), range: 255, count: 0 }
        }

        fn read(&mut self, prob: u8) -> bool {
            let split = 1 + (((self.range - 1) * prob as u32) >> 8);
            let big = split << 8;
            let bit = if self.value >= big {
                self.range -= split;
                self.value -= big;
                true
            } else {
                self.range = split;
                false
            };
            while self.range < 128 {
                self.value <<= 1;
                self.range <<= 1;
                self.count += 1;
                if self.count == 8 {
                    self.count = 0;
                    self.value |= self.d.get(self.pos).copied().unwrap_or(0) as u32;
                    self.pos += 1;
                }
            }
            bit
        }

        /// An unsigned n-bit literal, most significant bit first.
        fn lit(&mut self, n: u32) -> i32 {
            let mut v = 0;
            for _ in 0..n {
                v = v << 1 | self.read(128) as i32;
            }
            v
        }

        /// A flag, then (when set) an n-bit magnitude and a sign; 0 when the flag is clear.
        fn opt_signed(&mut self, n: u32) -> i32 {
            if !self.read(128) {
                return 0;
            }
            let v = self.lit(n);
            if self.read(128) { -v } else { v }
        }

        /// A value coded with a tree: positive entries are the indices of inner nodes, the others negated leaves.
        fn tree(&mut self, t: &[i8], p: &[u8]) -> usize {
            let mut i = 0usize;
            loop {
                let n = t[i + self.read(p[i >> 1]) as usize];
                if n <= 0 {
                    return (-n) as usize;
                }
                i = n as usize;
            }
        }
    }

    // The macroblock luma modes (DC, V, H, TM, B), the subblock modes and the trees of RFC 6386 sections 9.3 and 11.
    const B_PRED: usize = 4;
    const YMODE_TREE: [i8; 8] = [-4, 2, 4, 6, 0, -1, -2, -3];
    const KF_YMODE_PROB: [u8; 4] = [145, 156, 163, 128];
    const UV_TREE: [i8; 6] = [0, 2, -1, 4, -2, -3];
    const KF_UV_PROB: [u8; 3] = [142, 114, 183];
    const SEGMENT_TREE: [i8; 6] = [2, 4, 0, -1, -2, -3];
    // B_DC, B_TM, B_VE, B_HE, B_LD, B_RD, B_VR, B_VL, B_HD, B_HU = 0..9.
    const BMODE_TREE: [i8; 18] = [0, 2, -1, 4, -2, 6, 8, 12, -3, 10, -5, -6, -4, 14, -7, 16, -8, -9];
    /// The subblock mode implied by each whole-macroblock luma mode (for the contexts of B_PRED neighbours).
    const IMPLIED_B: [u8; 4] = [0, 2, 3, 1];
    const ZIGZAG: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
    // The extra bits of the large-value token categories 3..6 (categories 1 and 2 are read inline).
    const PCAT3: [u8; 3] = [173, 148, 140];
    const PCAT4: [u8; 4] = [176, 155, 140, 135];
    const PCAT5: [u8; 5] = [180, 157, 141, 134, 130];
    const PCAT6: [u8; 11] = [254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129];

    type Probs = [[[[u8; 11]; 3]; 8]; 4];

    /// The dequantization factors of one segment.
    #[derive(Clone, Copy, Default)]
    struct Quant {
        ydc: i32,
        yac: i32,
        y2dc: i32,
        y2ac: i32,
        uvdc: i32,
        uvac: i32,
    }

    /// What the loop filter needs of a macroblock.
    #[derive(Clone, Copy, Default)]
    struct Filter {
        level: i32,
        inner: bool,
    }

    /// The tokens of one 4x4 block from position `first`, dequantized into `out` (in raster order). Returns the
    /// position after the last token read (`first` for an empty block).
    fn tokens(r: &mut Bool, p: &[[[u8; 11]; 3]; 8], ctx: usize, first: usize, dc: i32, ac: i32, out: &mut [i32]) -> usize {
        let mut i = first;
        let mut prob = &p[COEFF_BANDS[i]][ctx];
        let mut after_zero = false;
        while i < 16 {
            if !after_zero && !r.read(prob[0]) {
                break;
            }
            if !r.read(prob[1]) {
                i += 1;
                if i == 16 {
                    break;
                }
                prob = &p[COEFF_BANDS[i]][0];
                after_zero = true;
                continue;
            }
            let (v, next) = if !r.read(prob[2]) {
                (1, 1)
            } else {
                let v = if !r.read(prob[3]) {
                    if !r.read(prob[4]) { 2 } else { 3 + r.read(prob[5]) as i32 }
                } else if !r.read(prob[6]) {
                    if !r.read(prob[7]) { 5 + r.read(159) as i32 } else { 7 + 2 * r.read(165) as i32 + r.read(145) as i32 }
                } else {
                    let b1 = r.read(prob[8]) as usize;
                    let b0 = r.read(prob[9 + b1]) as usize;
                    let (base, extra): (i32, &[u8]) = match 2 * b1 + b0 {
                        0 => (11, &PCAT3),
                        1 => (19, &PCAT4),
                        2 => (35, &PCAT5),
                        _ => (67, &PCAT6),
                    };
                    let mut e = 0;
                    for &q in extra {
                        e = 2 * e + r.read(q) as i32;
                    }
                    base + e
                };
                (v, 2)
            };
            let v = if r.read(128) { -v } else { v };
            // Dequantized values are 16-bit in VP8.
            out[ZIGZAG[i]] = (v * if i > 0 { ac } else { dc }).clamp(-32768, 32767);
            i += 1;
            after_zero = false;
            if i < 16 {
                prob = &p[COEFF_BANDS[i]][next];
            }
        }
        i
    }

    /// The inverse Walsh-Hadamard transform of the Y2 block (RFC 6386 section 14.3).
    fn iwht(c: &[i32]) -> [i32; 16] {
        let mut t = [0i32; 16];
        for i in 0..4 {
            let (a1, b1) = (c[i] + c[12 + i], c[4 + i] + c[8 + i]);
            let (c1, d1) = (c[4 + i] - c[8 + i], c[i] - c[12 + i]);
            t[i] = a1 + b1;
            t[4 + i] = c1 + d1;
            t[8 + i] = a1 - b1;
            t[12 + i] = d1 - c1;
        }
        let mut o = [0i32; 16];
        for r in 0..4 {
            let s = &t[4 * r..4 * r + 4];
            let (a1, b1, c1, d1) = (s[0] + s[3], s[1] + s[2], s[1] - s[2], s[0] - s[3]);
            o[4 * r] = (a1 + b1 + 3) >> 3;
            o[4 * r + 1] = (c1 + d1 + 3) >> 3;
            o[4 * r + 2] = (a1 - b1 + 3) >> 3;
            o[4 * r + 3] = (d1 - c1 + 3) >> 3;
        }
        o
    }

    const C1: i32 = 20091; // cos(pi/8) * sqrt(2) - 1, in 1/65536
    const S1: i32 = 35468; // sin(pi/8) * sqrt(2), in 1/65536

    /// (v * k) >> 16 without overflow for any coefficient.
    fn m(v: i32, k: i32) -> i32 {
        ((v as i64 * k as i64) >> 16) as i32
    }

    /// The inverse DCT of a 4x4 block (RFC 6386 section 14.4), added to the prediction at `at` in `px`.
    fn idct_add(c: &[i32], px: &mut [u8], at: usize, stride: usize) {
        if c.iter().all(|&v| v == 0) {
            return;
        }
        let mut t = [0i32; 16];
        for i in 0..4 {
            let (a1, b1) = (c[i] + c[8 + i], c[i] - c[8 + i]);
            let c1 = m(c[4 + i], S1) - (c[12 + i] + m(c[12 + i], C1));
            let d1 = (c[4 + i] + m(c[4 + i], C1)) + m(c[12 + i], S1);
            t[i] = a1 + d1;
            t[12 + i] = a1 - d1;
            t[4 + i] = b1 + c1;
            t[8 + i] = b1 - c1;
        }
        for r in 0..4 {
            let s = &t[4 * r..4 * r + 4];
            let (a1, b1) = (s[0] + s[2], s[0] - s[2]);
            let c1 = m(s[1], S1) - (s[3] + m(s[3], C1));
            let d1 = (s[1] + m(s[1], C1)) + m(s[3], S1);
            let row = at + r * stride;
            for (k, v) in [(a1 + d1 + 4) >> 3, (b1 + c1 + 4) >> 3, (b1 - c1 + 4) >> 3, (a1 - d1 + 4) >> 3].into_iter().enumerate() {
                px[row + k] = (px[row + k] as i32 + v).clamp(0, 255) as u8;
            }
        }
    }

    /// A plane of pixels (whole macroblocks) with the out-of-frame values of intra prediction (RFC 6386 section 12).
    struct Plane {
        px: Vec<u8>,
        stride: usize,
    }

    impl Plane {
        /// Pixel (x, y), with 127 above the frame (the corner too) and 129 left of it.
        fn at(&self, x: isize, y: isize) -> u8 {
            if y < 0 {
                127
            } else if x < 0 {
                129
            } else {
                self.px[y as usize * self.stride + x as usize]
            }
        }

        /// Whole-block prediction (16x16 luma or 8x8 chroma) of the block at (x, y) with `mode` (DC, V, H, TM).
        fn predict(&mut self, x: usize, y: usize, n: usize, mode: usize) {
            let (xi, yi) = (x as isize, y as isize);
            let above: Vec<u8> = (0..n).map(|i| self.at(xi + i as isize, yi - 1)).collect();
            let left: Vec<u8> = (0..n).map(|i| self.at(xi - 1, yi + i as isize)).collect();
            let corner = self.at(xi - 1, yi - 1) as i32;
            let shift = if n == 16 { 4 } else { 3 };
            let dc = {
                let sa: u32 = above.iter().map(|&v| v as u32).sum();
                let sl: u32 = left.iter().map(|&v| v as u32).sum();
                match (x > 0, y > 0) {
                    (true, true) => (sa + sl + n as u32) >> (shift + 1),
                    (false, true) => (sa + (n as u32 >> 1)) >> shift,
                    (true, false) => (sl + (n as u32 >> 1)) >> shift,
                    (false, false) => 128,
                }
            } as u8;
            for r in 0..n {
                let row = (y + r) * self.stride + x;
                for c in 0..n {
                    self.px[row + c] = match mode {
                        0 => dc,
                        1 => above[c],
                        2 => left[r],
                        _ => (left[r] as i32 + above[c] as i32 - corner).clamp(0, 255) as u8,
                    };
                }
            }
        }
    }

    fn avg3(x: u8, y: u8, z: u8) -> u8 {
        ((x as u32 + 2 * y as u32 + z as u32 + 2) >> 2) as u8
    }

    fn avg2(x: u8, y: u8) -> u8 {
        ((x as u32 + y as u32 + 1) >> 1) as u8
    }

    /// The prediction of a 4x4 luma subblock (RFC 6386 section 12.3): `a` = the pixel above-left followed by the
    /// 8 above (and above-right), `l` = the 4 to the left. Returns the 16 pixels by rows.
    fn predict4(a: &[u8; 9], l: &[u8; 4], mode: u8) -> [u8; 16] {
        let p = a[0];
        let at = |i: usize| a[i + 1]; // A[i], with A[-1] = P at a[0]
        // E: L[3], L[2], L[1], L[0], P, A[0..4].
        let e = [l[3], l[2], l[1], l[0], p, a[1], a[2], a[3], a[4]];
        let mut b = [0u8; 16];
        let mut set = |r: usize, c: usize, v: u8| b[4 * r + c] = v;
        match mode {
            0 => {
                let s: u32 = (0..4).map(|i| at(i) as u32 + l[i] as u32).sum();
                let v = ((s + 4) >> 3) as u8;
                for i in 0..16 {
                    set(i / 4, i % 4, v);
                }
            }
            1 => {
                for r in 0..4 {
                    for c in 0..4 {
                        set(r, c, (l[r] as i32 + at(c) as i32 - p as i32).clamp(0, 255) as u8);
                    }
                }
            }
            2 => {
                for c in 0..4 {
                    let v = avg3(a[c], a[c + 1], a[c + 2]);
                    for r in 0..4 {
                        set(r, c, v);
                    }
                }
            }
            3 => {
                let rows = [avg3(p, l[0], l[1]), avg3(l[0], l[1], l[2]), avg3(l[1], l[2], l[3]), avg3(l[2], l[3], l[3])];
                for r in 0..4 {
                    for c in 0..4 {
                        set(r, c, rows[r]);
                    }
                }
            }
            4 => {
                // Down-left: the diagonal r + c from the smoothed above row.
                for r in 0..4 {
                    for c in 0..4 {
                        let d = r + c;
                        set(r, c, if d < 6 { avg3(at(d), at(d + 1), at(d + 2)) } else { avg3(at(6), at(7), at(7)) });
                    }
                }
            }
            5 => {
                // Down-right: the diagonal c - r from the edge E.
                for r in 0..4 {
                    for c in 0..4 {
                        let i = 4 + c - r;
                        set(r, c, avg3(e[i - 1], e[i], e[i + 1]));
                    }
                }
            }
            6 => {
                let a3 = |i: usize| avg3(e[i - 1], e[i], e[i + 1]);
                let a2 = |i: usize| avg2(e[i], e[i + 1]);
                set(3, 0, a3(2));
                set(2, 0, a3(3));
                set(3, 1, a3(4));
                set(1, 0, a3(4));
                set(2, 1, a2(4));
                set(0, 0, a2(4));
                set(3, 2, a3(5));
                set(1, 1, a3(5));
                set(2, 2, a2(5));
                set(0, 1, a2(5));
                set(3, 3, a3(6));
                set(1, 2, a3(6));
                set(2, 3, a2(6));
                set(0, 2, a2(6));
                set(1, 3, a3(7));
                set(0, 3, a2(7));
            }
            7 => {
                let a3 = |i: usize| avg3(at(i - 1), at(i), at(i + 1));
                let a2 = |i: usize| avg2(at(i), at(i + 1));
                set(0, 0, a2(0));
                set(1, 0, a3(1));
                set(2, 0, a2(1));
                set(0, 1, a2(1));
                set(1, 1, a3(2));
                set(3, 0, a3(2));
                set(2, 1, a2(2));
                set(0, 2, a2(2));
                set(3, 1, a3(3));
                set(1, 2, a3(3));
                set(2, 2, a2(3));
                set(0, 3, a2(3));
                set(3, 2, a3(4));
                set(1, 3, a3(4));
                set(2, 3, a3(5));
                set(3, 3, a3(6));
            }
            8 => {
                let a3 = |i: usize| avg3(e[i - 1], e[i], e[i + 1]);
                let a2 = |i: usize| avg2(e[i], e[i + 1]);
                set(3, 0, a2(0));
                set(3, 1, a3(1));
                set(2, 0, a2(1));
                set(3, 2, a2(1));
                set(2, 1, a3(2));
                set(3, 3, a3(2));
                set(2, 2, a2(2));
                set(1, 0, a2(2));
                set(2, 3, a3(3));
                set(1, 1, a3(3));
                set(1, 2, a2(3));
                set(0, 0, a2(3));
                set(1, 3, a3(4));
                set(0, 1, a3(4));
                set(0, 2, a3(5));
                set(0, 3, a3(6));
            }
            _ => {
                set(0, 0, avg2(l[0], l[1]));
                set(0, 1, avg3(l[0], l[1], l[2]));
                set(0, 2, avg2(l[1], l[2]));
                set(1, 0, avg2(l[1], l[2]));
                set(0, 3, avg3(l[1], l[2], l[3]));
                set(1, 1, avg3(l[1], l[2], l[3]));
                set(1, 2, avg2(l[2], l[3]));
                set(2, 0, avg2(l[2], l[3]));
                set(1, 3, avg3(l[2], l[3], l[3]));
                set(2, 1, avg3(l[2], l[3], l[3]));
                for (r, c) in [(2, 2), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3)] {
                    set(r, c, l[3]);
                }
            }
        }
        b
    }

    fn c8(v: i32) -> i32 {
        v.clamp(-128, 127)
    }

    /// The loop filters across one edge (RFC 6386 section 15): `at` = the first pixel after the edge (q0), `across`
    /// = the step over the edge, `along` = the step along it, `n` pixels long.
    #[allow(clippy::too_many_arguments)]
    fn filter_edge(px: &mut [u8], at: usize, across: usize, along: usize, n: usize, simple: bool, mb_edge: bool, edge: i32, interior: i32, hev_t: i32) {
        let s = |v: u8| v as i32 - 128;
        let u = |v: i32| (c8(v) + 128) as u8;
        for k in 0..n {
            let q = at + k * along;
            let (p1, p0, q0, q1) = (s(px[q - 2 * across]), s(px[q - across]), s(px[q]), s(px[q + across]));
            if (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 > edge {
                continue;
            }
            // common_adjust: moves p0 and q0 towards each other; returns the q0 step.
            let common = |px: &mut [u8], outer: bool| -> i32 {
                let a = c8(if outer { c8(p1 - q1) } else { 0 } + 3 * (q0 - p0));
                let b = c8(a + 3) >> 3;
                let a = c8(a + 4) >> 3;
                px[q] = u(q0 - a);
                px[q - across] = u(p0 + b);
                a
            };
            if simple {
                common(px, true);
                continue;
            }
            let (p3, p2) = (s(px[q - 4 * across]), s(px[q - 3 * across]));
            let (q2, q3) = (s(px[q + 2 * across]), s(px[q + 3 * across]));
            if (p3 - p2).abs() > interior || (p2 - p1).abs() > interior || (p1 - p0).abs() > interior || (q3 - q2).abs() > interior || (q2 - q1).abs() > interior || (q1 - q0).abs() > interior {
                continue;
            }
            let hev = (p1 - p0).abs() > hev_t || (q1 - q0).abs() > hev_t;
            if mb_edge {
                if hev {
                    common(px, true);
                } else {
                    let w = c8(c8(p1 - q1) + 3 * (q0 - p0));
                    let a = c8((27 * w + 63) >> 7);
                    px[q] = u(q0 - a);
                    px[q - across] = u(p0 + a);
                    let a = c8((18 * w + 63) >> 7);
                    px[q + across] = u(q1 - a);
                    px[q - 2 * across] = u(p1 + a);
                    let a = c8((9 * w + 63) >> 7);
                    px[q + 2 * across] = u(q2 - a);
                    px[q - 3 * across] = u(p2 + a);
                }
            } else {
                let a = (common(px, hev) + 1) >> 1;
                if !hev {
                    px[q + across] = u(q1 - a);
                    px[q - 2 * across] = u(p1 + a);
                }
            }
        }
    }

    pub fn decode(d: &[u8]) -> Result<(usize, usize, Vec<u32>), String> {
        if d.len() < 10 {
            return Err(err("cadru taiat"));
        }
        let tag = d[0] as usize | (d[1] as usize) << 8 | (d[2] as usize) << 16;
        if tag & 1 != 0 {
            return Err(err("nu e cadru cheie"));
        }
        if d[3..6] != [0x9D, 0x01, 0x2A] {
            return Err(err("lipseste codul de start"));
        }
        let first_size = tag >> 5;
        let w = (d[6] as usize | (d[7] as usize) << 8) & 0x3FFF;
        let h = (d[8] as usize | (d[9] as usize) << 8) & 0x3FFF;
        let (mbw, mbh) = (w.div_ceil(16), h.div_ceil(16));
        if w == 0 || h == 0 || mbw * mbh * 256 > super::MAX_PIXELS {
            return Err(format!("WebP prea mare sau gol: {}x{}", w, h));
        }
        let first = d.get(10..10 + first_size).ok_or_else(|| err("prima partitie taiata"))?;
        let mut r = Bool::new(first);

        // The frame header (RFC 6386 section 19.2).
        r.lit(2); // colour space, clamping type: pixels are always clamped
        let segmentation = r.read(128);
        let (mut update_map, mut absolute) = (false, false);
        let mut seg_q = [0i32; 4];
        let mut seg_lf = [0i32; 4];
        let mut seg_probs = [255u8; 3];
        if segmentation {
            update_map = r.read(128);
            if r.read(128) {
                absolute = r.read(128);
                for q in seg_q.iter_mut() {
                    *q = r.opt_signed(7);
                }
                for l in seg_lf.iter_mut() {
                    *l = r.opt_signed(6);
                }
            }
            if update_map {
                for p in seg_probs.iter_mut() {
                    if r.read(128) {
                        *p = r.lit(8) as u8;
                    }
                }
            }
        }
        let simple = r.read(128);
        let lf_level = r.lit(6);
        let sharpness = r.lit(3);
        let mut ref_delta = 0;
        let mut mode_delta = 0;
        let lf_adjust = r.read(128);
        if lf_adjust && r.read(128) {
            for i in 0..4 {
                let v = r.opt_signed(6);
                if i == 0 {
                    ref_delta = v; // the intra frame's
                }
            }
            for i in 0..4 {
                let v = r.opt_signed(6);
                if i == 0 {
                    mode_delta = v; // B_PRED's
                }
            }
        }
        let partitions = 1usize << r.lit(2);
        let y_ac = r.lit(7);
        let deltas: [i32; 5] = core::array::from_fn(|_| r.opt_signed(4));
        r.read(128); // refresh_entropy_probs: one frame only
        let mut probs: Probs = DEFAULT_COEFF_PROBS;
        for (i, a) in probs.iter_mut().enumerate() {
            for (j, b) in a.iter_mut().enumerate() {
                for (k, c) in b.iter_mut().enumerate() {
                    for (l, p) in c.iter_mut().enumerate() {
                        if r.read(COEFF_UPDATE_PROBS[i][j][k][l]) {
                            *p = r.lit(8) as u8;
                        }
                    }
                }
            }
        }
        let skip_prob = if r.read(128) { Some(r.lit(8) as u8) } else { None };

        // The token partitions: sizes (3 bytes each but the last) after the first partition.
        let mut at = 10 + first_size;
        let sizes_at = at;
        at += 3 * (partitions - 1);
        if at > d.len() {
            return Err(err("partitii taiate"));
        }
        let mut parts = Vec::with_capacity(partitions);
        for i in 0..partitions {
            let n = if i + 1 < partitions {
                let s = sizes_at + 3 * i;
                d[s] as usize | (d[s + 1] as usize) << 8 | (d[s + 2] as usize) << 16
            } else {
                d.len() - at
            };
            let end = (at + n).min(d.len());
            parts.push(Bool::new(&d[at..end]));
            at = end;
        }

        // The dequantization factors and filter levels of the four segments.
        let qi = |i: i32| i.clamp(0, 127) as usize;
        let quants: [Quant; 4] = core::array::from_fn(|s| {
            let base = if !segmentation { y_ac } else if absolute { seg_q[s] } else { y_ac + seg_q[s] };
            Quant {
                ydc: DC_QLOOKUP[qi(base + deltas[0])],
                yac: AC_QLOOKUP[qi(base)],
                y2dc: DC_QLOOKUP[qi(base + deltas[1])] * 2,
                y2ac: (AC_QLOOKUP[qi(base + deltas[2])] * 155 / 100).max(8),
                uvdc: DC_QLOOKUP[qi(base + deltas[3])].min(132),
                uvac: AC_QLOOKUP[qi(base + deltas[4])],
            }
        });
        let seg_level = |s: usize| -> i32 {
            let l = if !segmentation { lf_level } else if absolute { seg_lf[s] } else { lf_level + seg_lf[s] };
            l.clamp(0, 63)
        };

        let mut y = Plane { px: vec![0; mbw * 16 * mbh * 16], stride: mbw * 16 };
        let mut u = Plane { px: vec![0; mbw * 8 * mbh * 8], stride: mbw * 8 };
        let mut v = Plane { px: vec![0; mbw * 8 * mbh * 8], stride: mbw * 8 };
        let mut filters = vec![Filter::default(); mbw * mbh];
        // The contexts: subblock modes and "has coefficients" flags (4 Y, 2 U, 2 V, Y2) above and to the left.
        let mut above_b = vec![[0u8; 4]; mbw];
        let mut above_nz = vec![[0u8; 9]; mbw];
        for my in 0..mbh {
            let mut left_b = [0u8; 4];
            let mut left_nz = [0u8; 9];
            let tp = &mut parts[my % partitions];
            for mx in 0..mbw {
                // The macroblock header (RFC 6386 sections 10, 11).
                let seg = if update_map { r.tree(&SEGMENT_TREE, &seg_probs) } else { 0 };
                let skip = skip_prob.is_some_and(|p| r.read(p));
                let ymode = r.tree(&YMODE_TREE, &KF_YMODE_PROB);
                let mut bmodes = [IMPLIED_B[ymode.min(3)]; 16];
                if ymode == B_PRED {
                    for i in 0..16 {
                        let a = if i < 4 { above_b[mx][i] } else { bmodes[i - 4] } as usize;
                        let l = if i % 4 == 0 { left_b[i / 4] } else { bmodes[i - 1] } as usize;
                        bmodes[i] = r.tree(&BMODE_TREE, &KF_BMODE_PROB[a][l]) as u8;
                    }
                }
                above_b[mx].copy_from_slice(&bmodes[12..16]);
                left_b = [bmodes[3], bmodes[7], bmodes[11], bmodes[15]];
                let uvmode = r.tree(&UV_TREE, &KF_UV_PROB);

                // The coefficients (RFC 6386 section 13): Y2 (when not B_PRED), 16 Y, 4 U, 4 V.
                let q = quants[seg];
                let mut coefs = [0i32; 384];
                let mut any = false;
                let a = &mut above_nz[mx];
                if !skip {
                    let (first, ytype) = if ymode != B_PRED {
                        let mut y2 = [0i32; 16];
                        let n = tokens(tp, &probs[1], (a[8] + left_nz[8]) as usize, 0, q.y2dc, q.y2ac, &mut y2);
                        let nz = (n > 0) as u8;
                        a[8] = nz;
                        left_nz[8] = nz;
                        any |= n > 0;
                        for (i, dc) in iwht(&y2).into_iter().enumerate() {
                            coefs[16 * i] = dc;
                        }
                        (1, 0)
                    } else {
                        (0, 3)
                    };
                    for b in 0..16 {
                        let (bx, by) = (b % 4, b / 4);
                        let ctx = (a[bx] + left_nz[by]) as usize;
                        let n = tokens(tp, &probs[ytype], ctx, first, q.ydc, q.yac, &mut coefs[16 * b..16 * b + 16]);
                        let nz = (n > first) as u8;
                        a[bx] = nz;
                        left_nz[by] = nz;
                        any |= n > first;
                    }
                    for b in 0..8 {
                        let (base, bx, by) = (4 + 2 * (b / 4), b % 2, (b / 2) % 2);
                        let ctx = (a[base + bx] + left_nz[base + by]) as usize;
                        let n = tokens(tp, &probs[2], ctx, 0, q.uvdc, q.uvac, &mut coefs[256 + 16 * b..256 + 16 * b + 16]);
                        let nz = (n > 0) as u8;
                        a[base + bx] = nz;
                        left_nz[base + by] = nz;
                        any |= n > 0;
                    }
                } else {
                    let keep = if ymode == B_PRED { 8 } else { 9 };
                    a[..keep].fill(0);
                    left_nz[..keep].fill(0);
                }

                // Prediction and reconstruction (RFC 6386 sections 12, 14).
                let (px, py) = (mx * 16, my * 16);
                if ymode != B_PRED {
                    y.predict(px, py, 16, ymode);
                    for b in 0..16 {
                        idct_add(&coefs[16 * b..16 * b + 16], &mut y.px, (py + 4 * (b / 4)) * y.stride + px + 4 * (b % 4), y.stride);
                    }
                } else {
                    // The pixels above and to the right of the macroblock, shared by its right column of subblocks.
                    let right: [u8; 4] = if my == 0 {
                        [127; 4]
                    } else if mx + 1 < mbw {
                        core::array::from_fn(|i| y.px[(py - 1) * y.stride + px + 16 + i])
                    } else {
                        [y.px[(py - 1) * y.stride + px + 15]; 4]
                    };
                    for b in 0..16 {
                        let (bx, by) = (b % 4, b / 4);
                        let (x0, y0) = ((px + 4 * bx) as isize, (py + 4 * by) as isize);
                        let mut a9 = [0u8; 9];
                        for (i, p) in a9.iter_mut().enumerate() {
                            let x = x0 - 1 + i as isize;
                            *p = if i >= 5 && bx == 3 { right[i - 5] } else if i >= 5 && y0 == 0 { 127 } else { y.at(x, y0 - 1) };
                        }
                        let l4: [u8; 4] = core::array::from_fn(|i| y.at(x0 - 1, y0 + i as isize));
                        let pred = predict4(&a9, &l4, bmodes[b]);
                        let base = y0 as usize * y.stride + x0 as usize;
                        for r4 in 0..4 {
                            y.px[base + r4 * y.stride..base + r4 * y.stride + 4].copy_from_slice(&pred[4 * r4..4 * r4 + 4]);
                        }
                        idct_add(&coefs[16 * b..16 * b + 16], &mut y.px, base, y.stride);
                    }
                }
                let (cx, cy) = (mx * 8, my * 8);
                for (k, plane) in [&mut u, &mut v].into_iter().enumerate() {
                    plane.predict(cx, cy, 8, uvmode);
                    for b in 0..4 {
                        let at = (cy + 4 * (b / 2)) * plane.stride + cx + 4 * (b % 2);
                        let c = 256 + 64 * k + 16 * b;
                        idct_add(&coefs[c..c + 16], &mut plane.px, at, plane.stride);
                    }
                }

                let mut level = seg_level(seg);
                if lf_adjust {
                    level += ref_delta;
                    if ymode == B_PRED {
                        level += mode_delta;
                    }
                    level = level.clamp(0, 63);
                }
                filters[my * mbw + mx] = Filter { level, inner: ymode == B_PRED || any };
            }
        }

        // The loop filter over the whole frame, macroblock by macroblock (RFC 6386 section 15).
        for my in 0..mbh {
            for mx in 0..mbw {
                let f = filters[my * mbw + mx];
                if f.level == 0 {
                    continue;
                }
                let mut interior = f.level;
                if sharpness > 0 {
                    interior >>= if sharpness > 4 { 2 } else { 1 };
                    interior = interior.min(9 - sharpness);
                }
                let interior = interior.max(1);
                let hev_t = if f.level >= 40 { 2 } else if f.level >= 15 { 1 } else { 0 };
                let (mb_limit, sub_limit) = ((f.level + 2) * 2 + interior, f.level * 2 + interior);
                let ys = y.stride;
                let (px, py) = (mx * 16, my * 16);
                let base = py * ys + px;
                let cs = u.stride;
                let cbase = my * 8 * cs + mx * 8;
                if mx > 0 {
                    filter_edge(&mut y.px, base, 1, ys, 16, simple, true, mb_limit, interior, hev_t);
                    if !simple {
                        for p in [&mut u.px, &mut v.px] {
                            filter_edge(p, cbase, 1, cs, 8, false, true, mb_limit, interior, hev_t);
                        }
                    }
                }
                if f.inner {
                    for x in [4, 8, 12] {
                        filter_edge(&mut y.px, base + x, 1, ys, 16, simple, false, sub_limit, interior, hev_t);
                    }
                    if !simple {
                        for p in [&mut u.px, &mut v.px] {
                            filter_edge(p, cbase + 4, 1, cs, 8, false, false, sub_limit, interior, hev_t);
                        }
                    }
                }
                if my > 0 {
                    filter_edge(&mut y.px, base, ys, 1, 16, simple, true, mb_limit, interior, hev_t);
                    if !simple {
                        for p in [&mut u.px, &mut v.px] {
                            filter_edge(p, cbase, cs, 1, 8, false, true, mb_limit, interior, hev_t);
                        }
                    }
                }
                if f.inner {
                    for yy in [4, 8, 12] {
                        filter_edge(&mut y.px, base + yy * ys, ys, 1, 16, simple, false, sub_limit, interior, hev_t);
                    }
                    if !simple {
                        for p in [&mut u.px, &mut v.px] {
                            filter_edge(p, cbase + 4 * cs, cs, 1, 8, false, false, sub_limit, interior, hev_t);
                        }
                    }
                }
            }
        }

        // YUV (BT.601, studio range) to RGB, with the chroma interpolated between its samples (weights 9-3-3-1).
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let mut out = Vec::with_capacity(w * h);
        for yy in 0..h {
            let cy = yy / 2;
            let cy2 = if yy % 2 == 1 { (cy + 1).min(ch - 1) } else { cy.saturating_sub(1) };
            for xx in 0..w {
                let cx = xx / 2;
                let cx2 = if xx % 2 == 1 { (cx + 1).min(cw - 1) } else { cx.saturating_sub(1) };
                let up = |p: &Plane| -> i32 {
                    let g = |x: usize, y: usize| p.px[y * p.stride + x] as i32;
                    (9 * g(cx, cy) + 3 * g(cx2, cy) + 3 * g(cx, cy2) + g(cx2, cy2) + 8) >> 4
                };
                let c = 298 * (y.px[yy * y.stride + xx] as i32 - 16);
                let (dd, ee) = (up(&u) - 128, up(&v) - 128);
                let r8 = ((c + 409 * ee + 128) >> 8).clamp(0, 255) as u32;
                let g8 = ((c - 100 * dd - 208 * ee + 128) >> 8).clamp(0, 255) as u32;
                let b8 = ((c + 516 * dd + 128) >> 8).clamp(0, 255) as u32;
                out.push(0xFF00_0000 | r8 << 16 | g8 << 8 | b8);
            }
        }
        Ok((w, h, out))
    }
}
