//! SHA-256, SHA-384 and SHA-512, after FIPS 180-4 (for Subresource Integrity).

use alloc::vec::Vec;

/// The constants are the fractional parts of cube roots (K) and square roots (H) of primes; they are computed, not
/// copied, with whole-number roots.
fn primes(n: usize) -> Vec<u64> {
    let mut p: Vec<u64> = Vec::new();
    let mut c = 2;
    while p.len() < n {
        if p.iter().all(|x| c % x != 0) {
            p.push(c);
        }
        c += 1;
    }
    p
}

/// The first 64 bits after the point of the `k`-th root (2 or 3) of `x`.
fn root_bits(x: u64, k: u32) -> u64 {
    // Find the largest r (a number with 64 bits after the point) with r^k <= x, bit by bit.
    let mut r: u128 = 0;
    for bit in (0..70).rev() {
        let t = r | 1 << bit;
        if pow_le(t, k, x) {
            r = t;
        }
    }
    r as u64
}

/// Is (t / 2^64)^k <= x? Long multiplication on 32-bit digits.
fn pow_le(t: u128, k: u32, x: u64) -> bool {
    let digits = |mut v: u128| {
        let mut d = Vec::new();
        while v > 0 {
            d.push(v as u32 as u64);
            v >>= 32;
        }
        d
    };
    let a = digits(t);
    let mut acc: Vec<u64> = alloc::vec![1];
    for _ in 0..k {
        let mut out = alloc::vec![0u64; acc.len() + a.len() + 1];
        for (i, p) in acc.iter().enumerate() {
            let mut carry = 0u64;
            for (j, q) in a.iter().enumerate() {
                let v = p * q + out[i + j] + carry;
                out[i + j] = v & 0xffff_ffff;
                carry = v >> 32;
            }
            out[i + a.len()] += carry;
        }
        acc = out;
    }
    // Compare with x * 2^(64 k).
    let shift = 2 * k as usize;
    let mut limit = alloc::vec![0u64; shift];
    limit.extend([x & 0xffff_ffff, x >> 32]);
    let n = acc.len().max(limit.len());
    for i in (0..n).rev() {
        let (p, q) = (acc.get(i).copied().unwrap_or(0), limit.get(i).copied().unwrap_or(0));
        if p != q {
            return p < q;
        }
    }
    true
}

/// `bits` = 256, 384 or 512.
pub fn hash(bits: u32, data: &[u8]) -> Vec<u8> {
    let small = bits == 256;
    let (rounds, block) = if small { (64, 64) } else { (80, 128) };
    let p = primes(80);
    let k: Vec<u64> = p.iter().take(rounds).map(|x| root_bits(*x, 3)).collect();
    // SHA-384 starts from the 9th to the 16th prime.
    let mut h: Vec<u64> = p.iter().skip(if bits == 384 { 8 } else { 0 }).take(8).map(|x| root_bits(*x, 2)).collect();
    if small {
        h.iter_mut().for_each(|x| *x >>= 32);
    }
    let mut msg = data.to_vec();
    msg.push(0x80);
    let tail = if small { 8 } else { 16 };
    while msg.len() % block != block - tail {
        msg.push(0);
    }
    let len = data.len() as u128 * 8;
    if small { msg.extend((len as u64).to_be_bytes()) } else { msg.extend(len.to_be_bytes()) }
    let mask = if small { 0xffff_ffff } else { u64::MAX };
    let rot = |x: u64, n: u32| if small { (x as u32).rotate_right(n) as u64 } else { x.rotate_right(n) };
    let (s0, s1, b0, b1) = if small { ([7, 18, 3], [17, 19, 10], [2, 13, 22], [6, 11, 25]) } else { ([1, 8, 7], [19, 61, 6], [28, 34, 39], [14, 18, 41]) };
    for chunk in msg.chunks(block) {
        let mut w: Vec<u64> = chunk.chunks(block / 16).map(|b| b.iter().fold(0, |a, x| a << 8 | *x as u64)).collect();
        for i in 16..rounds {
            let (x, y) = (w[i - 15], w[i - 2]);
            let a = rot(x, s0[0]) ^ rot(x, s0[1]) ^ (x >> s0[2]);
            let b = rot(y, s1[0]) ^ rot(y, s1[1]) ^ (y >> s1[2]);
            w.push(w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b) & mask);
        }
        let mut v = h.clone();
        for i in 0..rounds {
            let e = v[4];
            let a = v[0];
            let t1 = v[7]
                .wrapping_add(rot(e, b1[0]) ^ rot(e, b1[1]) ^ rot(e, b1[2]))
                .wrapping_add((e & v[5]) ^ (!e & mask & v[6]))
                .wrapping_add(if small { k[i] >> 32 } else { k[i] })
                .wrapping_add(w[i]);
            let t2 = (rot(a, b0[0]) ^ rot(a, b0[1]) ^ rot(a, b0[2])).wrapping_add((a & v[1]) ^ (a & v[2]) ^ (v[1] & v[2]));
            v.rotate_right(1);
            v[4] = v[4].wrapping_add(t1) & mask;
            v[0] = t1.wrapping_add(t2) & mask;
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y) & mask;
        }
    }
    let mut out = Vec::new();
    for x in h {
        if small { out.extend((x as u32).to_be_bytes()) } else { out.extend(x.to_be_bytes()) }
    }
    out.truncate(bits as usize / 8);
    out
}
