//! Ogg / Vorbis (P6-TUF-24 step 3b), written from the public specifications: Ogg pages (RFC 3533, CRC checked) and the
//! Vorbis I decoder (Xiph.org): the three headers, codebooks (Huffman + vector lookup types 1 and 2), floor type 1,
//! residues 0 / 1 / 2, channel coupling, the inverse MDCT (through a DCT-IV computed with a complex FFT), the Vorbis power
//! window and overlap-add, and the end trimmed to the last granule position. Floor type 0 (not made by encoders since
//! 2002) is refused with a message. Output: 16-bit samples (`Pcm`).

use crate::wav::Pcm;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

// ---------------------------------------------------------------------------------------------------------------------
// A little floating-point mathematics (no_std has no sin / cos / exp).

const PI: f64 = core::f64::consts::PI;

/// sin(x): reduced to [-pi/4, pi/4] around a multiple of pi/2, then Taylor (error below 1e-15).
pub fn sin(x: f64) -> f64 {
    let q = x / (PI / 2.0);
    let k = if q >= 0.0 { (q + 0.5) as i64 } else { (q - 0.5) as i64 };
    let r = x - k as f64 * (PI / 2.0);
    let (s, c) = sin_cos_small(r);
    match k.rem_euclid(4) {
        0 => s,
        1 => c,
        2 => -s,
        _ => -c,
    }
}

pub fn cos(x: f64) -> f64 {
    sin(x + PI / 2.0)
}

fn sin_cos_small(r: f64) -> (f64, f64) {
    let r2 = r * r;
    let (mut s, mut c) = (r, 1.0);
    let (mut ts, mut tc) = (r, 1.0);
    for n in 1..12 {
        ts *= -r2 / ((2 * n) as f64 * (2 * n + 1) as f64);
        tc *= -r2 / ((2 * n - 1) as f64 * (2 * n) as f64);
        s += ts;
        c += tc;
    }
    (s, c)
}

/// e^x: x = k ln2 + r, e^r by Taylor, times 2^k.
fn exp(x: f64) -> f64 {
    const LN2: f64 = core::f64::consts::LN_2;
    let k = if x >= 0.0 { (x / LN2 + 0.5) as i64 } else { (x / LN2 - 0.5) as i64 };
    let r = x - k as f64 * LN2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..25 {
        term *= r / n as f64;
        sum += term;
    }
    let mut p = 1.0;
    let base = if k >= 0 { 2.0 } else { 0.5 };
    for _ in 0..k.unsigned_abs() {
        p *= base;
    }
    sum * p
}

// ---------------------------------------------------------------------------------------------------------------------
// Bits, least significant first (the Vorbis packing).

#[derive(Debug)]
struct Eop;

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Self {
        Bits { d, pos: 0 }
    }
    fn bit(&mut self) -> Result<u32, Eop> {
        let b = *self.d.get(self.pos >> 3).ok_or(Eop)?;
        let v = (b >> (self.pos & 7)) & 1;
        self.pos += 1;
        Ok(v as u32)
    }
    fn read(&mut self, n: u32) -> Result<u32, Eop> {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.bit()? << i;
        }
        Ok(v)
    }
}

fn ilog(x: u32) -> u32 {
    32 - x.leading_zeros()
}

fn float32_unpack(x: u32) -> f64 {
    let mantissa = (x & 0x1F_FFFF) as f64;
    let exponent = ((x & 0x7FE0_0000) >> 21) as i32 - 788;
    let m = if x & 0x8000_0000 != 0 { -mantissa } else { mantissa };
    let mut p = 1.0;
    let base = if exponent >= 0 { 2.0 } else { 0.5 };
    for _ in 0..exponent.unsigned_abs() {
        p *= base;
    }
    m * p
}

/// The largest r with r^dims <= entries.
fn lookup1_values(entries: u32, dims: u32) -> u32 {
    let fits = |r: u64| {
        let mut p: u64 = 1;
        for _ in 0..dims {
            p = p.saturating_mul(r);
            if p > entries as u64 {
                return false;
            }
        }
        true
    };
    let mut r = 0u64;
    while fits(r + 1) {
        r += 1;
    }
    r as u32
}

// ---------------------------------------------------------------------------------------------------------------------
// Codebooks.

/// A node of the Huffman tree: two children (0 = none) or the entry it ends at.
#[derive(Clone, Copy, Default)]
struct Node {
    child: [u32; 2],
    entry: Option<u32>,
    /// No more codewords fit below (a leaf, or both children full).
    full: bool,
}

struct Codebook {
    dims: usize,
    entries: u32,
    tree: Vec<Node>,
    /// The vector of each entry (lookup types 1 and 2), dims values per entry; empty for scalar-only books.
    vectors: Vec<f64>,
}

impl Codebook {
    /// Puts a codeword of `len` bits in the lowest free place (the spec's rule: in order of entries, the lowest-valued
    /// codeword that neither starts nor is started by one given out before).
    fn insert(tree: &mut Vec<Node>, node: usize, depth: u32, len: u32, entry: u32) -> bool {
        if tree[node].full || tree[node].entry.is_some() {
            return false;
        }
        if depth == len {
            if tree[node].child != [0, 0] {
                return false; // something already below
            }
            tree[node].entry = Some(entry);
            tree[node].full = true;
            return true;
        }
        for b in 0..2 {
            if tree[node].child[b] == 0 {
                tree.push(Node::default());
                let at = tree.len() as u32 - 1;
                tree[node].child[b] = at;
            }
            let c = tree[node].child[b] as usize;
            if Self::insert(tree, c, depth + 1, len, entry) {
                let [l, r] = tree[node].child;
                tree[node].full = l != 0 && r != 0 && tree[l as usize].full && tree[r as usize].full;
                return true;
            }
        }
        false
    }

    fn read(b: &mut Bits) -> Result<Codebook, String> {
        let e = |_| String::from("antetul de configurare Vorbis se termina brusc");
        if b.read(24).map_err(e)? != 0x56_4342 {
            return Err(String::from("carte de coduri Vorbis fara semnul BCV"));
        }
        let dims = b.read(16).map_err(e)? as usize;
        let entries = b.read(24).map_err(e)?;
        let mut lens = vec![0u32; entries as usize];
        if b.read(1).map_err(e)? == 0 {
            let sparse = b.read(1).map_err(e)? == 1;
            for l in lens.iter_mut() {
                if !sparse || b.read(1).map_err(e)? == 1 {
                    *l = b.read(5).map_err(e)? + 1;
                }
            }
        } else {
            let mut len = b.read(5).map_err(e)? + 1;
            let mut at = 0u32;
            while at < entries {
                let n = b.read(ilog(entries - at)).map_err(e)?;
                if at + n > entries || len > 32 {
                    return Err(String::from("lungimi de coduri Vorbis nevalide"));
                }
                for l in &mut lens[at as usize..(at + n) as usize] {
                    *l = len;
                }
                at += n;
                len += 1;
            }
        }
        let lookup = b.read(4).map_err(e)?;
        let mut vectors = Vec::new();
        if lookup == 1 || lookup == 2 {
            let min = float32_unpack(b.read(32).map_err(e)?);
            let delta = float32_unpack(b.read(32).map_err(e)?);
            let bits = b.read(4).map_err(e)? + 1;
            let seq = b.read(1).map_err(e)? == 1;
            let values = if lookup == 1 { lookup1_values(entries, dims as u32) } else { entries.saturating_mul(dims as u32) };
            if values as u64 > 1 << 24 {
                return Err(String::from("carte de coduri Vorbis prea mare"));
            }
            let mut mult = Vec::with_capacity(values as usize);
            for _ in 0..values {
                mult.push(b.read(bits).map_err(e)? as f64);
            }
            vectors.reserve(entries as usize * dims);
            for entry in 0..entries as usize {
                let mut last = 0.0;
                let mut divisor = 1usize;
                for i in 0..dims {
                    let off = if lookup == 1 { (entry / divisor) % values.max(1) as usize } else { entry * dims + i };
                    let v = mult.get(off).copied().unwrap_or(0.0) * delta + min + last;
                    if seq {
                        last = v;
                    }
                    vectors.push(v);
                    divisor *= values.max(1) as usize;
                }
            }
        } else if lookup != 0 {
            return Err(format!("tip de cautare Vorbis {} necunoscut", lookup));
        }
        let mut tree = vec![Node::default()];
        let used = lens.iter().filter(|&&l| l > 0).count();
        for (i, &l) in lens.iter().enumerate() {
            if l > 0 && !Self::insert(&mut tree, 0, 0, l, i as u32) {
                return Err(String::from("carte de coduri Vorbis supraspecificata"));
            }
        }
        if used == 1 {
            // A single codeword: it is read as one bit, whatever it is.
            let entry = lens.iter().position(|&l| l > 0).unwrap_or(0) as u32;
            tree = vec![Node { child: [1, 1], entry: None, full: true }, Node { child: [0, 0], entry: Some(entry), full: true }];
        }
        Ok(Codebook { dims, entries, tree, vectors })
    }

    fn scalar(&self, b: &mut Bits) -> Result<u32, Eop> {
        let mut n = 0usize;
        loop {
            if let Some(e) = self.tree[n].entry {
                return Ok(e);
            }
            let c = self.tree[n].child[b.bit()? as usize];
            if c == 0 {
                return Err(Eop); // a codeword the book does not have: treated as the end of the packet
            }
            n = c as usize;
        }
    }

    fn vector(&self, b: &mut Bits) -> Result<&[f64], Eop> {
        let e = self.scalar(b)? as usize;
        self.vectors.get(e * self.dims..e * self.dims + self.dims).ok_or(Eop)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Setup header pieces.

struct Floor1 {
    partition_class: Vec<usize>,
    class_dims: Vec<usize>,
    class_sub: Vec<u32>,
    class_master: Vec<usize>,
    sub_books: Vec<Vec<i32>>,
    multiplier: u32,
    xs: Vec<u32>,
    /// Indices of `xs` in increasing x order; low / high neighbours of each point (from index 2).
    order: Vec<usize>,
    neighbours: Vec<(usize, usize)>,
}

struct Residue {
    kind: u32,
    begin: usize,
    end: usize,
    part_size: usize,
    classifications: usize,
    classbook: usize,
    books: Vec<[i32; 8]>,
}

struct Mapping {
    coupling: Vec<(usize, usize)>,
    mux: Vec<usize>,
    submaps: Vec<(usize, usize)>, // (floor, residue)
}

struct Mode {
    long: bool,
    mapping: usize,
}

fn floor1_read(b: &mut Bits, books: &[Codebook]) -> Result<Floor1, Eop> {
    let partitions = b.read(5)? as usize;
    let mut partition_class = Vec::with_capacity(partitions);
    for _ in 0..partitions {
        partition_class.push(b.read(4)? as usize);
    }
    let classes = partition_class.iter().copied().max().map_or(0, |m| m + 1);
    let (mut class_dims, mut class_sub, mut class_master, mut sub_books) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for _ in 0..classes {
        class_dims.push(b.read(3)? as usize + 1);
        let sub = b.read(2)?;
        class_sub.push(sub);
        class_master.push(if sub > 0 { b.read(8)? as usize } else { 0 });
        let mut v = Vec::new();
        for _ in 0..1 << sub {
            v.push(b.read(8)? as i32 - 1);
        }
        sub_books.push(v);
    }
    let multiplier = b.read(2)? + 1;
    let range_bits = b.read(4)?;
    let mut xs = vec![0, 1 << range_bits];
    for &c in &partition_class {
        for _ in 0..class_dims[c] {
            xs.push(b.read(range_bits)?);
        }
    }
    if xs.len() > 65 || class_master.iter().any(|&m| m >= books.len()) || sub_books.iter().flatten().any(|&k| k >= books.len() as i32) {
        return Err(Eop);
    }
    let mut order: Vec<usize> = (0..xs.len()).collect();
    order.sort_by_key(|&i| xs[i]);
    let mut neighbours = vec![(0, 0); xs.len()];
    for i in 2..xs.len() {
        let (mut lo, mut hi) = (0usize, 1usize);
        for j in 0..i {
            if xs[j] < xs[i] && xs[j] > xs[lo] {
                lo = j;
            }
            if xs[j] > xs[i] && xs[j] < xs[hi] {
                hi = j;
            }
        }
        neighbours[i] = (lo, hi);
    }
    Ok(Floor1 { partition_class, class_dims, class_sub, class_master, sub_books, multiplier, xs, order, neighbours })
}

fn render_point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let err = dy.abs() * (x - x0);
    let off = err / adx;
    if dy < 0 { y0 - off } else { y0 + off }
}

fn render_line(x0: i32, y0: i32, x1: i32, y1: i32, v: &mut [i32]) {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let base = dy / adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = dy.abs() - base.abs() * adx;
    let (mut y, mut err) = (y0, 0);
    if (x0 as usize) < v.len() {
        v[x0 as usize] = y;
    }
    for x in x0 + 1..x1 {
        err += ady;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        if (x as usize) < v.len() {
            v[x as usize] = y;
        }
    }
}

impl Floor1 {
    /// Decodes this channel's floor into `out` (n/2 values), or Ok(false) if the channel is silent in this packet.
    fn decode(&self, b: &mut Bits, books: &[Codebook], table: &[f64; 256], out: &mut [f64]) -> Result<bool, Eop> {
        if b.bit()? == 0 {
            return Ok(false);
        }
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let mut y: Vec<i32> = Vec::with_capacity(self.xs.len());
        y.push(b.read(ilog(range - 1))? as i32);
        y.push(b.read(ilog(range - 1))? as i32);
        for &class in &self.partition_class {
            let (dims, sub) = (self.class_dims[class], self.class_sub[class]);
            let mut cval = if sub > 0 { books[self.class_master[class]].scalar(b)? } else { 0 };
            for _ in 0..dims {
                let book = self.sub_books[class][(cval & ((1 << sub) - 1)) as usize];
                cval >>= sub;
                y.push(if book >= 0 { books[book as usize].scalar(b)? as i32 } else { 0 });
            }
        }
        // Amplitude values to the curve's points (step 2 of the spec).
        let n = self.xs.len();
        let range = range as i32;
        let mut used = vec![false; n];
        let mut fy = vec![0i32; n];
        used[0] = true;
        used[1] = true;
        fy[0] = y[0];
        fy[1] = y[1];
        for i in 2..n {
            let (lo, hi) = self.neighbours[i];
            let pred = render_point(self.xs[lo] as i32, fy[lo], self.xs[hi] as i32, fy[hi], self.xs[i] as i32);
            let val = y[i];
            let high_room = range - pred;
            let low_room = pred;
            let room = if high_room < low_room { high_room * 2 } else { low_room * 2 };
            if val != 0 {
                used[lo] = true;
                used[hi] = true;
                used[i] = true;
                fy[i] = if val >= room {
                    if high_room > low_room { val - low_room + pred } else { pred - val + high_room - 1 }
                } else if val & 1 == 1 {
                    pred - (val + 1) / 2
                } else {
                    pred + val / 2
                };
            } else {
                fy[i] = pred;
            }
        }
        // The curve: lines between the used points in x order, then the dB table.
        let half = out.len();
        let mut curve = vec![0i32; half];
        let m = self.multiplier as i32;
        let (mut lx, mut ly) = (0i32, fy[self.order[0]] * m);
        for &i in &self.order[1..] {
            if used[i] {
                let (hx, hy) = (self.xs[i] as i32, fy[i] * m);
                if hx > lx {
                    render_line(lx, ly, hx, hy, &mut curve);
                }
                lx = hx;
                ly = hy;
            }
        }
        if (lx as usize) < half {
            render_line(lx, ly, half as i32, ly, &mut curve);
        }
        for (o, &c) in out.iter_mut().zip(curve.iter()) {
            *o = table[c.clamp(0, 255) as usize];
        }
        Ok(true)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The inverse MDCT: y[n] = sum_k X[k] cos(2 pi / N (n + 1/2 + N/4)(k + 1/2)), through a DCT-IV of size N/2.

struct Mdct {
    n: usize,
    /// Pre-twiddles exp(-i pi k / M), post-twiddles exp(-i pi (4k + 1) / (4M)), k < M/2, and the FFT's roots
    /// exp(-2 pi i j / (M/2)). With v[k] = (X[2k] + i X[M-1-2k]) pre[k] and T = FFT(v) post: u[2n] = Re T[n],
    /// u[M-1-2n] = -Im T[n] (the even and odd outputs of the DCT-IV, split by the usual half-size trick).
    pre: Vec<(f64, f64)>,
    tw: Vec<(f64, f64)>,
    roots: Vec<(f64, f64)>,
}

impl Mdct {
    fn new(n: usize) -> Mdct {
        let m = n / 2;
        let l = m / 2;
        let pre = (0..l).map(|k| {
            let a = -PI * k as f64 / m as f64;
            (cos(a), sin(a))
        });
        let tw = (0..l).map(|k| {
            let a = -PI * (4 * k + 1) as f64 / (4 * m) as f64;
            (cos(a), sin(a))
        });
        let roots = (0..l).map(|j| {
            let a = -2.0 * PI * j as f64 / l as f64;
            (cos(a), sin(a))
        });
        Mdct { n, pre: pre.collect(), tw: tw.collect(), roots: roots.collect() }
    }

    /// In-place radix-2 FFT of size L (a power of two).
    fn fft(&self, re: &mut [f64], im: &mut [f64]) {
        let l = re.len();
        let mut j = 0;
        for i in 1..l {
            let mut bit = l >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= l {
            let step = l / size;
            for start in (0..l).step_by(size) {
                for k in 0..size / 2 {
                    let (wr, wi) = self.roots[k * step];
                    let (a, b) = (start + k, start + k + size / 2);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            size <<= 1;
        }
    }

    /// DCT-IV of size M: u[n] = sum_k X[k] cos(pi / M (n + 1/2)(k + 1/2)).
    fn dct4(&self, x: &[f64]) -> Vec<f64> {
        let m = x.len();
        let l = m / 2;
        let (mut re, mut im) = (vec![0.0; l], vec![0.0; l]);
        for k in 0..l {
            let (a, b) = (x[2 * k], x[m - 1 - 2 * k]);
            let (c, s) = self.pre[k];
            re[k] = a * c - b * s;
            im[k] = a * s + b * c;
        }
        self.fft(&mut re, &mut im);
        let mut u = vec![0.0; m];
        for k in 0..l {
            let (c, s) = self.tw[k];
            let r = re[k] * c - im[k] * s;
            let i = re[k] * s + im[k] * c;
            u[2 * k] = r;
            u[m - 1 - 2 * k] = -i;
        }
        u
    }

    fn inverse(&self, x: &[f64]) -> Vec<f64> {
        let n = self.n;
        let m = n / 2;
        let u = self.dct4(x);
        let mut y = vec![0.0; n];
        for (i, v) in y.iter_mut().enumerate() {
            *v = if i < m / 2 {
                u[i + m / 2]
            } else if i < 3 * m / 2 {
                -u[3 * m / 2 - 1 - i]
            } else {
                -u[i - 3 * m / 2]
            };
        }
        y
    }
}

/// The Vorbis window slope: sin(pi/2 sin^2((i + 1/2) / len pi/2)), i < len.
fn slope(len: usize) -> Vec<f64> {
    (0..len)
        .map(|i| {
            let s = sin((i as f64 + 0.5) / len as f64 * PI / 2.0);
            sin(PI / 2.0 * s * s)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// Ogg pages into packets.

fn ogg_crc(d: &[u8]) -> u32 {
    let mut c = 0u32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { c << 1 ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    c
}

/// The packets of the first logical stream, and the last granule position seen.
fn packets(d: &[u8]) -> Result<(Vec<Vec<u8>>, i64), String> {
    let mut at = 0;
    let mut serial = None;
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut granule = -1i64;
    while at + 27 <= d.len() {
        if &d[at..at + 4] != b"OggS" {
            return Err(format!("pagina Ogg stricata la octetul {}", at));
        }
        let segs = d[at + 26] as usize;
        let head = 27 + segs;
        let lacing = d.get(at + 27..at + head).ok_or("pagina Ogg taiata")?;
        let body: usize = lacing.iter().map(|&l| l as usize).sum();
        let page = d.get(at..at + head + body).ok_or("pagina Ogg taiata")?;
        let mut check = page.to_vec();
        check[22..26].fill(0);
        let crc = u32::from_le_bytes([page[22], page[23], page[24], page[25]]);
        if ogg_crc(&check) != crc {
            return Err(format!("pagina Ogg de la octetul {} e stricata (CRC)", at));
        }
        let s = u32::from_le_bytes([page[14], page[15], page[16], page[17]]);
        if *serial.get_or_insert(s) == s {
            if page[5] & 1 == 0 && !cur.is_empty() {
                out.push(core::mem::take(&mut cur)); // a packet left unfinished: closed (lost continuation)
            }
            let mut p = head;
            for &l in lacing {
                cur.extend_from_slice(&page[p..p + l as usize]);
                p += l as usize;
                if l < 255 {
                    out.push(core::mem::take(&mut cur));
                }
            }
            let g = i64::from_le_bytes(page[6..14].try_into().unwrap_or([0; 8]));
            if g >= 0 {
                granule = g;
            }
        }
        at += head + body;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok((out, granule))
}

// ---------------------------------------------------------------------------------------------------------------------

/// Reads a whole Ogg / Vorbis file.
pub fn parse(d: &[u8]) -> Result<Pcm, String> {
    if d.get(0..4) != Some(b"OggS") {
        return Err(String::from("nu e un fisier Ogg (lipseste OggS)"));
    }
    let (pk, last_granule) = packets(d)?;
    if pk.len() < 3 || pk[0].get(0..7) != Some(b"\x01vorbis") {
        return Err(String::from("fisierul Ogg nu contine Vorbis (lipseste antetul de identificare)"));
    }
    // Identification header.
    let id = &pk[0];
    if id.len() < 30 {
        return Err(String::from("antetul de identificare Vorbis e prea scurt"));
    }
    let channels = id[11] as usize;
    let rate = u32::from_le_bytes([id[12], id[13], id[14], id[15]]);
    let (bs0, bs1) = (1usize << (id[28] & 0xF), 1usize << (id[28] >> 4));
    if channels == 0 || rate == 0 || bs0 < 64 || bs1 < bs0 || bs1 > 8192 {
        return Err(format!("antet Vorbis nevalid ({} canale, {} Hz, blocuri {} / {})", channels, rate, bs0, bs1));
    }
    if pk[1].get(0..7) != Some(b"\x03vorbis") || pk[2].get(0..7) != Some(b"\x05vorbis") {
        return Err(String::from("antetele Vorbis de comentarii / configurare lipsesc"));
    }
    // Setup header.
    let e = |_| String::from("antetul de configurare Vorbis se termina brusc");
    let mut b = Bits::new(&pk[2][7..]);
    let mut books = Vec::new();
    for _ in 0..b.read(8).map_err(e)? + 1 {
        books.push(Codebook::read(&mut b)?);
    }
    for _ in 0..b.read(6).map_err(e)? + 1 {
        if b.read(16).map_err(e)? != 0 {
            return Err(String::from("transformare de timp Vorbis nevalida"));
        }
    }
    let mut floors = Vec::new();
    for _ in 0..b.read(6).map_err(e)? + 1 {
        match b.read(16).map_err(e)? {
            1 => floors.push(floor1_read(&mut b, &books).map_err(|_| String::from("podea Vorbis de tipul 1 nevalida"))?),
            0 => return Err(String::from("Vorbis cu podea de tipul 0 (format vechi): nu il stiu")),
            t => return Err(format!("podea Vorbis de tipul {} necunoscut", t)),
        }
    }
    let mut residues = Vec::new();
    for _ in 0..b.read(6).map_err(e)? + 1 {
        let kind = b.read(16).map_err(e)?;
        if kind > 2 {
            return Err(format!("rest Vorbis de tipul {} necunoscut", kind));
        }
        let begin = b.read(24).map_err(e)? as usize;
        let end = b.read(24).map_err(e)? as usize;
        let part_size = b.read(24).map_err(e)? as usize + 1;
        let classifications = b.read(6).map_err(e)? as usize + 1;
        let classbook = b.read(8).map_err(e)? as usize;
        let mut cascade = Vec::new();
        for _ in 0..classifications {
            let low = b.read(3).map_err(e)?;
            let high = if b.read(1).map_err(e)? == 1 { b.read(5).map_err(e)? } else { 0 };
            cascade.push(high << 3 | low);
        }
        let mut rbooks = Vec::new();
        for c in cascade {
            let mut row = [-1i32; 8];
            for (j, r) in row.iter_mut().enumerate() {
                if c >> j & 1 == 1 {
                    *r = b.read(8).map_err(e)? as i32;
                }
            }
            rbooks.push(row);
        }
        if classbook >= books.len() || rbooks.iter().flatten().any(|&k| k >= books.len() as i32) {
            return Err(String::from("rest Vorbis cu o carte de coduri inexistenta"));
        }
        residues.push(Residue { kind, begin, end, part_size, classifications, classbook, books: rbooks });
    }
    let mut mappings = Vec::new();
    for _ in 0..b.read(6).map_err(e)? + 1 {
        if b.read(16).map_err(e)? != 0 {
            return Err(String::from("tip de mapare Vorbis necunoscut"));
        }
        let submaps = if b.read(1).map_err(e)? == 1 { b.read(4).map_err(e)? as usize + 1 } else { 1 };
        let mut coupling = Vec::new();
        if b.read(1).map_err(e)? == 1 {
            let bits = ilog(channels as u32 - 1);
            for _ in 0..b.read(8).map_err(e)? + 1 {
                let (mag, ang) = (b.read(bits).map_err(e)? as usize, b.read(bits).map_err(e)? as usize);
                if mag == ang || mag >= channels || ang >= channels {
                    return Err(String::from("cuplare de canale Vorbis nevalida"));
                }
                coupling.push((mag, ang));
            }
        }
        if b.read(2).map_err(e)? != 0 {
            return Err(String::from("biti rezervati Vorbis nenuli"));
        }
        let mut mux = vec![0usize; channels];
        if submaps > 1 {
            for m in mux.iter_mut() {
                *m = b.read(4).map_err(e)? as usize;
            }
        }
        let mut sm = Vec::new();
        for _ in 0..submaps {
            b.read(8).map_err(e)?;
            let (f, r) = (b.read(8).map_err(e)? as usize, b.read(8).map_err(e)? as usize);
            if f >= floors.len() || r >= residues.len() {
                return Err(String::from("mapare Vorbis catre o podea sau un rest inexistent"));
            }
            sm.push((f, r));
        }
        if mux.iter().any(|&m| m >= submaps) {
            return Err(String::from("mapare Vorbis nevalida"));
        }
        mappings.push(Mapping { coupling, mux, submaps: sm });
    }
    let mut modes = Vec::new();
    for _ in 0..b.read(6).map_err(e)? + 1 {
        let long = b.read(1).map_err(e)? == 1;
        b.read(32).map_err(e)?; // window and transform types (both 0)
        let mapping = b.read(8).map_err(e)? as usize;
        if mapping >= mappings.len() {
            return Err(String::from("mod Vorbis catre o mapare inexistenta"));
        }
        modes.push(Mode { long, mapping });
    }
    if b.read(1).map_err(e)? != 1 {
        return Err(String::from("antetul de configurare Vorbis nu se incheie corect"));
    }

    // Tables.
    let mut db = [0.0f64; 256];
    for (i, v) in db.iter_mut().enumerate() {
        // 0.546875 dB a step (140 dB over 256 steps), 1.0 at the top.
        *v = exp((i as f64 - 255.0) * 0.546875 / 20.0 * core::f64::consts::LN_10);
    }
    let mdct = [Mdct::new(bs0), Mdct::new(bs1)];
    let slopes = [slope(bs0 / 2), slope(bs1 / 2)];

    // Audio packets.
    let mode_bits = ilog(modes.len() as u32 - 1);
    let mut out: Vec<i32> = Vec::new();
    let mut prev: Option<Vec<Vec<f64>>> = None; // the previous windowed block, per channel
    let mut floor = vec![vec![0.0f64; bs1 / 2]; channels];
    let mut spectrum = vec![vec![0.0f64; bs1 / 2]; channels];
    for p in &pk[3..] {
        let mut b = Bits::new(p);
        if b.read(1).map_or(true, |t| t != 0) {
            continue; // not an audio packet (or empty)
        }
        let Ok(mode_no) = b.read(mode_bits) else { continue };
        let Some(mode) = modes.get(mode_no as usize) else { continue };
        let n = if mode.long { bs1 } else { bs0 };
        let (prev_long, next_long) = if mode.long {
            match (b.bit(), b.bit()) {
                (Ok(a), Ok(c)) => (a == 1, c == 1),
                _ => continue,
            }
        } else {
            (false, false)
        };
        let map = &mappings[mode.mapping];
        let half = n / 2;
        // Floors.
        let mut silent = vec![false; channels];
        let mut eop = false;
        for ch in 0..channels {
            let (f, _) = map.submaps[map.mux[ch]];
            match floors[f].decode(&mut b, &books, &db, &mut floor[ch][..half]) {
                Ok(used) => silent[ch] = !used,
                Err(Eop) => {
                    silent[ch] = true;
                    eop = true;
                }
            }
            spectrum[ch][..half].fill(0.0);
        }
        // Coupled channels are decoded when either one has sound.
        let mut no_residue = silent.clone();
        for &(m, a) in &map.coupling {
            if !no_residue[m] || !no_residue[a] {
                no_residue[m] = false;
                no_residue[a] = false;
            }
        }
        // Residues, submap by submap.
        if !eop {
            for (s, &(_, r)) in map.submaps.iter().enumerate() {
                let chans: Vec<usize> = (0..channels).filter(|&c| map.mux[c] == s).collect();
                let skip: Vec<bool> = chans.iter().map(|&c| no_residue[c]).collect();
                let res = &residues[r];
                let mut vecs: Vec<Vec<f64>> = Vec::new();
                if res.kind == 2 {
                    if skip.iter().all(|&x| x) {
                        continue;
                    }
                    let mut v = vec![vec![0.0; half * chans.len()]];
                    decode_residue(&mut b, res, &books, &mut v, &[false], half * chans.len());
                    let v = &v[0];
                    for (j, &c) in chans.iter().enumerate() {
                        for i in 0..half {
                            spectrum[c][i] = v[i * chans.len() + j];
                        }
                    }
                } else {
                    vecs.resize(chans.len(), vec![0.0; half]);
                    decode_residue(&mut b, res, &books, &mut vecs, &skip, half);
                    for (j, &c) in chans.iter().enumerate() {
                        spectrum[c][..half].copy_from_slice(&vecs[j]);
                    }
                }
            }
        }
        // Inverse coupling, last step first.
        for &(m, a) in map.coupling.iter().rev() {
            for i in 0..half {
                let (mv, av) = (spectrum[m][i], spectrum[a][i]);
                let (nm, na) = if mv > 0.0 {
                    if av > 0.0 { (mv, mv - av) } else { (mv + av, mv) }
                } else if av > 0.0 {
                    (mv, mv + av)
                } else {
                    (mv - av, mv)
                };
                spectrum[m][i] = nm;
                spectrum[a][i] = na;
            }
        }
        // Floor times residue, inverse MDCT, window.
        let (ls, le, ln) = if mode.long && !prev_long { (n / 4 - bs0 / 4, n / 4 + bs0 / 4, bs0 / 2) } else { (0, n / 2, n / 2) };
        let (rs, re, rn) = if mode.long && !next_long { (3 * n / 4 - bs0 / 4, 3 * n / 4 + bs0 / 4, bs0 / 2) } else { (n / 2, n, n / 2) };
        let left = if ln == bs0 / 2 { &slopes[0] } else { &slopes[1] };
        let right = if rn == bs0 / 2 { &slopes[0] } else { &slopes[1] };
        let mut cur: Vec<Vec<f64>> = Vec::with_capacity(channels);
        for ch in 0..channels {
            if silent[ch] {
                cur.push(vec![0.0; n]);
                continue;
            }
            let x: Vec<f64> = (0..half).map(|i| spectrum[ch][i] * floor[ch][i]).collect();
            let mut y = mdct[if mode.long { 1 } else { 0 }].inverse(&x);
            for (i, v) in y.iter_mut().enumerate() {
                let w = if i < ls {
                    0.0
                } else if i < le {
                    left[i - ls]
                } else if i < rs {
                    1.0
                } else if i < re {
                    right[rn - 1 - (i - rs)]
                } else {
                    0.0
                };
                *v *= w;
            }
            cur.push(y);
        }
        // Overlap-add: from the previous block's centre to this block's centre.
        if let Some(pv) = &prev {
            let pn = pv[0].len();
            let count = pn / 4 + n / 4;
            let base = out.len();
            out.resize(base + count * channels, 0);
            for j in 0..count {
                for ch in 0..channels {
                    let pi = pn / 2 + j;
                    let ci = j as isize - (pn / 4) as isize + (n / 4) as isize;
                    let mut v = if pi < pn { pv[ch][pi] } else { 0.0 };
                    if ci >= 0 && (ci as usize) < n {
                        v += cur[ch][ci as usize];
                    }
                    let s = v * 32768.0;
                    let s = if s >= 0.0 { s + 0.5 } else { s - 0.5 };
                    out[base + j * channels + ch] = (s as i64).clamp(-32768, 32767) as i32;
                }
            }
        }
        prev = Some(cur);
    }
    // The last page's granule position is the number of frames in the stream.
    let frames = out.len() / channels;
    if last_granule >= 0 && (last_granule as usize) < frames {
        out.truncate(last_granule as usize * channels);
    }
    Ok(Pcm { rate, channels: channels as u16, bits: 16, kind: String::from("Ogg Vorbis"), samples: out })
}

fn decode_residue(b: &mut Bits, res: &Residue, books: &[Codebook], vecs: &mut [Vec<f64>], skip: &[bool], size: usize) {
    let begin = res.begin.min(size);
    let end = res.end.min(size);
    let psize = res.part_size;
    if end <= begin {
        return;
    }
    let parts = (end - begin) / psize;
    let classbook = &books[res.classbook];
    let per_word = classbook.dims.max(1);
    let mut classes = vec![vec![0usize; parts + per_word]; vecs.len()];
    for pass in 0..8 {
        let mut part = 0;
        while part < parts {
            if pass == 0 {
                for (j, cl) in classes.iter_mut().enumerate() {
                    if skip[j] {
                        continue;
                    }
                    let Ok(mut t) = classbook.scalar(b) else { return };
                    for i in (0..per_word).rev() {
                        cl[part + i] = t as usize % res.classifications;
                        t /= res.classifications as u32;
                    }
                }
            }
            for _ in 0..per_word {
                if part >= parts {
                    break;
                }
                for (j, v) in vecs.iter_mut().enumerate() {
                    if skip[j] {
                        continue;
                    }
                    let book = res.books[classes[j][part]][pass];
                    if book < 0 {
                        continue;
                    }
                    let book = &books[book as usize];
                    if book.vectors.is_empty() {
                        return;
                    }
                    let off = begin + part * psize;
                    let dims = book.dims;
                    if res.kind == 0 {
                        let step = psize / dims;
                        for s in 0..step {
                            let Ok(e) = book.vector(b) else { return };
                            for (k, &x) in e.iter().enumerate() {
                                v[off + s + k * step] += x;
                            }
                        }
                    } else {
                        let mut i = 0;
                        while i < psize {
                            let Ok(e) = book.vector(b) else { return };
                            for &x in e {
                                if i < psize {
                                    v[off + i] += x;
                                }
                                i += 1;
                            }
                        }
                    }
                }
                part += 1;
            }
        }
    }
}
