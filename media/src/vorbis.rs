//! Vorbis I, written from the public specification of Xiph.Org ("Vorbis I specification"): the three headers, the
//! codebooks (Huffman trees from the lengths, vector lookup types 1 and 2), floor type 1, residue types 0, 1 and 2,
//! mappings with coupled channels, the windows and the inverse MDCT, the overlap of blocks. Floor type 0, which no
//! encoder in use makes any more, is not here yet: a stream that uses it is not decoded.
//!
//! The inverse MDCT is done through a DCT-IV of half the size, itself through a complex FFT of a quarter of the
//! size (a textbook factorisation; written here, checked against the direct sum in the tests).

use crate::num::sin_cos;
use crate::ogg;
use crate::{Limit, Samples, Sound};
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

/// Bits, least significant first (Vorbis I, 2.1.4). Reading past the end gives `None` ("end of packet").
struct Bits<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    fn u(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if n > 32 || self.at + n as usize > self.b.len() * 8 {
            self.at = self.b.len() * 8;
            return None;
        }
        let byte = self.at / 8;
        let mut w = [0u8; 8];
        let end = (byte + 8).min(self.b.len());
        w[..end - byte].copy_from_slice(&self.b[byte..end]);
        let v = u64::from_le_bytes(w) >> (self.at % 8);
        self.at += n as usize;
        Some((v & ((1u64 << n) - 1)) as u32)
    }
    fn bit(&mut self) -> Option<bool> {
        self.u(1).map(|v| v == 1)
    }
}

fn ilog(v: u32) -> u32 {
    32 - v.leading_zeros()
}

fn float32_unpack(x: u32) -> f32 {
    let mantissa = (x & 0x1F_FFFF) as f64;
    let exp = ((x & 0x7FE0_0000) >> 21) as i32 - 788;
    let m = if x & 0x8000_0000 != 0 { -mantissa } else { mantissa };
    let mut v = m;
    // 2^exp, with exp between -788 and 235.
    let (mut e, mut k) = (exp, 2.0f64);
    let neg = e < 0;
    if neg {
        e = -e;
    }
    let mut p = 1.0f64;
    while e > 0 {
        if e & 1 != 0 {
            p *= k;
        }
        k *= k;
        e >>= 1;
    }
    v = if neg { v / p } else { v * p };
    v as f32
}

/// The largest r with r^dim <= entries.
fn lookup1_values(entries: u32, dim: u32) -> u32 {
    let fits = |r: u64| {
        let mut p = 1u64;
        for _ in 0..dim {
            p = p.saturating_mul(r);
            if p > entries as u64 {
                return false;
            }
        }
        true
    };
    let (mut lo, mut hi) = (0u64, entries as u64 + 1);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(mid) { lo = mid } else { hi = mid }
    }
    lo as u32
}

/// The most entries a codebook may have here, and the most numbers in its vectors.
const MOST_ENTRIES: u32 = 1 << 20;
const MOST_VALUES: usize = 1 << 22;

struct Book {
    dim: usize,
    /// Children of each node: > 0 a node, < 0 an entry (-1 - entry), 0 nothing.
    tree: Vec<[i32; 2]>,
    /// Only one entry is used: every codeword gives it.
    only: Option<u32>,
    values: Vec<f32>,
}

impl Book {
    fn read(r: &mut Bits) -> Option<Book> {
        if r.u(24)? != 0x56_4342 {
            return None;
        }
        let dim = r.u(16)?;
        let entries = r.u(24)?;
        if dim == 0 || entries == 0 || entries > MOST_ENTRIES {
            return None;
        }
        let mut lengths = vec![0u8; entries as usize];
        if r.bit()? {
            // Ordered.
            let mut current = 0u32;
            let mut len = r.u(5)? + 1;
            while current < entries {
                let n = r.u(ilog(entries - current))?;
                if len > 32 || current + n > entries {
                    return None;
                }
                lengths[current as usize..(current + n) as usize].fill(len as u8);
                current += n;
                len += 1;
            }
        } else {
            let sparse = r.bit()?;
            for l in lengths.iter_mut() {
                if !sparse || r.bit()? {
                    *l = r.u(5)? as u8 + 1;
                }
            }
        }
        let lookup = r.u(4)?;
        let mut values = Vec::new();
        match lookup {
            0 => {}
            1 | 2 => {
                let min = float32_unpack(r.u(32)?);
                let delta = float32_unpack(r.u(32)?);
                let bits = r.u(4)? + 1;
                let sequence = r.bit()?;
                let count = if lookup == 1 { lookup1_values(entries, dim) as usize } else { entries as usize * dim as usize };
                if count == 0 || count > MOST_VALUES || entries as usize * dim as usize > MOST_VALUES {
                    return None;
                }
                let mut mult = Vec::with_capacity(count);
                for _ in 0..count {
                    mult.push(r.u(bits)? as f32);
                }
                values = vec![0f32; entries as usize * dim as usize];
                for e in 0..entries as usize {
                    let mut last = 0f32;
                    let mut div = 1usize;
                    for i in 0..dim as usize {
                        let off = if lookup == 1 { (e / div) % count } else { e * dim as usize + i };
                        let v = mult[off] * delta + min + last;
                        values[e * dim as usize + i] = v;
                        if sequence {
                            last = v;
                        }
                        if lookup == 1 {
                            div = div.saturating_mul(count);
                        }
                    }
                }
            }
            _ => return None,
        }
        let used = lengths.iter().filter(|&&l| l > 0).count();
        let mut book = Book { dim: dim as usize, tree: vec![[0, 0]], only: None, values };
        if used == 1 {
            book.only = lengths.iter().position(|&l| l > 0).map(|e| e as u32);
            return Some(book);
        }
        // The codewords: each entry takes the lowest free codeword of its length (Vorbis I, 3.2.1).
        let mut free = [0u64; 33];
        let mut first = true;
        for (e, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let len = len as usize;
            let code;
            if first {
                first = false;
                code = 0u64;
                for (i, f) in free.iter_mut().enumerate().take(len + 1).skip(1) {
                    *f = 1u64 << (32 - i);
                }
            } else {
                let mut z = len;
                while z > 0 && free[z] == 0 {
                    z -= 1;
                }
                if z == 0 {
                    return None;
                }
                let res = free[z];
                free[z] = 0;
                for (y, f) in free.iter_mut().enumerate().take(len + 1).skip(z + 1).rev() {
                    *f = res + (1u64 << (32 - y));
                }
                code = res;
            }
            // Put it in the tree, most significant bit first.
            let mut node = 0usize;
            for i in 0..len {
                let bit = (code >> (31 - i) & 1) as usize;
                if i + 1 == len {
                    if book.tree[node][bit] != 0 {
                        return None;
                    }
                    book.tree[node][bit] = -1 - e as i32;
                } else {
                    let next = book.tree[node][bit];
                    if next < 0 {
                        return None;
                    }
                    if next == 0 {
                        book.tree.push([0, 0]);
                        let id = book.tree.len() as i32 - 1;
                        book.tree[node][bit] = id;
                        node = id as usize;
                    } else {
                        node = next as usize;
                    }
                }
            }
        }
        Some(book)
    }
    fn scalar(&self, r: &mut Bits) -> Option<u32> {
        if let Some(e) = self.only {
            r.u(1)?;
            return Some(e);
        }
        let mut node = 0usize;
        loop {
            let next = self.tree[node][r.u(1)? as usize];
            if next < 0 {
                return Some((-1 - next) as u32);
            }
            if next == 0 {
                return None;
            }
            node = next as usize;
        }
    }
    fn vector(&self, r: &mut Bits) -> Option<&[f32]> {
        let e = self.scalar(r)? as usize;
        self.values.get(e * self.dim..(e + 1) * self.dim)
    }
}

struct Class {
    dim: usize,
    subclasses: u32,
    master: usize,
    books: [i32; 8],
}

struct Floor {
    partitions: Vec<usize>,
    classes: Vec<Class>,
    multiplier: i32,
    xs: Vec<i32>,
    /// Indices of `xs` in increasing order, and the two neighbours of each point (from 2 on).
    order: Vec<usize>,
    near: Vec<(usize, usize)>,
}

impl Floor {
    fn read(r: &mut Bits, books: &[Book]) -> Option<Floor> {
        let n = r.u(5)? as usize;
        let mut partitions = Vec::with_capacity(n);
        for _ in 0..n {
            partitions.push(r.u(4)? as usize);
        }
        let most = partitions.iter().copied().max().map_or(0, |m| m + 1);
        let mut classes = Vec::with_capacity(most);
        for _ in 0..most {
            let dim = r.u(3)? as usize + 1;
            let subclasses = r.u(2)?;
            let master = if subclasses > 0 { r.u(8)? as usize } else { 0 };
            if subclasses > 0 && master >= books.len() {
                return None;
            }
            let mut b = [-1i32; 8];
            for x in b.iter_mut().take(1 << subclasses) {
                *x = r.u(8)? as i32 - 1;
                if *x >= books.len() as i32 {
                    return None;
                }
            }
            classes.push(Class { dim, subclasses, master, books: b });
        }
        let multiplier = r.u(2)? as i32 + 1;
        let bits = r.u(4)?;
        let mut xs = vec![0, 1i32 << bits];
        for &c in &partitions {
            for _ in 0..classes[c].dim {
                xs.push(r.u(bits)? as i32);
            }
        }
        if xs.len() > 65 {
            return None;
        }
        let mut order: Vec<usize> = (0..xs.len()).collect();
        order.sort_by_key(|&i| xs[i]);
        if order.windows(2).any(|w| xs[w[0]] == xs[w[1]]) {
            return None;
        }
        let mut near = vec![(0, 0); xs.len()];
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
            near[i] = (lo, hi);
        }
        Some(Floor { partitions, classes, multiplier, xs, order, near })
    }

    /// The floor's points of one channel; `None` = the channel is silent in this block.
    fn decode(&self, r: &mut Bits, books: &[Book]) -> Option<Vec<i32>> {
        if !r.bit()? {
            return None;
        }
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let b = ilog(range - 1);
        let mut y = Vec::with_capacity(self.xs.len());
        y.push(r.u(b)? as i32);
        y.push(r.u(b)? as i32);
        for &c in &self.partitions {
            let class = &self.classes[c];
            let bits = class.subclasses;
            let mut cval = if bits > 0 { books[class.master].scalar(r)? } else { 0 };
            for _ in 0..class.dim {
                let book = class.books[(cval & ((1 << bits) - 1)) as usize];
                cval >>= bits;
                y.push(if book >= 0 { books[book as usize].scalar(r)? as i32 } else { 0 });
            }
        }
        Some(y)
    }

    /// The curve of one channel over `n` numbers (Vorbis I, 7.2.4).
    fn curve(&self, y: &[i32], out: &mut [f32]) {
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let k = self.xs.len();
        let mut fin = vec![0i32; k];
        let mut used = vec![false; k];
        fin[0] = y[0];
        fin[1] = y[1];
        used[0] = true;
        used[1] = true;
        for i in 2..k {
            let (lo, hi) = self.near[i];
            let predicted = point(self.xs[lo], fin[lo], self.xs[hi], fin[hi], self.xs[i]);
            let v = y[i];
            let high = range - predicted;
            let low = predicted;
            let room = high.min(low) * 2;
            if v != 0 {
                used[lo] = true;
                used[hi] = true;
                used[i] = true;
                fin[i] = if v >= room {
                    if high > low { v - low + predicted } else { predicted - v + high - 1 }
                } else if v & 1 == 1 {
                    predicted - (v + 1) / 2
                } else {
                    predicted + v / 2
                };
            } else {
                fin[i] = predicted;
            }
        }
        let n = out.len() as i32;
        let mut line = vec![0i32; out.len()];
        let (mut lx, mut ly, mut hx, mut hy) = (0, fin[self.order[0]] * self.multiplier, 0, 0);
        for &i in &self.order[1..] {
            if used[i] {
                hy = fin[i] * self.multiplier;
                hx = self.xs[i];
                draw(lx, ly, hx, hy, &mut line);
                lx = hx;
                ly = hy;
            }
        }
        if hx < n {
            draw(hx, hy, n, hy, &mut line);
        }
        for (o, &v) in out.iter_mut().zip(&line) {
            *o *= DB[v.clamp(0, 255) as usize];
        }
    }
}

fn point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let adx = x1 - x0;
    if adx == 0 {
        return y0;
    }
    let off = dy.abs() * (x - x0) / adx;
    if dy < 0 { y0 - off } else { y0 + off }
}

fn draw(x0: i32, y0: i32, x1: i32, y1: i32, v: &mut [i32]) {
    let dy = y1 - y0;
    let adx = x1 - x0;
    if adx <= 0 {
        return;
    }
    let base = dy / adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = dy.abs() - base.abs() * adx;
    let (mut y, mut err) = (y0, 0);
    if let Some(p) = v.get_mut(x0 as usize) {
        *p = y;
    }
    for x in x0 + 1..x1 {
        err += ady;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        match v.get_mut(x as usize) {
            Some(p) => *p = y,
            None => break,
        }
    }
}

/// The floor's steps of 140/256 dB (Vorbis I, 10.1): 10^((i - 255) * 140 / 256 / 20), made once.
static DB: [f32; 256] = db_table();
const fn db_table() -> [f32; 256] {
    // 10^(-140 / 256 / 20)
    const STEP: f64 = 0.938_979_801_047_696_1;
    let mut t = [0f32; 256];
    let mut v = 1.0f64;
    let mut i = 255usize;
    loop {
        t[i] = v as f32;
        if i == 0 {
            break;
        }
        v *= STEP;
        i -= 1;
    }
    t
}

struct Residue {
    kind: u32,
    begin: usize,
    end: usize,
    size: usize,
    classifications: usize,
    classbook: usize,
    books: Vec<[i32; 8]>,
}

impl Residue {
    fn read(r: &mut Bits, kind: u32, books: &[Book]) -> Option<Residue> {
        let begin = r.u(24)? as usize;
        let end = r.u(24)? as usize;
        let size = r.u(24)? as usize + 1;
        let classifications = r.u(6)? as usize + 1;
        let classbook = r.u(8)? as usize;
        if classbook >= books.len() || books[classbook].dim == 0 {
            return None;
        }
        let mut cascade = Vec::with_capacity(classifications);
        for _ in 0..classifications {
            let low = r.u(3)?;
            let high = if r.bit()? { r.u(5)? } else { 0 };
            cascade.push(high << 3 | low);
        }
        let mut list = Vec::with_capacity(classifications);
        for c in cascade {
            let mut b = [-1i32; 8];
            for (j, x) in b.iter_mut().enumerate() {
                if c >> j & 1 != 0 {
                    *x = r.u(8)? as i32;
                    if *x as usize >= books.len() || books[*x as usize].values.is_empty() {
                        return None;
                    }
                }
            }
            list.push(b);
        }
        Some(Residue { kind, begin, end, size, classifications, classbook, books: list })
    }

    /// Adds the residue of the channels into `v` (each `n` long); `skip` = channels not to decode.
    fn decode(&self, r: &mut Bits, books: &[Book], v: &mut [Vec<f32>], skip: &[bool], n: usize) {
        if self.kind == 2 {
            if skip.iter().all(|&s| s) {
                return;
            }
            let ch = v.len();
            let mut one = vec![vec![0f32; n * ch]];
            self.part(r, books, &mut one, &[false], n * ch);
            for (i, x) in one[0].iter().enumerate() {
                v[i % ch][i / ch] += x;
            }
        } else {
            self.part(r, books, v, skip, n);
        }
    }

    fn part(&self, r: &mut Bits, books: &[Book], v: &mut [Vec<f32>], skip: &[bool], n: usize) {
        let begin = self.begin.min(n);
        let end = self.end.min(n);
        if end <= begin {
            return;
        }
        let parts = (end - begin) / self.size;
        let classbook = &books[self.classbook];
        let per = classbook.dim;
        let mut classes = vec![vec![0usize; parts + per]; v.len()];
        let _ = (|| -> Option<()> {
            for pass in 0..8 {
                let mut count = 0;
                while count < parts {
                    if pass == 0 {
                        for (j, c) in classes.iter_mut().enumerate() {
                            if skip[j] {
                                continue;
                            }
                            let mut temp = classbook.scalar(r)? as usize;
                            for i in (0..per).rev() {
                                c[i + count] = temp % self.classifications;
                                temp /= self.classifications;
                            }
                        }
                    }
                    let mut i = 0;
                    while i < per && count < parts {
                        for (j, out) in v.iter_mut().enumerate() {
                            if skip[j] {
                                continue;
                            }
                            let book = self.books[classes[j][count]][pass];
                            if book < 0 {
                                continue;
                            }
                            let book = &books[book as usize];
                            let at = begin + count * self.size;
                            if self.kind == 0 {
                                let step = self.size / book.dim;
                                for k in 0..step {
                                    let vec = book.vector(r)?;
                                    for (d, x) in vec.iter().enumerate() {
                                        if let Some(o) = out.get_mut(at + k + d * step) {
                                            *o += x;
                                        }
                                    }
                                }
                            } else {
                                let mut k = 0;
                                while k < self.size {
                                    let vec = book.vector(r)?;
                                    for x in vec {
                                        if k < self.size {
                                            if let Some(o) = out.get_mut(at + k) {
                                                *o += x;
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                            }
                        }
                        i += 1;
                        count += 1;
                    }
                }
            }
            Some(())
        })();
    }
}

struct Mapping {
    coupling: Vec<(usize, usize)>,
    mux: Vec<usize>,
    floors: Vec<usize>,
    residues: Vec<usize>,
}

struct Mode {
    long: bool,
    mapping: usize,
}

/// A complex FFT of a power-of-two size, forward (e^-2pi i jk / n).
struct Fft {
    n: usize,
    turn: Vec<(f64, f64)>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        let turn = (0..n / 2).map(|k| {
            let (s, c) = sin_cos(-2.0 * PI * k as f64 / n as f64);
            (c, s)
        });
        Fft { n, turn: turn.collect() }
    }
    fn run(&self, re: &mut [f64], im: &mut [f64]) {
        let n = self.n;
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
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
        let mut len = 2;
        while len <= n {
            let stride = n / len;
            for s in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, si) = self.turn[k * stride];
                    let (a, b) = (s + k, s + k + len / 2);
                    let (xr, xi) = (re[b] * c - im[b] * si, re[b] * si + im[b] * c);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len <<= 1;
        }
    }
}

/// The inverse MDCT of one block size: `n` numbers out of `n / 2`.
pub struct Imdct {
    n: usize,
    fft: Fft,
    pre: Vec<(f64, f64)>,
    post: Vec<(f64, f64)>,
}

impl Imdct {
    pub fn new(n: usize) -> Imdct {
        let m = n / 2;
        let h = m / 2;
        let pre = (0..h).map(|k| {
            let (s, c) = sin_cos(-PI * (k as f64 + 0.25) / m as f64);
            (c, s)
        });
        let post = (0..h).map(|k| {
            let (s, c) = sin_cos(-PI * k as f64 / m as f64);
            (c, s)
        });
        Imdct { n, fft: Fft::new(h.max(1)), pre: pre.collect(), post: post.collect() }
    }
    /// x[i] = sum over k of X[k] cos(2 pi / n (i + 1/2 + n/4) (k + 1/2)).
    pub fn run(&self, x: &[f32], out: &mut [f32]) {
        let (n, m) = (self.n, self.n / 2);
        let h = m / 2;
        let mut re = vec![0f64; h];
        let mut im = vec![0f64; h];
        for k in 0..h {
            let (a, b) = (x[2 * k] as f64, x[m - 1 - 2 * k] as f64);
            let (c, s) = self.pre[k];
            re[k] = a * c - b * s;
            im[k] = a * s + b * c;
        }
        self.fft.run(&mut re, &mut im);
        let mut y = vec![0f64; m];
        for j in 0..h {
            let (c, s) = self.post[j];
            let (wr, wi) = (re[j] * c - im[j] * s, re[j] * s + im[j] * c);
            y[2 * j] = wr;
            y[m - 1 - 2 * j] = -wi;
        }
        for (i, o) in out.iter_mut().enumerate().take(n) {
            let t = i + m / 2;
            *o = if t < m {
                y[t]
            } else if t < 2 * m {
                -y[2 * m - 1 - t]
            } else {
                -y[t - 2 * m]
            } as f32;
        }
    }
}

/// A Vorbis stream being decoded.
pub struct Decoder {
    pub channels: usize,
    pub rate: u32,
    sizes: [usize; 2],
    books: Vec<Book>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
    imdct: [Imdct; 2],
    /// The windows' slopes for each half size: (size, slope rising over that size).
    slopes: Vec<(usize, Vec<f32>)>,
    /// The last block, windowed, and its size.
    prev: Option<(Vec<Vec<f32>>, usize)>,
}

fn slope(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let s = sin_cos((i as f64 + 0.5) / n as f64 * PI / 2.0).0;
            sin_cos(PI / 2.0 * s * s).0 as f32
        })
        .collect()
}

impl Decoder {
    /// From the three header packets (identification, comment, setup).
    pub fn new(id: &[u8], setup: &[u8]) -> Option<Decoder> {
        if id.get(..7)? != b"\x01vorbis" || setup.get(..7)? != b"\x05vorbis" {
            return None;
        }
        let mut r = Bits { b: &id[7..], at: 0 };
        if r.u(32)? != 0 {
            return None;
        }
        let channels = r.u(8)? as usize;
        let rate = r.u(32)?;
        r.u(32)?;
        r.u(32)?;
        r.u(32)?;
        let s0 = 1usize << r.u(4)?;
        let s1 = 1usize << r.u(4)?;
        if channels == 0 || rate == 0 || !(64..=8192).contains(&s0) || !(64..=8192).contains(&s1) || s0 > s1 || !r.bit()? {
            return None;
        }
        let mut r = Bits { b: &setup[7..], at: 0 };
        let mut books = Vec::new();
        for _ in 0..r.u(8)? + 1 {
            books.push(Book::read(&mut r)?);
        }
        for _ in 0..r.u(6)? + 1 {
            if r.u(16)? != 0 {
                return None;
            }
        }
        let mut floors = Vec::new();
        for _ in 0..r.u(6)? + 1 {
            if r.u(16)? != 1 {
                return None;
            }
            floors.push(Floor::read(&mut r, &books)?);
        }
        let mut residues = Vec::new();
        for _ in 0..r.u(6)? + 1 {
            let kind = r.u(16)?;
            if kind > 2 {
                return None;
            }
            residues.push(Residue::read(&mut r, kind, &books)?);
        }
        let mut mappings = Vec::new();
        for _ in 0..r.u(6)? + 1 {
            if r.u(16)? != 0 {
                return None;
            }
            let submaps = if r.bit()? { r.u(4)? as usize + 1 } else { 1 };
            let mut coupling = Vec::new();
            if r.bit()? {
                let bits = ilog(channels as u32 - 1);
                for _ in 0..r.u(8)? + 1 {
                    let (m, a) = (r.u(bits)? as usize, r.u(bits)? as usize);
                    if m == a || m >= channels || a >= channels {
                        return None;
                    }
                    coupling.push((m, a));
                }
            }
            if r.u(2)? != 0 {
                return None;
            }
            let mut mux = vec![0usize; channels];
            if submaps > 1 {
                for x in mux.iter_mut() {
                    *x = r.u(4)? as usize;
                    if *x >= submaps {
                        return None;
                    }
                }
            }
            let (mut fl, mut re) = (Vec::new(), Vec::new());
            for _ in 0..submaps {
                r.u(8)?;
                let (f, s) = (r.u(8)? as usize, r.u(8)? as usize);
                if f >= floors.len() || s >= residues.len() {
                    return None;
                }
                fl.push(f);
                re.push(s);
            }
            mappings.push(Mapping { coupling, mux, floors: fl, residues: re });
        }
        let mut modes = Vec::new();
        for _ in 0..r.u(6)? + 1 {
            let long = r.bit()?;
            if r.u(16)? != 0 || r.u(16)? != 0 {
                return None;
            }
            let mapping = r.u(8)? as usize;
            if mapping >= mappings.len() {
                return None;
            }
            modes.push(Mode { long, mapping });
        }
        if !r.bit()? {
            return None;
        }
        let slopes = [s0 / 2, s1 / 2].iter().map(|&h| (h, slope(h))).collect();
        Some(Decoder {
            channels,
            rate,
            sizes: [s0, s1],
            books,
            floors,
            residues,
            mappings,
            modes,
            imdct: [Imdct::new(s0), Imdct::new(s1)],
            slopes,
            prev: None,
        })
    }

    fn slope(&self, half: usize) -> &[f32] {
        self.slopes.iter().find(|s| s.0 == half).map_or(&[], |s| &s.1)
    }

    /// One audio packet: the samples it finishes, appended to `out`. `false` = not an audio packet (left out).
    pub fn packet(&mut self, p: &[u8], out: &mut [Vec<f32>]) -> bool {
        let mut r = Bits { b: p, at: 0 };
        if r.bit() != Some(false) {
            return false;
        }
        let Some(mode) = r.u(ilog(self.modes.len() as u32 - 1)) else { return false };
        let Some(mode) = self.modes.get(mode as usize) else { return false };
        let n = self.sizes[mode.long as usize];
        let (prev_long, next_long) = if mode.long {
            match (r.bit(), r.bit()) {
                (Some(a), Some(b)) => (a, b),
                _ => return false,
            }
        } else {
            (false, false)
        };
        let map = &self.mappings[mode.mapping];
        let half = n / 2;
        let ch = self.channels;
        // Floors.
        let mut points: Vec<Option<Vec<i32>>> = Vec::with_capacity(ch);
        for c in 0..ch {
            let floor = &self.floors[map.floors[map.mux[c]]];
            points.push(floor.decode(&mut r, &self.books));
        }
        let mut skip: Vec<bool> = points.iter().map(|p| p.is_none()).collect();
        for &(m, a) in &map.coupling {
            if !skip[m] || !skip[a] {
                skip[m] = false;
                skip[a] = false;
            }
        }
        // Residues.
        let mut spectrum = vec![vec![0f32; half]; ch];
        for (s, &res) in map.residues.iter().enumerate() {
            let chans: Vec<usize> = (0..ch).filter(|&c| map.mux[c] == s).collect();
            let mut v: Vec<Vec<f32>> = chans.iter().map(|_| vec![0f32; half]).collect();
            let sk: Vec<bool> = chans.iter().map(|&c| skip[c]).collect();
            self.residues[res].decode(&mut r, &self.books, &mut v, &sk, half);
            for (k, &c) in chans.iter().enumerate() {
                spectrum[c] = core::mem::take(&mut v[k]);
            }
        }
        for &(m, a) in map.coupling.iter().rev() {
            for i in 0..half {
                let (x, y) = (spectrum[m][i], spectrum[a][i]);
                let (nm, na) = if x > 0.0 {
                    if y > 0.0 { (x, x - y) } else { (x + y, x) }
                } else if y > 0.0 {
                    (x, x + y)
                } else {
                    (x - y, x)
                };
                spectrum[m][i] = nm;
                spectrum[a][i] = na;
            }
        }
        // Floor curves, the inverse MDCT and the window.
        let short = self.sizes[0];
        let (ls, le, rs, re) = if mode.long {
            let (ls, le) = if prev_long { (0, half) } else { (n / 4 - short / 4, n / 4 + short / 4) };
            let (rs, re) = if next_long { (half, n) } else { (n * 3 / 4 - short / 4, n * 3 / 4 + short / 4) };
            (ls, le, rs, re)
        } else {
            (0, half, half, n)
        };
        let mut block = vec![vec![0f32; n]; ch];
        for c in 0..ch {
            match &points[c] {
                Some(y) => self.floors[map.floors[map.mux[c]]].curve(y, &mut spectrum[c]),
                None => spectrum[c].iter_mut().for_each(|x| *x = 0.0),
            }
            self.imdct[mode.long as usize].run(&spectrum[c], &mut block[c]);
            let (up, down) = (self.slope(le - ls), self.slope(re - rs));
            let b = &mut block[c];
            b[..ls].iter_mut().for_each(|x| *x = 0.0);
            for (x, w) in b[ls..le].iter_mut().zip(up) {
                *x *= w;
            }
            for (x, w) in b[rs..re].iter_mut().zip(down.iter().rev()) {
                *x *= w;
            }
            b[re..].iter_mut().for_each(|x| *x = 0.0);
        }
        // Overlap with the block before: from its middle to the middle of this one.
        if let Some((prev, pn)) = self.prev.take() {
            let len = pn / 4 + n / 4;
            for c in 0..ch {
                let o = &mut out[c];
                for j in 0..len {
                    let a = prev[c].get(pn / 2 + j).copied().unwrap_or(0.0);
                    let k = j as isize - (pn / 4) as isize + (n / 4) as isize;
                    let b = if k >= 0 { block[c].get(k as usize).copied().unwrap_or(0.0) } else { 0.0 };
                    o.push(a + b);
                }
            }
        }
        self.prev = Some((block, n));
        true
    }
}

pub fn is_vorbis(b: &[u8]) -> bool {
    ogg::is_ogg(b) && ogg::stream(b, |p| p.starts_with(b"\x01vorbis"), 64).is_some()
}

/// For each channel in WAVE order (front left, front right, centre, low frequencies, back, side), the channel of the
/// Vorbis stream it is (Vorbis I, 4.3.9).
pub fn wave_order(n: usize) -> &'static [usize] {
    match n {
        3 => &[0, 2, 1],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 5, 3, 4],
        7 => &[0, 2, 1, 6, 5, 3, 4],
        8 => &[0, 2, 1, 7, 5, 6, 3, 4],
        _ => &[],
    }
}

/// A whole Ogg Vorbis file; the channels in WAVE order, as in a WAV or FLAC file.
pub fn decode(b: &[u8], limit: Limit) -> Option<Sound> {
    let packets = ogg::stream(b, |p| p.starts_with(b"\x01vorbis"), usize::MAX)?;
    let mut d = Decoder::new(&packets.first()?.data, &packets.get(2)?.data)?;
    let mut out = vec![Vec::new(); d.channels];
    let most = limit.samples / d.channels;
    // Granule positions (Vorbis I, A.2): the first page that ends a packet says where its last sample is, so a
    // stream that does not start at zero has its first samples left out; the last page says where the stream ends.
    let (mut base, mut last) = (None::<i64>, None::<i64>);
    for p in &packets[3..] {
        d.packet(&p.data, &mut out);
        if let Some(g) = p.granule.filter(|&g| g >= 0) {
            if base.is_none() && !p.last {
                let made = out[0].len() as i64;
                if g < made {
                    let cut = (made - g) as usize;
                    out.iter_mut().for_each(|c| {
                        c.drain(..cut);
                    });
                    base = Some(0);
                } else {
                    base = Some(g - made);
                }
            }
            last = Some(g);
        }
        if out[0].len() > most {
            break;
        }
    }
    let base = base.unwrap_or(0);
    let keep = last.map_or(out[0].len(), |g| (g.saturating_sub(base).max(0) as u64).min(out[0].len() as u64) as usize).min(most);
    out.iter_mut().for_each(|c| c.truncate(keep));
    let order = wave_order(out.len());
    if !order.is_empty() {
        let mut old: Vec<Option<Vec<f32>>> = out.into_iter().map(Some).collect();
        out = order.iter().map(|&k| old[k].take().unwrap_or_default()).collect();
    }
    Some(Sound { rate: d.rate, samples: Samples::Float(out) })
}
