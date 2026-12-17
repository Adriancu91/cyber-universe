//! RSA after PKCS #1 v2.2 (RFC 8017); the primes after FIPS 186-5, appendix A.1.3 and B.3 (Miller-Rabin).

use super::hash::{Kind, digest};
use super::numar::*;
use super::{Random, same};
use alloc::vec;
use alloc::vec::Vec;

/// The private part: n, d, and (perhaps empty) p, q, d mod p-1, d mod q-1, 1/q mod p.
pub struct Private<'a> {
    pub n: &'a [u8],
    pub e: &'a [u8],
    pub d: &'a [u8],
    pub crt: [&'a [u8]; 5],
}

/// m^e mod n, as long as n. `None` = not a key, or a number too large.
pub fn open(n: &[u8], e: &[u8], m: &[u8]) -> Option<Vec<u8>> {
    let n = Mod::new(&read(n, 1))?;
    let m = read(m, n.limbs());
    if !less(&m, &n.m) {
        return None;
    }
    let e = read(e, 1);
    if bits(&e) > 256 {
        return None;
    }
    let size = bits(&n.m).div_ceil(8);
    Some(write(&n.leave(&n.pow_open(&n.enter(&m), &e)), size))
}

/// c^d mod n.
pub fn secret(k: &Private, c: &[u8]) -> Option<Vec<u8>> {
    let n = Mod::new(&read(k.n, 1))?;
    let size = bits(&n.m).div_ceil(8);
    let x = read(c, n.limbs());
    if !less(&x, &n.m) {
        return None;
    }
    let plain = || Some(write(&n.leave(&n.pow(&n.enter(&x), &read(k.d, n.limbs()))), size));
    if k.crt[0].is_empty() {
        return plain();
    }
    let [p, q, dp, dq, qi] = k.crt.map(|b| read(b, 1));
    let (Some(p), Some(q)) = (Mod::new(&p), Mod::new(&q)) else { return None };
    if p.limbs().max(q.limbs()) > n.limbs() || dp.len() > p.limbs() || dq.len() > q.limbs() {
        return None;
    }
    let a = p.pow(&p.enter(&x), &dp);
    let b = q.leave(&q.pow(&q.enter(&x), &dq));
    // b + q ((a - b) / q mod p)
    let h = p.leave(&p.mul(&p.minus(&a, &p.enter(&b)), &p.enter(&qi)));
    let mut out = mul(&h, &q.m);
    out.resize(out.len().max(n.limbs()), 0);
    add(&mut out, &b);
    let out = write(&out, size);
    // A wrong prime (or a fault of the machine) must not go out: it would give the key away.
    if open(k.n, k.e, &out)? == write(&x, size) { Some(out) } else { plain() }
}

fn small_primes() -> Vec<u64> {
    let mut sieve = vec![true; 1 << 15];
    let mut out = Vec::new();
    for i in 2..sieve.len() {
        if sieve[i] {
            out.push(i as u64);
            (i * i..sieve.len()).step_by(i).for_each(|j| sieve[j] = false);
        }
    }
    out
}

/// 2^(m-1) = 1 mod m (Fermat): true for primes, and false, quickly, for nearly all others.
fn fits_two(m: &[u64]) -> bool {
    let Some(f) = Mod::new(m) else { return false };
    let (one, n) = (f.one(), f.limbs());
    let (mut x, mut t) = (one.clone(), vec![0; 2 * n + 2]);
    for i in (1..bits(m)).rev() {
        f.square_to(&x, &mut t);
        x.copy_from_slice(&t[..n]);
        if (m[i / 64] >> (i % 64)) & 1 == 1 {
            x = f.sum(&x, &x);
        }
    }
    // (The last bit of m - 1 is 0.)
    f.square_to(&x, &mut t);
    t[..n] == one
}

fn is_prime(m: &[u64], rounds: usize, random: Random) -> bool {
    let Some(f) = Mod::new(m) else { return false };
    let mut less_one = m.to_vec();
    sub(&mut less_one, &[1]);
    let twos = less_one.iter().position(|x| *x != 0).map_or(0, |i| 64 * i + less_one[i].trailing_zeros() as usize);
    let odd: Vec<u64> = (0..less_one.len()).map(|i| {
        let at = |j: usize| less_one.get(j).copied().unwrap_or(0);
        let (w, b) = (i + twos / 64, twos % 64);
        if b == 0 { at(w) } else { at(w) >> b | at(w + 1) << (64 - b) }
    }).collect();
    let (one, minus) = (f.one(), f.enter(&less_one));
    'rounds: for _ in 0..rounds {
        let mut b = vec![0; m.len()];
        b.iter_mut().for_each(|x| *x = random());
        b[0] |= 2;
        let mut x = f.pow(&f.enter(&b), &odd);
        if x == one || x == minus {
            continue;
        }
        for _ in 1..twos {
            x = f.mul(&x, &x);
            if x == minus {
                continue 'rounds;
            }
        }
        return false;
    }
    true
}

/// A prime of exactly `size` bits, the two highest both 1, with p - 1 prime to `e`.
fn prime(size: usize, e: u64, small: &[u64], random: Random) -> Vec<u64> {
    let n = size.div_ceil(64);
    let set = |v: &mut [u64], i: usize| v[i / 64] |= 1 << (i % 64);
    loop {
        let mut v: Vec<u64> = (0..n).map(|_| random()).collect();
        if size % 64 != 0 {
            v[n - 1] &= (1 << (size % 64)) - 1;
        }
        set(&mut v, size - 1);
        set(&mut v, size - 2);
        v[0] |= 1;
        // Look at 4096 odd numbers from here on.
        let rests: Vec<u64> = small.iter().map(|p| rem_small(&v, *p)).collect();
        for step in (0..8192u64).step_by(2) {
            if small.iter().zip(&rests).any(|(p, r)| (r + step) % p == 0) {
                continue;
            }
            let mut c = v.clone();
            if add(&mut c, &[step]) != 0 || bits(&c) != size {
                break;
            }
            let before = (rem_small(&c, e) + e - 1) % e;
            if gcd(before, e) == 1 && fits_two(&c) && is_prime(&c, if size >= 1000 { 5 } else { 12 }, random) {
                return c;
            }
        }
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// 1 / e modulo `m` (prime to the odd number `e`): the k with e | 1 + k m.
fn inverse_small(e: u64, m: &[u64]) -> Vec<u64> {
    // k = -1 / m mod e, by Euclid.
    let (mut r0, mut r1, mut t0, mut t1) = (e as i128, rem_small(m, e) as i128, 0i128, 1i128);
    while r1 != 0 {
        let q = r0 / r1;
        (r0, r1) = (r1, r0 - q * r1);
        (t0, t1) = (t1, t0 - q * t1);
    }
    let k = (-t0).rem_euclid(e as i128) as u64;
    let mut x = mul(m, &[k]);
    add(&mut x, &[1]);
    div_small(&mut x, e);
    x
}

/// n, d, p, q, d mod p-1, d mod q-1, 1/q mod p, each one as long as n. `None` = sizes or an exponent we do not make.
pub fn generate(size: usize, e: &[u8], random: Random) -> Option<[Vec<u8>; 7]> {
    let e = read(e, 1);
    if e.len() != 1 || e[0] < 3 || e[0] & 1 == 0 || !(256..=16384).contains(&size) {
        return None;
    }
    let (e, small) = (e[0], small_primes());
    loop {
        let mut p = prime(size.div_ceil(2), e, &small, random);
        let mut q = prime(size / 2, e, &small, random);
        q.resize(p.len(), 0);
        if less(&p, &q) {
            core::mem::swap(&mut p, &mut q);
        }
        let mut far = p.clone();
        sub(&mut far, &q);
        let n = mul(&p, &q);
        if bits(&far) + 100 < size / 2 || bits(&n) != size {
            continue;
        }
        let less_one = |x: &[u64]| {
            let mut x = x.to_vec();
            sub(&mut x, &[1]);
            x
        };
        let (p1, q1) = (less_one(&p), less_one(&q));
        // d modulo (p-1)(q-1) is as good as modulo their least common multiple.
        let d = inverse_small(e, &mul(&p1, &q1));
        let f = Mod::new(&p)?;
        let qi = f.leave(&f.invert(&f.enter(&q)));
        let len = size.div_ceil(8);
        return Some([&n, &d, &p, &q, &inverse_small(e, &p1), &inverse_small(e, &q1), &qi].map(|x| write(x, len)));
    }
}

/// The name of the digest, as DER (RFC 8017, 9.2, note 1).
fn digest_info(kind: Kind) -> Vec<u8> {
    let oid: &[u8] = match kind {
        Kind::Sha1 => &[0x2b, 14, 3, 2, 26],
        Kind::Sha256 => &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 1],
        Kind::Sha384 => &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 2],
        Kind::Sha512 => &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 3],
    };
    let (o, h) = (oid.len() as u8, kind.size() as u8);
    let mut out = vec![0x30, o + h + 8, 0x30, o + 4, 6, o];
    out.extend(oid);
    out.extend([5, 0, 4, h]);
    out
}

/// EMSA-PKCS1-v1_5. `None` = the key is too short.
pub fn pkcs1(kind: Kind, size: usize, data: &[u8]) -> Option<Vec<u8>> {
    let mut t = digest_info(kind);
    t.extend(digest(kind, &[data]));
    let pad = size.checked_sub(t.len() + 3).filter(|p| *p >= 8)?;
    let mut out = vec![0, 1];
    out.resize(2 + pad, 0xff);
    out.push(0);
    out.extend(t);
    Some(out)
}

fn mgf1(kind: Kind, seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0u32;
    while out.len() < len {
        out.extend(digest(kind, &[seed, &i.to_be_bytes()]));
        i += 1;
    }
    out.truncate(len);
    out
}
fn mask(kind: Kind, seed: &[u8], x: &mut [u8]) {
    let m = mgf1(kind, seed, x.len());
    x.iter_mut().zip(m).for_each(|(x, m)| *x ^= m);
}

/// EMSA-PSS, for a modulus of `bits` bits.
pub fn pss(kind: Kind, size_bits: usize, salt: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (em_bits, h) = (size_bits.checked_sub(1)?, kind.size());
    let len = em_bits.div_ceil(8);
    let db_len = len.checked_sub(h + 1)?;
    let ps = db_len.checked_sub(salt.len() + 1)?;
    let mark = digest(kind, &[&[0; 8], &digest(kind, &[data]), salt]);
    let mut out = vec![0; ps];
    out.push(1);
    out.extend(salt);
    mask(kind, &mark, &mut out);
    out[0] &= 0xff >> (8 * len - em_bits);
    out.extend(mark);
    out.push(0xbc);
    Some(out)
}
pub fn pss_fits(kind: Kind, size_bits: usize, salt: usize, data: &[u8], em: &[u8]) -> bool {
    let (em_bits, h) = (size_bits.saturating_sub(1), kind.size());
    let len = em_bits.div_ceil(8);
    // (The number is as long as the modulus: one byte more when its bits are 8 k + 1.)
    let Some(extra) = em.len().checked_sub(len) else { return false };
    let em = &em[extra..];
    if len < h + salt + 2 || em[len - 1] != 0xbc {
        return false;
    }
    let (masked, mark) = em[..len - 1].split_at(len - 1 - h);
    let free = 0xffu8 >> (8 * len - em_bits);
    if masked[0] & !free != 0 {
        return false;
    }
    let mut db = masked.to_vec();
    mask(kind, mark, &mut db);
    db[0] &= free;
    let at = db.len() - salt;
    db[..at - 1].iter().all(|x| *x == 0) && db[at - 1] == 1 && digest(kind, &[&[0; 8], &digest(kind, &[data]), &db[at..]]) == mark
}

/// EME-OAEP.
pub fn oaep(kind: Kind, size: usize, label: &[u8], seed: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let h = kind.size();
    let pad = size.checked_sub(data.len() + 2 * h + 2)?;
    let mut db = digest(kind, &[label]);
    db.resize(h + pad, 0);
    db.push(1);
    db.extend(data);
    let mut seed = seed.to_vec();
    mask(kind, &seed, &mut db);
    mask(kind, &db, &mut seed);
    let mut out = vec![0];
    out.extend(seed);
    out.extend(db);
    Some(out)
}
pub fn unoaep(kind: Kind, label: &[u8], em: &[u8]) -> Option<Vec<u8>> {
    let h = kind.size();
    if em.len() < 2 * h + 2 {
        return None;
    }
    let (mut seed, mut db) = (em[1..=h].to_vec(), em[h + 1..].to_vec());
    mask(kind, &db, &mut seed);
    mask(kind, &seed, &mut db);
    // One answer for every mistake, after the same work (Manger's attack).
    let good = same(&db[..h], &digest(kind, &[label]));
    let (mut at, mut found, mut bad) = (0usize, 0usize, em[0] as usize);
    for (i, x) in db.iter().enumerate().skip(h) {
        let (one, zero) = ((*x == 1) as usize, (*x == 0) as usize);
        at |= i * (one & (found ^ 1));
        bad |= (one ^ 1) & (zero ^ 1) & (found ^ 1);
        found |= one;
    }
    (good & (found == 1) & (bad == 0)).then(|| db[at + 1..].to_vec())
}
