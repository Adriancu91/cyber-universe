//! Big whole numbers modulo an odd number, after P. Montgomery, "Modular multiplication without trial division" (1985).
//! Limbs of 64 bits, the lowest first. The time depends only on the sizes, not on the values.

use alloc::vec;
use alloc::vec::Vec;

/// From bytes, the highest first; at least `n` limbs.
pub fn read(b: &[u8], n: usize) -> Vec<u64> {
    let mut out: Vec<u64> = b.rchunks(8).map(|c| c.iter().fold(0, |a, x| a << 8 | *x as u64)).collect();
    while out.len() > n && out.last() == Some(&0) {
        out.pop();
    }
    if out.len() < n {
        out.resize(n, 0);
    }
    out
}
/// To `size` bytes, the highest first; what does not fit is lost.
pub fn write(a: &[u64], size: usize) -> Vec<u8> {
    (0..size).rev().map(|i| a.get(i / 8).map_or(0, |x| (x >> (8 * (i % 8))) as u8)).collect()
}
pub fn bits(a: &[u64]) -> usize {
    a.iter().rposition(|x| *x != 0).map_or(0, |i| 64 * i + 64 - a[i].leading_zeros() as usize)
}
pub fn is_zero(a: &[u64]) -> bool {
    a.iter().fold(0, |x, y| x | y) == 0
}
pub fn less(a: &[u64], b: &[u64]) -> bool {
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    let mut borrow = 0u64;
    for i in 0..a.len().max(b.len()) {
        borrow = ((at(a, i) as u128).wrapping_sub(at(b, i) as u128 + borrow as u128) >> 127) as u64;
    }
    borrow == 1
}
/// a += b; gives the carry.
pub fn add(a: &mut [u64], b: &[u64]) -> u64 {
    let mut c = 0u64;
    for (i, x) in a.iter_mut().enumerate() {
        let t = *x as u128 + b.get(i).copied().unwrap_or(0) as u128 + c as u128;
        *x = t as u64;
        c = (t >> 64) as u64;
    }
    c
}
/// a -= b where `mask` is all ones (a is left alone where it is 0); gives the borrow.
fn sub_if(a: &mut [u64], b: &[u64], mask: u64) -> u64 {
    let mut c = 0u64;
    for (i, x) in a.iter_mut().enumerate() {
        let t = (*x as u128).wrapping_sub((b.get(i).copied().unwrap_or(0) & mask) as u128 + c as u128);
        *x = t as u64;
        c = (t >> 127) as u64;
    }
    c
}
pub fn sub(a: &mut [u64], b: &[u64]) -> u64 {
    sub_if(a, b, u64::MAX)
}
pub fn mul(a: &[u64], b: &[u64]) -> Vec<u64> {
    let mut out = vec![0u64; a.len() + b.len()];
    for (i, x) in a.iter().enumerate() {
        let mut c = 0u64;
        for (j, y) in b.iter().enumerate() {
            let t = *x as u128 * *y as u128 + out[i + j] as u128 + c as u128;
            out[i + j] = t as u64;
            c = (t >> 64) as u64;
        }
        out[i + b.len()] = c;
    }
    out
}
/// a mod m, bit by bit.
pub fn rem(a: &[u64], m: &[u64]) -> Vec<u64> {
    let mut r = vec![0u64; m.len()];
    if is_zero(m) {
        return r;
    }
    for x in a.iter().rev() {
        for i in (0..64).rev() {
            let mut c = (x >> i) & 1;
            for y in r.iter_mut() {
                (*y, c) = ((*y << 1) | c, *y >> 63);
            }
            let mut t = r.clone();
            let keep = c | (1 ^ sub(&mut t, m));
            pick(&mut r, &t, keep.wrapping_neg());
        }
    }
    r
}
/// a mod m and a / m, for a small m.
pub fn rem_small(a: &[u64], m: u64) -> u64 {
    (a.iter().rev().fold(0u128, |r, x| ((r << 64) | *x as u128) % m as u128)) as u64
}
pub fn div_small(a: &mut [u64], m: u64) {
    let mut r = 0u128;
    for x in a.iter_mut().rev() {
        let t = (r << 64) | *x as u128;
        *x = (t / m as u128) as u64;
        r = t % m as u128;
    }
}
/// a = b where `mask` is all ones.
pub fn pick(a: &mut [u64], b: &[u64], mask: u64) {
    a.iter_mut().zip(b).for_each(|(a, b)| *a ^= (*a ^ *b) & mask);
}

/// Work modulo an odd number `m`. Numbers "inside" are x · 2^(64 n) mod m.
#[derive(Clone)]
pub struct Mod {
    pub m: Vec<u64>,
    inv: u64,
    r2: Vec<u64>,
}
impl Mod {
    /// `None` = an even number, or 1.
    pub fn new(m: &[u64]) -> Option<Mod> {
        let n = m.iter().rposition(|x| *x != 0)? + 1;
        let m = &m[..n];
        if m[0] & 1 == 0 || (n == 1 && m[0] == 1) {
            return None;
        }
        // Newton: each step doubles the right bits of 1 / m mod 2^64.
        let mut inv = 1u64;
        for _ in 0..6 {
            inv = inv.wrapping_mul(2u64.wrapping_sub(m[0].wrapping_mul(inv)));
        }
        let mut r = vec![0; 2 * n + 1];
        r[2 * n] = 1;
        Some(Mod { m: m.to_vec(), inv: inv.wrapping_neg(), r2: rem(&r, m) })
    }
    pub fn limbs(&self) -> usize {
        self.m.len()
    }
    /// out = a · b / 2^(64 n) mod m. `a < 2^(64 n)`, `b < m`. `t` = n + 2 limbs to work in.
    #[inline]
    pub fn mul_to(&self, a: &[u64], b: &[u64], t: &mut [u64]) {
        let n = self.m.len();
        let (a, b, m, t) = (&a[..n], &b[..n], &self.m[..n], &mut t[..n + 2]);
        t.fill(0);
        for x in a {
            let mut c = 0u64;
            for j in 0..n {
                let v = *x as u128 * b[j] as u128 + t[j] as u128 + c as u128;
                t[j] = v as u64;
                c = (v >> 64) as u64;
            }
            let v = t[n] as u128 + c as u128;
            t[n] = v as u64;
            t[n + 1] = (v >> 64) as u64;
            let q = t[0].wrapping_mul(self.inv);
            let mut c = ((q as u128 * m[0] as u128 + t[0] as u128) >> 64) as u64;
            for j in 1..n {
                let v = q as u128 * m[j] as u128 + t[j] as u128 + c as u128;
                t[j - 1] = v as u64;
                c = (v >> 64) as u64;
            }
            let v = t[n] as u128 + c as u128;
            t[n - 1] = v as u64;
            t[n] = t[n + 1] + (v >> 64) as u64;
        }
        // Once too large at most: take m away, and give it back if that was wrong.
        let top = t[n];
        let borrow = sub(&mut t[..n], m);
        let wrong = (borrow & (1 ^ top)).wrapping_neg();
        let mut c = 0u64;
        for j in 0..n {
            let v = t[j] as u128 + (m[j] & wrong) as u128 + c as u128;
            t[j] = v as u64;
            c = (v >> 64) as u64;
        }
    }
    /// out = a² / 2^(64 n) mod m, the products of two different limbs worked out once. `t` = 2 n + 2 limbs.
    pub fn square_to(&self, a: &[u64], t: &mut [u64]) {
        let n = self.m.len();
        let (a, m, t) = (&a[..n], &self.m[..n], &mut t[..2 * n + 2]);
        t.fill(0);
        for i in 0..n {
            let mut c = 0u64;
            for (x, y) in t[2 * i + 1..i + n].iter_mut().zip(&a[i + 1..]) {
                let v = a[i] as u128 * *y as u128 + *x as u128 + c as u128;
                (*x, c) = (v as u64, (v >> 64) as u64);
            }
            t[i + n] = c;
        }
        let (mut top, mut c) = (0u64, 0u64);
        for i in 0..n {
            let s = a[i] as u128 * a[i] as u128;
            let (p, q) = (t[2 * i], t[2 * i + 1]);
            let v = ((p << 1) | top) as u128 + (s as u64) as u128 + c as u128;
            t[2 * i] = v as u64;
            let w = ((q << 1) | (p >> 63)) as u128 + (s >> 64) + (v >> 64);
            t[2 * i + 1] = w as u64;
            (top, c) = (q >> 63, (w >> 64) as u64);
        }
        let mut over = 0u64;
        for i in 0..n {
            let q = t[i].wrapping_mul(self.inv);
            let mut c = 0u64;
            for (x, y) in t[i..i + n].iter_mut().zip(m) {
                let v = q as u128 * *y as u128 + *x as u128 + c as u128;
                (*x, c) = (v as u64, (v >> 64) as u64);
            }
            let v = t[i + n] as u128 + c as u128 + over as u128;
            (t[i + n], over) = (v as u64, (v >> 64) as u64);
        }
        t.copy_within(n..2 * n, 0);
        let borrow = sub(&mut t[..n], m);
        let wrong = (borrow & (1 ^ over)).wrapping_neg();
        let mut c = 0u64;
        for (x, y) in t[..n].iter_mut().zip(m) {
            let v = *x as u128 + (y & wrong) as u128 + c as u128;
            (*x, c) = (v as u64, (v >> 64) as u64);
        }
    }
    pub fn mul(&self, a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut t = vec![0; self.limbs() + 2];
        self.mul_to(a, b, &mut t);
        t.truncate(self.limbs());
        t
    }
    /// Any number of at most 2 n limbs, brought inside.
    pub fn enter(&self, a: &[u64]) -> Vec<u64> {
        let n = self.limbs();
        let part = |v: &[u64]| {
            let mut x = v.to_vec();
            x.resize(n, 0);
            x
        };
        let low = self.mul(&part(&a[..a.len().min(n)]), &self.r2);
        if a.len() <= n {
            return low;
        }
        if a.len() > 2 * n {
            return self.enter(&rem(a, &self.m));
        }
        let high = self.mul(&self.mul(&part(&a[n..]), &self.r2), &self.r2);
        self.sum(&low, &high)
    }
    pub fn leave(&self, a: &[u64]) -> Vec<u64> {
        let mut one = vec![0; self.limbs()];
        one[0] = 1;
        self.mul(a, &one)
    }
    pub fn one(&self) -> Vec<u64> {
        self.enter(&[1])
    }
    pub fn sum(&self, a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut x = a.to_vec();
        let c = add(&mut x, b);
        let mut t = x.clone();
        let keep = c | (1 ^ sub(&mut t, &self.m));
        pick(&mut x, &t, keep.wrapping_neg());
        x
    }
    pub fn minus(&self, a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut x = a.to_vec();
        let c = sub(&mut x, b);
        let m: Vec<u64> = self.m.iter().map(|v| v & c.wrapping_neg()).collect();
        add(&mut x, &m);
        x
    }
    /// a^e, all inside. Four bits of `e` at a time, with the whole table read each time.
    pub fn pow(&self, a: &[u64], e: &[u64]) -> Vec<u64> {
        let n = self.limbs();
        let mut table = vec![self.one(), a[..n].to_vec()];
        for i in 2..16 {
            table.push(self.mul(&table[i - 1], a));
        }
        let (mut x, mut t, mut p) = (table[0].clone(), vec![0; 2 * n + 2], vec![0; n]);
        for i in (0..e.len() * 16).rev() {
            for _ in 0..4 {
                self.square_to(&x, &mut t);
                x.copy_from_slice(&t[..n]);
            }
            let d = (e[i / 16] >> (4 * (i % 16))) & 15;
            for (k, v) in table.iter().enumerate() {
                pick(&mut p, v, equal(k as u64, d));
            }
            self.mul_to(&x, &p, &mut t);
            x.copy_from_slice(&t[..n]);
        }
        x
    }
    /// a^e for an exponent that is no secret.
    pub fn pow_open(&self, a: &[u64], e: &[u64]) -> Vec<u64> {
        let mut x = self.one();
        for i in (0..bits(e)).rev() {
            x = self.mul(&x, &x);
            if (e[i / 64] >> (i % 64)) & 1 == 1 {
                x = self.mul(&x, a);
            }
        }
        x
    }
    /// 1 / a modulo a prime (Fermat).
    pub fn invert(&self, a: &[u64]) -> Vec<u64> {
        let mut e = self.m.clone();
        sub(&mut e, &[2]);
        self.pow(a, &e)
    }
}

/// All ones when a = b.
pub fn equal(a: u64, b: u64) -> u64 {
    let x = a ^ b;
    (((x | x.wrapping_neg()) >> 63) ^ 1).wrapping_neg()
}
