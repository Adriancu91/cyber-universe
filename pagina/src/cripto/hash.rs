//! SHA-1 and SHA-2 (FIPS 180-4), HMAC (RFC 2104), HKDF (RFC 5869), PBKDF2 (RFC 8018).

use alloc::vec::Vec;

/// The constants of SHA-2 are the fractional parts of cube roots (K) and square roots (H) of primes; they are
/// computed while compiling, not copied.
const fn primes() -> [u64; 80] {
    let mut p = [0u64; 80];
    let (mut n, mut c) = (0, 2);
    while n < 80 {
        let (mut i, mut ok) = (0, true);
        while i < n {
            if c % p[i] == 0 {
                ok = false;
                break;
            }
            i += 1;
        }
        if ok {
            p[n] = c;
            n += 1;
        }
        c += 1;
    }
    p
}

/// Is (t / 2^64)^k <= x? Long multiplication on 32-bit digits.
const fn pow_le(t: u128, k: usize, x: u64) -> bool {
    let a = [t as u32 as u64, (t >> 32) as u32 as u64, (t >> 64) as u32 as u64];
    let mut acc = [0u64; 9];
    acc[0] = 1;
    let mut r = 0;
    while r < k {
        let mut out = [0u64; 9];
        let mut i = 0;
        while i < 6 {
            let (mut carry, mut j) = (0u64, 0);
            while j < 3 {
                let v = acc[i] * a[j] + out[i + j] + carry;
                out[i + j] = v & 0xffff_ffff;
                carry = v >> 32;
                j += 1;
            }
            out[i + 3] += carry;
            i += 1;
        }
        acc = out;
        r += 1;
    }
    let mut i = 9;
    while i > 0 {
        i -= 1;
        let q = if i == 2 * k { x } else { 0 };
        if acc[i] != q {
            return acc[i] < q;
        }
    }
    true
}

/// The first 64 bits after the point of the `k`-th root (2 or 3) of `x`.
const fn root_bits(x: u64, k: usize) -> u64 {
    // The largest r (64 bits after the point) with r^k <= x, bit by bit.
    let (mut r, mut bit) = (0u128, 70);
    while bit > 0 {
        bit -= 1;
        let t = r | 1 << bit;
        if pow_le(t, k, x) {
            r = t;
        }
    }
    r as u64
}

#[allow(long_running_const_eval)]
const fn roots<const N: usize>(k: usize) -> [u64; N] {
    let p = primes();
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = root_bits(p[i], k);
        i += 1;
    }
    out
}
const fn upper<const N: usize>(a: &[u64; N]) -> [u32; 64] {
    let mut out = [0; 64];
    let mut i = 0;
    while i < 64 {
        out[i] = (a[i] >> 32) as u32;
        i += 1;
    }
    out
}

#[allow(long_running_const_eval)]
static K64: [u64; 80] = roots(3);
#[allow(long_running_const_eval)]
static K32: [u32; 64] = upper(&roots::<80>(3));
/// Of the first 16 primes: SHA-256 and SHA-512 start from the first 8, SHA-384 from the others.
#[allow(long_running_const_eval)]
static H: [u64; 16] = roots(2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}
impl Kind {
    /// By the number of bits of the result.
    pub fn of(bits: u32) -> Option<Kind> {
        Some(match bits {
            160 => Kind::Sha1,
            256 => Kind::Sha256,
            384 => Kind::Sha384,
            512 => Kind::Sha512,
            _ => return None,
        })
    }
    /// Bytes of the result.
    pub fn size(self) -> usize {
        match self {
            Kind::Sha1 => 20,
            Kind::Sha256 => 32,
            Kind::Sha384 => 48,
            Kind::Sha512 => 64,
        }
    }
    /// Bytes of a block.
    pub fn block(self) -> usize {
        if matches!(self, Kind::Sha1 | Kind::Sha256) { 64 } else { 128 }
    }
}

/// The state of a digest between blocks.
#[derive(Clone)]
pub struct Sha {
    kind: Kind,
    h: [u64; 8],
    rest: [u8; 128],
    have: usize,
    total: u128,
}
impl Sha {
    pub fn new(kind: Kind) -> Sha {
        let mut h = [0u64; 8];
        match kind {
            Kind::Sha1 => h[..5].copy_from_slice(&[0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0]),
            Kind::Sha256 => (0..8).for_each(|i| h[i] = H[i] >> 32),
            Kind::Sha384 => h.copy_from_slice(&H[8..]),
            Kind::Sha512 => h.copy_from_slice(&H[..8]),
        }
        Sha { kind, h, rest: [0; 128], have: 0, total: 0 }
    }
    pub fn add(&mut self, mut data: &[u8]) -> &mut Sha {
        let size = self.kind.block();
        self.total += data.len() as u128;
        if self.have > 0 {
            let n = data.len().min(size - self.have);
            self.rest[self.have..self.have + n].copy_from_slice(&data[..n]);
            self.have += n;
            data = &data[n..];
            if self.have < size {
                return self;
            }
            let b = self.rest;
            self.block(&b[..size]);
            self.have = 0;
        }
        let mut whole = data.chunks_exact(size);
        for b in &mut whole {
            self.block(b);
        }
        let r = whole.remainder();
        self.rest[..r.len()].copy_from_slice(r);
        self.have = r.len();
        self
    }
    /// The result, in the first `kind.size()` bytes.
    pub fn end(mut self) -> [u8; 64] {
        let (size, bits) = (self.kind.block(), self.total * 8);
        let tail = size / 8;
        self.rest[self.have] = 0x80;
        self.rest[self.have + 1..].fill(0);
        if self.have + 1 + tail > size {
            let b = self.rest;
            self.block(&b[..size]);
            self.rest.fill(0);
        }
        self.rest[size - tail..size].copy_from_slice(&bits.to_be_bytes()[16 - tail..]);
        let b = self.rest;
        self.block(&b[..size]);
        let mut out = [0; 64];
        if size == 64 {
            out.chunks_mut(4).zip(self.h).for_each(|(o, h)| o.copy_from_slice(&(h as u32).to_be_bytes()));
        } else {
            out.chunks_mut(8).zip(self.h).for_each(|(o, h)| o.copy_from_slice(&h.to_be_bytes()));
        }
        out
    }
    fn block(&mut self, b: &[u8]) {
        match self.kind {
            Kind::Sha1 => block1(&mut self.h, b),
            Kind::Sha256 => block256(&mut self.h, b),
            _ => block512(&mut self.h, b),
        }
    }
}

fn block1(h: &mut [u64; 8], b: &[u8]) {
    let mut w = [0u32; 80];
    w.iter_mut().zip(b.chunks_exact(4)).for_each(|(w, b)| *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = [0, 1, 2, 3, 4].map(|i| h[i] as u32);
    for (i, w) in w.iter().enumerate() {
        let (f, k) = match i / 20 {
            0 => ((b & c) | (!b & d), 0x5a82_7999),
            1 => (b ^ c ^ d, 0x6ed9_eba1),
            2 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdcu32),
            _ => (b ^ c ^ d, 0xca62_c1d6),
        };
        let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
    }
    for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
        *h = (*h as u32).wrapping_add(v) as u64;
    }
}

macro_rules! sha2_block {
    ($name:ident, $t:ty, $bytes:literal, $rounds:literal, $k:ident, $s0:expr, $s1:expr, $b0:expr, $b1:expr) => {
        fn $name(h: &mut [u64; 8], b: &[u8]) {
            const S0: [u32; 3] = $s0;
            const S1: [u32; 3] = $s1;
            const B0: [u32; 3] = $b0;
            const B1: [u32; 3] = $b1;
            let mut w = [0 as $t; 16];
            w.iter_mut().zip(b.chunks_exact($bytes)).for_each(|(w, b)| *w = b.iter().fold(0, |a, x| a << 8 | *x as $t));
            let mut v = h.map(|x| x as $t);
            for i in 0..$rounds {
                if i >= 16 {
                    let (x, y) = (w[(i + 1) & 15], w[(i + 14) & 15]);
                    let p = x.rotate_right(S0[0]) ^ x.rotate_right(S0[1]) ^ (x >> S0[2]);
                    let q = y.rotate_right(S1[0]) ^ y.rotate_right(S1[1]) ^ (y >> S1[2]);
                    w[i & 15] = w[i & 15].wrapping_add(p).wrapping_add(w[(i + 9) & 15]).wrapping_add(q);
                }
                let [a, b, c, d, e, f, g, h] = v;
                let t1 = h
                    .wrapping_add(e.rotate_right(B1[0]) ^ e.rotate_right(B1[1]) ^ e.rotate_right(B1[2]))
                    .wrapping_add((e & f) ^ (!e & g))
                    .wrapping_add($k[i])
                    .wrapping_add(w[i & 15]);
                let t2 = (a.rotate_right(B0[0]) ^ a.rotate_right(B0[1]) ^ a.rotate_right(B0[2])).wrapping_add((a & b) ^ (a & c) ^ (b & c));
                v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
            }
            for (h, v) in h.iter_mut().zip(v) {
                *h = (*h as $t).wrapping_add(v) as u64;
            }
        }
    };
}
sha2_block!(block256, u32, 4, 64, K32, [7, 18, 3], [17, 19, 10], [2, 13, 22], [6, 11, 25]);
sha2_block!(block512, u64, 8, 80, K64, [1, 8, 7], [19, 61, 6], [28, 34, 39], [14, 18, 41]);

/// The digest of the parts, one after another.
pub fn digest(kind: Kind, parts: &[&[u8]]) -> Vec<u8> {
    let mut s = Sha::new(kind);
    for p in parts {
        s.add(p);
    }
    s.end()[..kind.size()].to_vec()
}

/// HMAC with its key already taken in.
#[derive(Clone)]
pub struct Hmac {
    inner: Sha,
    outer: Sha,
}
impl Hmac {
    pub fn new(kind: Kind, key: &[u8]) -> Hmac {
        let size = kind.block();
        let mut k = [0u8; 128];
        if key.len() > size {
            k[..kind.size()].copy_from_slice(&digest(kind, &[key]));
        } else {
            k[..key.len()].copy_from_slice(key);
        }
        let (mut inner, mut outer) = (Sha::new(kind), Sha::new(kind));
        inner.add(&k.map(|x| x ^ 0x36)[..size]);
        outer.add(&k.map(|x| x ^ 0x5c)[..size]);
        Hmac { inner, outer }
    }
    pub fn sum(&self, parts: &[&[u8]]) -> [u8; 64] {
        let (mut i, mut o, n) = (self.inner.clone(), self.outer.clone(), self.inner.kind.size());
        for p in parts {
            i.add(p);
        }
        o.add(&i.end()[..n]);
        o.end()
    }
}
pub fn hmac(kind: Kind, key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    Hmac::new(kind, key).sum(parts)[..kind.size()].to_vec()
}

/// `None` = more than 255 blocks were asked for.
pub fn hkdf(kind: Kind, secret: &[u8], salt: &[u8], info: &[u8], len: usize) -> Option<Vec<u8>> {
    let n = kind.size();
    if len > 255 * n {
        return None;
    }
    let prk = Hmac::new(kind, &hmac(kind, salt, &[secret]));
    let (mut out, mut last): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    for i in 1..=len.div_ceil(n) {
        last = prk.sum(&[&last, info, &[i as u8]])[..n].to_vec();
        out.extend(&last);
    }
    out.truncate(len);
    Some(out)
}

pub fn pbkdf2(kind: Kind, password: &[u8], salt: &[u8], times: u32, len: usize) -> Vec<u8> {
    let (n, p) = (kind.size(), Hmac::new(kind, password));
    let mut out = Vec::new();
    for i in 1..=len.div_ceil(n) as u32 {
        let mut u = p.sum(&[salt, &i.to_be_bytes()]);
        let mut t = u;
        for _ in 1..times {
            u = p.sum(&[&u[..n]]);
            t.iter_mut().zip(u).for_each(|(t, u)| *t ^= u);
        }
        out.extend(&t[..n]);
    }
    out.truncate(len);
    out
}
