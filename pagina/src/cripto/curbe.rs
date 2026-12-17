//! Elliptic curves: P-256, P-384, P-521 (SP 800-186) with ECDH (SP 800-56A) and ECDSA (FIPS 186-5, RFC 6979);
//! X25519 (RFC 7748) and Ed25519 (RFC 8032).
//!
//! Points are added with complete formulas, the same steps for any two points: J. Renes, C. Costello, L. Batina,
//! "Complete addition formulas for prime order elliptic curves" (2016); H. Hisil and others, "Twisted Edwards curves
//! revisited" (2008).

use super::hash::{Hmac, Kind, digest};
use super::numar::*;
use alloc::vec;
use alloc::vec::Vec;

/// Room for a number of at most 521 bits.
type Fe = [u64; 9];

/// The field of a curve, with numbers of a fixed size.
struct Field {
    f: Mod,
}
impl Field {
    fn new(m: &[u64]) -> Option<Field> {
        Some(Field { f: Mod::new(m).filter(|f| f.limbs() <= 9)? })
    }
    fn n(&self) -> usize {
        self.f.limbs()
    }
    fn of(v: &[u64]) -> Fe {
        let mut o = [0; 9];
        o[..v.len()].copy_from_slice(v);
        o
    }
    #[inline]
    fn mul(&self, a: &Fe, b: &Fe) -> Fe {
        let mut t = [0; 11];
        self.f.mul_to(a, b, &mut t);
        let mut o = [0; 9];
        o[..self.n()].copy_from_slice(&t[..self.n()]);
        o
    }
    #[inline]
    fn add(&self, a: &Fe, b: &Fe) -> Fe {
        let n = self.n();
        let mut x = *a;
        let c = add(&mut x[..n], &b[..n]);
        let mut t = x;
        let keep = c | (1 ^ sub(&mut t[..n], &self.f.m));
        pick(&mut x, &t, keep.wrapping_neg());
        x
    }
    #[inline]
    fn sub(&self, a: &Fe, b: &Fe) -> Fe {
        let n = self.n();
        let mut x = *a;
        let c = sub(&mut x[..n], &b[..n]).wrapping_neg();
        let mut m = [0; 9];
        m.iter_mut().zip(&self.f.m).for_each(|(o, v)| *o = v & c);
        add(&mut x[..n], &m[..n]);
        x
    }
    fn enter(&self, a: &[u64]) -> Fe {
        Self::of(&self.f.enter(a))
    }
    fn leave(&self, a: &Fe) -> Vec<u64> {
        self.f.leave(&a[..self.n()])
    }
    fn invert(&self, a: &Fe) -> Fe {
        Self::of(&self.f.invert(&a[..self.n()]))
    }
    fn pow(&self, a: &Fe, e: &[u64]) -> Fe {
        Self::of(&self.f.pow(&a[..self.n()], e))
    }
}

fn hex(t: &str, n: usize) -> Vec<u64> {
    let b: Vec<u8> = t.bytes().filter_map(|c| (c as char).to_digit(16).map(|d| d as u8)).collect();
    let b: Vec<u8> = b.rchunks(2).rev().map(|c| c.iter().fold(0, |a, x| a << 4 | x)).collect();
    read(&b, n)
}

type Point = [Fe; 3];

/// y² = x³ - 3 x + b
pub struct Curve {
    f: Field,
    /// Modulo the number of points.
    n: Mod,
    b: Fe,
    g: Point,
    size: usize,
}
impl Curve {
    /// `bits` = 256, 384, 521.
    pub fn new(bits: u32) -> Option<Curve> {
        let (p, b, x, y, n) = match bits {
            256 => (
                "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff",
                "5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b",
                "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296",
                "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5",
                "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
            ),
            384 => (
                "fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff",
                "b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef",
                "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7",
                "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f",
                "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
            ),
            521 => (
                "01ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                "0051953eb9618e1c9a1f929a21a0b68540eea2da725b99b315f3b8b489918ef109e156193951ec7e937b1652c0bd3bb1bf073573df883d2c34f1ef451fd46b503f00",
                "00c6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66",
                "011839296a789a3bc0045c8a5fb42c7d1bd998f54449579b446817afbd17273e662c97ee72995ef42640c550b9013fad0761353c7086a272c24088be94769fd16650",
                "01fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa51868783bf2f966b7fcc0148f709a5d03bb5c9b8899c47aebb6fb71e91386409",
            ),
            _ => return None,
        };
        let f = Field::new(&hex(p, 1))?;
        let k = f.n();
        let (one, at) = (f.enter(&[1]), |t| f.enter(&hex(t, k)));
        let (b, g) = (at(b), [at(x), at(y), one]);
        Some(Curve { b, g, n: Mod::new(&hex(n, 1))?, size: (bits as usize).div_ceil(8), f })
    }
    fn zero(&self) -> Point {
        [[0; 9], self.f.enter(&[1]), [0; 9]]
    }
    /// The sum of any two points (a = -3 in the complete law of Bosma and Lenstra).
    fn add(&self, p: &Point, q: &Point) -> Point {
        let f = &self.f;
        let three = |a: &Fe| f.add(&f.add(a, a), a);
        let (xx, yy, zz) = (f.mul(&p[0], &q[0]), f.mul(&p[1], &q[1]), f.mul(&p[2], &q[2]));
        // X1 Y2 + X2 Y1 = (X1 + Y1)(X2 + Y2) - X1 X2 - Y1 Y2, and so on.
        let cross = |i: usize, j: usize, a: &Fe, b: &Fe| f.sub(&f.sub(&f.mul(&f.add(&p[i], &p[j]), &f.add(&q[i], &q[j])), a), b);
        let (xy, xz, yz) = (cross(0, 1, &xx, &yy), cross(0, 2, &xx, &zz), cross(1, 2, &yy, &zz));
        // s = a xz + 3 b zz; t = a xx + 3 b xz - a² zz; u = 3 xx + a zz
        let s = three(&f.sub(&f.mul(&self.b, &zz), &xz));
        let zz3 = three(&zz);
        let t = three(&f.sub(&f.sub(&f.mul(&self.b, &xz), &xx), &zz3));
        let u = f.sub(&three(&xx), &zz3);
        let (minus, plus) = (f.sub(&yy, &s), f.add(&yy, &s));
        [
            f.sub(&f.mul(&xy, &minus), &f.mul(&yz, &t)),
            f.add(&f.mul(&u, &t), &f.mul(&plus, &minus)),
            f.add(&f.mul(&yz, &plus), &f.mul(&xy, &u)),
        ]
    }
    fn times(&self, k: &[u64], p: &Point) -> Point {
        let mut table = vec![self.zero(), *p];
        for i in 2..16 {
            table.push(self.add(&table[i - 1], p));
        }
        let mut x = self.zero();
        for i in (0..self.n.limbs() * 16).rev() {
            for _ in 0..4 {
                x = self.add(&x, &x);
            }
            let d = (k.get(i / 16).copied().unwrap_or(0) >> (4 * (i % 16))) & 15;
            let mut t = table[0];
            for (j, v) in table.iter().enumerate() {
                let m = equal(j as u64, d);
                (0..3).for_each(|c| pick(&mut t[c], &v[c], m));
            }
            x = self.add(&x, &t);
        }
        x
    }
    /// x and y; `None` = the point at infinity.
    fn plain(&self, p: &Point) -> Option<(Vec<u64>, Vec<u64>)> {
        let f = &self.f;
        if is_zero(&p[2]) {
            return None;
        }
        let z = f.invert(&p[2]);
        Some((f.leave(&f.mul(&p[0], &z)), f.leave(&f.mul(&p[1], &z))))
    }
    /// A public key written as in SEC 1, section 2.3, short or long.
    fn point(&self, b: &[u8]) -> Option<Point> {
        let (f, n) = (&self.f, self.f.n());
        let x = read(b.get(1..1 + self.size)?, n);
        if x.len() > n || !less(&x, &f.f.m) {
            return None;
        }
        let x = f.enter(&x);
        // x³ - 3 x + b
        let three = f.enter(&[3]);
        let right = f.add(&f.mul(&x, &f.sub(&f.mul(&x, &x), &three)), &self.b);
        let y = match (b[0], b.len() - 1) {
            (4, len) if len == 2 * self.size => {
                let y = read(&b[1 + self.size..], n);
                if y.len() > n || !less(&y, &f.f.m) {
                    return None;
                }
                f.enter(&y)
            }
            (2 | 3, len) if len == self.size => {
                // All three primes are 3 modulo 4: a root is the power (p + 1) / 4.
                let mut e = f.f.m.clone();
                let top = add(&mut e, &[1]);
                for _ in 0..2 {
                    for i in 0..n {
                        e[i] = e[i] >> 1 | e.get(i + 1).copied().unwrap_or(top) << 63;
                    }
                }
                let y = f.pow(&right, &e);
                if f.leave(&y)[0] & 1 == (b[0] & 1) as u64 { y } else { f.sub(&[0; 9], &y) }
            }
            _ => return None,
        };
        (f.mul(&y, &y) == right).then_some([x, y, f.enter(&[1])])
    }
    fn long(&self, p: &Point) -> Option<Vec<u8>> {
        let (x, y) = self.plain(p)?;
        let mut out = vec![4];
        out.extend(write(&x, self.size));
        out.extend(write(&y, self.size));
        Some(out)
    }
    /// A private key: 0 < d < n.
    fn scalar(&self, d: &[u8]) -> Option<Vec<u64>> {
        let d = read(d, self.n.limbs());
        (less(&d, &self.n.m) && !is_zero(&d)).then_some(d)
    }
    /// The same public key, written the long way. `None` = not a point of the curve.
    pub fn check(&self, b: &[u8]) -> Option<Vec<u8>> {
        self.long(&self.point(b)?)
    }
    pub fn public(&self, d: &[u8]) -> Option<Vec<u8>> {
        self.long(&self.times(&self.scalar(d)?, &self.g))
    }
    /// A new private key, as long as the field.
    pub fn generate(&self, random: super::Random) -> Vec<u8> {
        loop {
            let mut v: Vec<u64> = (0..self.n.limbs()).map(|_| random()).collect();
            let top = bits(&self.n.m) % 64;
            if top != 0 {
                *v.last_mut().expect("limbs") &= (1 << top) - 1;
            }
            if less(&v, &self.n.m) && !is_zero(&v) {
                return write(&v, self.size);
            }
        }
    }
    /// The x of d · P.
    pub fn shared(&self, d: &[u8], public: &[u8]) -> Option<Vec<u8>> {
        let (x, _) = self.plain(&self.times(&self.scalar(d)?, &self.point(public)?))?;
        Some(write(&x, self.size))
    }
    /// The first bits of a digest, as many as n has; then modulo n.
    fn whole(&self, h: &[u8]) -> Vec<u64> {
        let have = bits(&self.n.m);
        let h = &h[..h.len().min(have.div_ceil(8))];
        // (No curve here needs a shift inside a byte: 521 bits are more than any digest has.)
        rem(&read(h, self.n.limbs()), &self.n.m)
    }
    pub fn sign(&self, kind: Kind, d: &[u8], data: &[u8]) -> Option<Vec<u8>> {
        let (n, d) = (&self.n, self.scalar(d)?);
        let h = digest(kind, &[data]);
        let z = self.whole(&h);
        let mut nonces = Nonces::new(kind, &write(&d, self.size), &write(&z, self.size));
        loop {
            let k = read(&nonces.next(bits(&n.m)), n.limbs());
            if !less(&k, &n.m) || is_zero(&k) {
                continue;
            }
            let (x, _) = self.plain(&self.times(&k, &self.g))?;
            let r = rem(&x, &n.m);
            let s = n.mul(&n.invert(&n.enter(&k)), &n.sum(&n.enter(&z), &n.mul(&n.enter(&r), &n.enter(&d))));
            let s = n.leave(&s);
            if is_zero(&r) || is_zero(&s) {
                continue;
            }
            let mut out = write(&r, self.size);
            out.extend(write(&s, self.size));
            return Some(out);
        }
    }
    pub fn verify(&self, kind: Kind, public: &[u8], data: &[u8], mark: &[u8]) -> bool {
        let n = &self.n;
        if mark.len() != 2 * self.size {
            return false;
        }
        let (Some(q), Some(r), Some(s)) = (self.point(public), self.scalar(&mark[..self.size]), self.scalar(&mark[self.size..])) else { return false };
        let w = n.invert(&n.enter(&s));
        let u = n.leave(&n.mul(&n.enter(&self.whole(&digest(kind, &[data]))), &w));
        let v = n.leave(&n.mul(&n.enter(&r), &w));
        let sum = self.add(&self.times(&u, &self.g), &self.times(&v, &q));
        self.plain(&sum).is_some_and(|(x, _)| rem(&x, &n.m) == r)
    }
}

/// The secret number of a signature, made from the key and the digest (RFC 6979, 3.2): no bad random source can
/// give the key away.
struct Nonces {
    kind: Kind,
    k: Vec<u8>,
    v: Vec<u8>,
    again: bool,
}
impl Nonces {
    fn new(kind: Kind, d: &[u8], z: &[u8]) -> Nonces {
        let n = kind.size();
        let mut me = Nonces { kind, k: vec![0; n], v: vec![1; n], again: false };
        for i in 0..2 {
            me.k = me.sum(&[&me.v, &[i], d, z]);
            me.v = me.sum(&[&me.v]);
        }
        me
    }
    fn sum(&self, parts: &[&[u8]]) -> Vec<u8> {
        Hmac::new(self.kind, &self.k).sum(parts)[..self.kind.size()].to_vec()
    }
    fn next(&mut self, size: usize) -> Vec<u8> {
        if self.again {
            self.k = self.sum(&[&self.v, &[0]]);
            self.v = self.sum(&[&self.v]);
        }
        self.again = true;
        let (len, mut t) = (size.div_ceil(8), Vec::new());
        while t.len() < len {
            self.v = self.sum(&[&self.v]);
            t.extend(&self.v);
        }
        t.truncate(len);
        // The first `size` bits.
        let shift = 8 * len - size;
        if shift > 0 {
            let mut c = 0u8;
            for x in t.iter_mut() {
                (*x, c) = (*x >> shift | c, *x << (8 - shift));
            }
        }
        t
    }
}

// ---- the curves over 2^255 - 19

fn field25519() -> Field {
    let m = [u64::MAX - 18, u64::MAX, u64::MAX, u64::MAX >> 1];
    Field { f: Mod::new(&m).expect("odd") }
}
fn little(b: &[u8]) -> Vec<u64> {
    read(&b.iter().rev().copied().collect::<Vec<u8>>(), 4)
}
fn little_out(a: &[u64]) -> Vec<u8> {
    write(a, 32).into_iter().rev().collect()
}

/// X25519 (RFC 7748, section 5). The result may be all zero: the caller looks.
pub fn x25519(k: &[u8], u: &[u8]) -> Option<Vec<u8>> {
    if k.len() != 32 || u.len() != 32 {
        return None;
    }
    let f = field25519();
    let mut k = k.to_vec();
    k[0] &= 248;
    k[31] = k[31] & 127 | 64;
    let mut u = u.to_vec();
    u[31] &= 127;
    let x1 = f.enter(&rem(&little(&u), &f.f.m));
    let one = f.enter(&[1]);
    let a24 = f.enter(&[121_665]);
    let (mut x2, mut z2, mut x3, mut z3, mut swap) = (one, [0; 9], x1, one, 0u64);
    let flip = |a: &mut Fe, b: &mut Fe, m: u64| {
        let t = *a;
        pick(a, b, m);
        pick(b, &t, m);
    };
    for i in (0..255).rev() {
        let bit = (k[i / 8] >> (i % 8) & 1) as u64;
        let m = (swap ^ bit).wrapping_neg();
        flip(&mut x2, &mut x3, m);
        flip(&mut z2, &mut z3, m);
        swap = bit;
        let (a, b) = (f.add(&x2, &z2), f.sub(&x2, &z2));
        let (aa, bb) = (f.mul(&a, &a), f.mul(&b, &b));
        let e = f.sub(&aa, &bb);
        let (da, cb) = (f.mul(&f.sub(&x3, &z3), &a), f.mul(&f.add(&x3, &z3), &b));
        let (s, d) = (f.add(&da, &cb), f.sub(&da, &cb));
        x3 = f.mul(&s, &s);
        z3 = f.mul(&x1, &f.mul(&d, &d));
        x2 = f.mul(&aa, &bb);
        z2 = f.mul(&e, &f.add(&aa, &f.mul(&a24, &e)));
    }
    let m = swap.wrapping_neg();
    flip(&mut x2, &mut x3, m);
    flip(&mut z2, &mut z3, m);
    Some(little_out(&f.leave(&f.mul(&x2, &f.invert(&z2)))))
}

/// X, Y, Z, T with x = X / Z, y = Y / Z, x y = T / Z.
type Wide = [Fe; 4];

/// -x² + y² = 1 + d x² y²
struct Edwards {
    f: Field,
    d: Fe,
    d2: Fe,
    /// Modulo the order of the base point.
    l: Mod,
}
impl Edwards {
    fn new() -> Edwards {
        let f = field25519();
        let d = f.sub(&[0; 9], &f.mul(&f.enter(&[121_665]), &f.invert(&f.enter(&[121_666]))));
        // 2^252 + 27742317777372353535851937790883648493
        let l = [0x5812_631a_5cf5_d3ed, 0x14de_f9de_a2f7_9cd6, 0, 1 << 60];
        Edwards { d, d2: f.add(&d, &d), l: Mod::new(&l).expect("odd"), f }
    }
    fn zero(&self) -> Wide {
        let one = self.f.enter(&[1]);
        [[0; 9], one, one, [0; 9]]
    }
    fn add(&self, p: &Wide, q: &Wide) -> Wide {
        let f = &self.f;
        let a = f.mul(&f.sub(&p[1], &p[0]), &f.sub(&q[1], &q[0]));
        let b = f.mul(&f.add(&p[1], &p[0]), &f.add(&q[1], &q[0]));
        let c = f.mul(&f.mul(&p[3], &q[3]), &self.d2);
        let d = f.mul(&f.add(&p[2], &p[2]), &q[2]);
        let (e, g, h, k) = (f.sub(&b, &a), f.sub(&d, &c), f.add(&d, &c), f.add(&b, &a));
        [f.mul(&e, &g), f.mul(&h, &k), f.mul(&g, &h), f.mul(&e, &k)]
    }
    fn times(&self, k: &[u64], p: &Wide) -> Wide {
        let mut table = vec![self.zero(), *p];
        for i in 2..16 {
            table.push(self.add(&table[i - 1], p));
        }
        let mut x = self.zero();
        for i in (0..64).rev() {
            for _ in 0..4 {
                x = self.add(&x, &x);
            }
            let d = (k.get(i / 16).copied().unwrap_or(0) >> (4 * (i % 16))) & 15;
            let mut t = table[0];
            for (j, v) in table.iter().enumerate() {
                let m = equal(j as u64, d);
                (0..4).for_each(|c| pick(&mut t[c], &v[c], m));
            }
            x = self.add(&x, &t);
        }
        x
    }
    fn write(&self, p: &Wide) -> Vec<u8> {
        let f = &self.f;
        let z = f.invert(&p[2]);
        let mut out = little_out(&f.leave(&f.mul(&p[1], &z)));
        out[31] |= ((f.leave(&f.mul(&p[0], &z))[0] & 1) << 7) as u8;
        out
    }
    /// RFC 8032, 5.1.3.
    fn read(&self, b: &[u8]) -> Option<Wide> {
        let f = &self.f;
        let sign = b.get(31)? >> 7;
        let mut y = b.to_vec();
        y[31] &= 127;
        let y = little(&y);
        if !less(&y, &f.f.m) {
            return None;
        }
        let (y, one) = (f.enter(&y), f.enter(&[1]));
        let yy = f.mul(&y, &y);
        let (u, v) = (f.sub(&yy, &one), f.add(&f.mul(&self.d, &yy), &one));
        // x = (u / v)^((p + 3) / 8), perhaps times the root of -1.
        let w = f.mul(&u, &f.invert(&v));
        let mut x = f.pow(&w, &[u64::MAX - 1, u64::MAX, u64::MAX, u64::MAX >> 4]);
        if f.mul(&x, &x) != w {
            x = f.mul(&x, &f.pow(&f.enter(&[2]), &[u64::MAX - 4, u64::MAX, u64::MAX, u64::MAX >> 3]));
            if f.mul(&x, &x) != w {
                return None;
            }
        }
        if is_zero(&x) && sign == 1 {
            return None;
        }
        if (f.leave(&x)[0] & 1) as u8 != sign {
            x = f.sub(&[0; 9], &x);
        }
        Some([x, y, one, f.mul(&x, &y)])
    }
    fn base(&self) -> Wide {
        // y = 4 / 5, x even.
        let y = self.f.leave(&self.f.mul(&self.f.enter(&[4]), &self.f.invert(&self.f.enter(&[5]))));
        self.read(&little_out(&y)).expect("the base point")
    }
    /// A digest of 64 bytes, modulo the order.
    fn whole(&self, parts: &[&[u8]]) -> Vec<u64> {
        let h: Vec<u8> = digest(Kind::Sha512, parts).into_iter().rev().collect();
        rem(&read(&h, 8), &self.l.m)
    }
}
/// The secret number and the prefix made from a private key.
fn expand(d: &[u8]) -> Option<(Vec<u64>, Vec<u8>)> {
    if d.len() != 32 {
        return None;
    }
    let mut h = digest(Kind::Sha512, &[d]);
    h[0] &= 248;
    h[31] = h[31] & 127 | 64;
    Some((little(&h[..32]), h[32..].to_vec()))
}
pub fn ed25519_public(d: &[u8]) -> Option<Vec<u8>> {
    let e = Edwards::new();
    Some(e.write(&e.times(&expand(d)?.0, &e.base())))
}
pub fn ed25519_sign(d: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (e, (s, prefix)) = (Edwards::new(), expand(d)?);
    let (g, l) = (e.base(), &e.l);
    let public = e.write(&e.times(&s, &g));
    let r = e.whole(&[&prefix, data]);
    let mut out = e.write(&e.times(&r, &g));
    let k = e.whole(&[&out, &public, data]);
    let sum = l.leave(&l.sum(&l.enter(&r), &l.mul(&l.enter(&k), &l.enter(&s))));
    out.extend(little_out(&sum));
    Some(out)
}
pub fn ed25519_verify(public: &[u8], data: &[u8], mark: &[u8]) -> bool {
    if public.len() != 32 || mark.len() != 64 {
        return false;
    }
    let e = Edwards::new();
    let s = little(&mark[32..]);
    let Some(a) = e.read(public) else { return false };
    // Points of small order would fit any message (Web Cryptography, "Ed25519", verify).
    let small = |p: &Wide| {
        let mut x = *p;
        (0..3).for_each(|_| x = e.add(&x, &x));
        is_zero(&x[0])
    };
    let Some(r) = e.read(&mark[..32]) else { return false };
    if !less(&s, &e.l.m) || small(&a) || small(&r) {
        return false;
    }
    let k = e.whole(&[&mark[..32], public, data]);
    // s B - k A must be R.
    let minus = [e.f.sub(&[0; 9], &a[0]), a[1], a[2], e.f.sub(&[0; 9], &a[3])];
    e.write(&e.add(&e.times(&s, &e.base()), &e.times(&k, &minus))) == mark[..32]
}
