//! AES (FIPS 197) and its modes: CBC, CTR (SP 800-38A), GCM (SP 800-38D), key wrap (RFC 3394).
//!
//! No tables: the S-box is computed (the inverse in GF(2^8), then the affine step) on the 16 bytes of a block at once,
//! in one `u128`. So the time does not depend on the key or on the data.

use alloc::vec::Vec;

const ONES: u128 = 0x0101_0101_0101_0101_0101_0101_0101_0101;

/// Every byte times x, modulo x^8 + x^4 + x^3 + x + 1.
#[inline(always)]
fn twice(a: u128) -> u128 {
    ((a & (ONES * 0x7f)) << 1) ^ (((a >> 7) & ONES) * 0x1b)
}

/// Byte by byte products.
#[inline(always)]
fn product(mut a: u128, b: u128) -> u128 {
    let mut out = 0;
    for i in 0..8 {
        out ^= a & (((b >> i) & ONES) * 0xff);
        a = twice(a);
    }
    out
}

/// The square of every byte: bit i goes to bit 2 i, reduced.
#[inline(always)]
fn square(a: u128) -> u128 {
    let bit = |i: u32| (a >> i) & ONES;
    bit(0) ^ (bit(1) << 2) ^ (bit(2) << 4) ^ (bit(3) << 6) ^ (bit(4) * 0x1b) ^ (bit(5) * 0x6c) ^ (bit(6) * 0xab) ^ (bit(7) * 0x9a)
}

/// a^254: the inverse of every byte (0 stays 0).
#[inline(always)]
fn inverse(a: u128) -> u128 {
    let a2 = square(a);
    let a3 = product(a2, a);
    let a12 = square(square(a3));
    let a15 = product(a12, a3);
    let a14 = product(a12, a2);
    let a240 = square(square(square(square(a15))));
    product(a240, a14)
}

/// Every byte turned left by `n` bits.
#[inline(always)]
fn turn(a: u128, n: u32) -> u128 {
    let low = ONES * (0xff >> n) as u128;
    ((a & low) << n) | ((a & !low) >> (8 - n))
}

#[inline(always)]
fn sub(a: u128) -> u128 {
    let b = inverse(a);
    b ^ turn(b, 1) ^ turn(b, 2) ^ turn(b, 3) ^ turn(b, 4) ^ (ONES * 0x63)
}

#[inline(always)]
fn unsub(a: u128) -> u128 {
    inverse(turn(a, 1) ^ turn(a, 3) ^ turn(a, 6) ^ (ONES * 0x05))
}

/// The bytes of the state are those of the block, the first one lowest.
#[inline(always)]
fn shift_rows(a: u128, back: bool) -> u128 {
    let b = a.to_le_bytes();
    let mut o = [0u8; 16];
    for (i, o) in o.iter_mut().enumerate() {
        *o = b[if back { (i + 16 - 4 * (i % 4)) % 16 } else { (i + 4 * (i % 4)) % 16 }];
    }
    u128::from_le_bytes(o)
}

/// Each column turned by `n` bytes: the byte at row r comes from row r + n.
#[inline(always)]
fn rows(a: u128, n: u32) -> u128 {
    let low = [0, 0x00ff_ffffu128, 0x0000_ffff, 0x0000_00ff][n as usize] * 0x0000_0001_0000_0001_0000_0001_0000_0001;
    ((a >> (8 * n)) & low) | ((a << (32 - 8 * n)) & !low)
}

#[inline(always)]
fn mix(a: u128) -> u128 {
    let t = a ^ rows(a, 1);
    twice(t) ^ rows(a, 1) ^ rows(t, 2)
}

#[inline(always)]
fn unmix(a: u128) -> u128 {
    // (The inverse matrix is the matrix times {04}x^2 + {05}.)
    let t = twice(twice(a ^ rows(a, 2)));
    mix(a ^ t)
}

pub struct Aes {
    keys: Vec<u128>,
}
impl Aes {
    /// `None` = not a key of 128, 192 or 256 bits.
    pub fn new(key: &[u8]) -> Option<Aes> {
        let nk = key.len() / 4;
        if ![16, 24, 32].contains(&key.len()) {
            return None;
        }
        let mut w: Vec<u32> = key.chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let total = 4 * (nk + 7);
        let mut rcon = 1u128;
        for i in nk..total {
            let mut t = w[i - 1];
            if i % nk == 0 {
                t = sub(t.rotate_right(8) as u128) as u32 ^ rcon as u32;
                rcon = twice(rcon);
            } else if nk > 6 && i % nk == 4 {
                t = sub(t as u128) as u32;
            }
            w.push(w[i - nk] ^ t);
        }
        Some(Aes { keys: w.chunks(4).map(|c| c.iter().rev().fold(0, |a, x| a << 32 | *x as u128)).collect() })
    }
    pub fn seal(&self, b: u128) -> u128 {
        let last = self.keys.len() - 1;
        let mut s = b ^ self.keys[0];
        for k in &self.keys[1..last] {
            s = mix(shift_rows(sub(s), false)) ^ k;
        }
        shift_rows(sub(s), false) ^ self.keys[last]
    }
    pub fn open(&self, b: u128) -> u128 {
        let last = self.keys.len() - 1;
        let mut s = unsub(shift_rows(b ^ self.keys[last], true));
        for k in self.keys[1..last].iter().rev() {
            s = unsub(shift_rows(unmix(s ^ k), true));
        }
        s ^ self.keys[0]
    }
}

fn load(b: &[u8]) -> u128 {
    let mut x = [0u8; 16];
    let n = b.len().min(16);
    x[..n].copy_from_slice(&b[..n]);
    u128::from_le_bytes(x)
}

/// With the padding of PKCS #7.
pub fn cbc_seal(key: &Aes, iv: &[u8], data: &[u8]) -> Vec<u8> {
    let pad = 16 - data.len() % 16;
    let mut out = data.to_vec();
    out.resize(data.len() + pad, pad as u8);
    let mut last = load(iv);
    for b in out.chunks_mut(16) {
        last = key.seal(load(b) ^ last);
        b.copy_from_slice(&last.to_le_bytes());
    }
    out
}

/// `None` = the length or the padding is wrong.
pub fn cbc_open(key: &Aes, iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let (mut last, mut out) = (load(iv), Vec::with_capacity(data.len()));
    for b in data.chunks(16) {
        let c = load(b);
        out.extend((key.open(c) ^ last).to_le_bytes());
        last = c;
    }
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 16 || out[out.len() - pad..].iter().any(|x| *x as usize != pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}

/// The last `bits` bits of the counter count (modulo 2^bits); the others stay. `None` = more blocks than counters.
pub fn ctr(key: &Aes, counter: &[u8], bits: u32, data: &[u8]) -> Option<Vec<u8>> {
    let start = u128::from_be_bytes(load(counter).to_le_bytes());
    let mask = if bits >= 128 { u128::MAX } else { (1 << bits) - 1 };
    if bits < 64 && data.len().div_ceil(16) as u64 > 1 << bits {
        return None;
    }
    let mut out = data.to_vec();
    for (i, b) in out.chunks_mut(16).enumerate() {
        let c = (start & !mask) | (start.wrapping_add(i as u128) & mask);
        let k = key.seal(u128::from_le_bytes(c.to_be_bytes())).to_le_bytes();
        b.iter_mut().zip(k).for_each(|(b, k)| *b ^= k);
    }
    Some(out)
}

/// GHASH: the parts, each one filled up to whole blocks, then their lengths in bits.
fn ghash(h: u128, aad: &[u8], data: &[u8]) -> u128 {
    // h times every power of x, once: then a block costs 128 masked additions.
    let mut powers = [0u128; 128];
    let mut v = u128::from_be_bytes(h.to_le_bytes());
    for p in powers.iter_mut() {
        *p = v;
        v = (v >> 1) ^ ((v & 1).wrapping_neg() & (0xe1 << 120));
    }
    let mut y = 0u128;
    let mut step = |b: u128| {
        y ^= b;
        let mut z = 0;
        for (i, p) in powers.iter().enumerate() {
            z ^= p & ((y >> (127 - i)) & 1).wrapping_neg();
        }
        y = z;
    };
    for part in [aad, data] {
        for b in part.chunks(16) {
            step(u128::from_be_bytes(load(b).to_le_bytes()));
        }
    }
    step((aad.len() as u128 * 8) << 64 | data.len() as u128 * 8);
    u128::from_le_bytes(y.to_be_bytes())
}

fn gcm(key: &Aes, iv: &[u8], data: &[u8]) -> (u128, u128, Vec<u8>) {
    let h = key.seal(0);
    let mut first = [0u8; 16];
    if iv.len() == 12 {
        first[..12].copy_from_slice(iv);
        first[15] = 1;
    } else {
        first = ghash(h, &[], iv).to_le_bytes();
    }
    let next = {
        let c = u32::from_be_bytes([first[12], first[13], first[14], first[15]]).wrapping_add(1);
        let mut n = first;
        n[12..].copy_from_slice(&c.to_be_bytes());
        n
    };
    (h, key.seal(load(&first)), ctr(key, &next, 32, data).unwrap_or_default())
}

/// The sealed data, then the first `tag` bytes of its mark.
pub fn gcm_seal(key: &Aes, iv: &[u8], aad: &[u8], tag: usize, data: &[u8]) -> Vec<u8> {
    let (h, mask, mut out) = gcm(key, iv, data);
    let t = (ghash(h, aad, &out) ^ mask).to_le_bytes();
    out.extend(&t[..tag.min(16)]);
    out
}

/// `None` = the mark is wrong.
pub fn gcm_open(key: &Aes, iv: &[u8], aad: &[u8], tag: usize, data: &[u8]) -> Option<Vec<u8>> {
    let tag = tag.min(16);
    let (body, mark) = data.split_at(data.len().checked_sub(tag)?);
    let (h, mask, out) = gcm(key, iv, body);
    let t = (ghash(h, aad, body) ^ mask).to_le_bytes();
    super::same(&t[..tag], mark).then_some(out)
}

const WRAP: u64 = 0xa6a6_a6a6_a6a6_a6a6;
fn pair(a: u64, r: u64) -> u128 {
    u128::from_le_bytes(((a as u128) << 64 | r as u128).to_be_bytes())
}
fn unpair(b: u128) -> (u64, u64) {
    let x = u128::from_be_bytes(b.to_le_bytes());
    ((x >> 64) as u64, x as u64)
}
/// `None` = not whole groups of 8 bytes (at least two).
pub fn wrap(key: &Aes, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 16 || data.len() % 8 != 0 {
        return None;
    }
    let mut r: Vec<u64> = data.chunks(8).map(|b| b.iter().fold(0, |a, x| a << 8 | *x as u64)).collect();
    let (n, mut a) = (r.len(), WRAP);
    for j in 0..6 {
        for (i, x) in r.iter_mut().enumerate() {
            let (p, q) = unpair(key.seal(pair(a, *x)));
            a = p ^ (n * j + i + 1) as u64;
            *x = q;
        }
    }
    Some(core::iter::once(a).chain(r).flat_map(u64::to_be_bytes).collect())
}
pub fn unwrap(key: &Aes, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 24 || data.len() % 8 != 0 {
        return None;
    }
    let mut r: Vec<u64> = data.chunks(8).map(|b| b.iter().fold(0, |a, x| a << 8 | *x as u64)).collect();
    let mut a = r.remove(0);
    let n = r.len();
    for j in (0..6).rev() {
        for (i, x) in r.iter_mut().enumerate().rev() {
            let (p, q) = unpair(key.open(pair(a ^ (n * j + i + 1) as u64, *x)));
            a = p;
            *x = q;
        }
    }
    (a == WRAP).then(|| r.into_iter().flat_map(u64::to_be_bytes).collect())
}
