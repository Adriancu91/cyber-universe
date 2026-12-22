//! The elementary functions with their last digit right: every value is worked out as the sum of two doubles ("double-double":
//! T. J. Dekker, "A floating-point technique for extending the available precision", 1971; D. Knuth, TAOCP 4.2.2), some 15 bits
//! more than a double holds at the least, and rounded once. Arguments are brought near a point of a table (`tools/gen_exact.py`),
//! there a short series is enough; big angles are brought down with the bits of 2/pi (M. Payne, R. Hanek, 1983).

pub use crate::exact_tables::D;
use crate::exact_tables::*;
use crate::math::sqrt;

// ---- sums of two doubles

#[inline]
fn two_sum(a: f64, b: f64) -> D {
    let s = a + b;
    let t = s - a;
    (s, (a - (s - t)) + (b - t))
}
/// The same for |a| >= |b|.
#[inline]
fn quick(a: f64, b: f64) -> D {
    let s = a + b;
    (s, b - (s - a))
}
#[inline]
fn halves(a: f64) -> D {
    let t = 134_217_729.0 * a;
    let h = t - (t - a);
    (h, a - h)
}
#[inline]
fn two_prod(a: f64, b: f64) -> D {
    let p = a * b;
    let ((ah, al), (bh, bl)) = (halves(a), halves(b));
    (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
}
#[inline]
fn add(a: D, b: D) -> D {
    let (s, t) = (two_sum(a.0, b.0), two_sum(a.1, b.1));
    let s = quick(s.0, s.1 + t.0);
    quick(s.0, s.1 + t.1)
}
#[inline]
fn add1(a: D, b: f64) -> D {
    let s = two_sum(a.0, b);
    quick(s.0, s.1 + a.1)
}
#[inline]
fn neg(a: D) -> D {
    (-a.0, -a.1)
}
#[inline]
fn mul(a: D, b: D) -> D {
    let p = two_prod(a.0, b.0);
    quick(p.0, p.1 + (a.0 * b.1 + a.1 * b.0))
}
#[inline]
fn mul1(a: D, b: f64) -> D {
    let p = two_prod(a.0, b);
    quick(p.0, p.1 + a.1 * b)
}
fn div(a: D, b: D) -> D {
    let q = a.0 / b.0;
    let r = add(a, neg(mul1(b, q)));
    let q2 = r.0 / b.0;
    let r = add(r, neg(mul1(b, q2)));
    let s = quick(q, q2);
    quick(s.0, s.1 + r.0 / b.0)
}
fn root(a: D) -> D {
    if a.0 <= 0.0 {
        return (0.0, 0.0);
    }
    let s = sqrt(a.0);
    let r = add(a, neg(two_prod(s, s)));
    quick(s, r.0 / (2.0 * s))
}

fn pow2(k: i64) -> f64 {
    f64::from_bits(((k + 1023) as u64) << 52)
}
/// (a.0 + a.1) * 2^k, rounded once; `a` is between 0.9 and 4.
fn scaled(a: D, k: i64) -> f64 {
    if k > 1030 {
        return f64::INFINITY;
    }
    if k > 1000 {
        return (a.0 + a.1) * pow2(k - 100) * pow2(100);
    }
    if k > -1022 || (k == -1022 && a.0 >= 1.0) {
        return (a.0 + a.1) * pow2(k);
    }
    if k < -1080 {
        return 0.0;
    }
    // The last digit of the smallest doubles is worth 2^-1074: rounded there, 2^1000 times bigger.
    let (h, l, big) = (a.0 * pow2(k + 1000), a.1 * pow2(k + 1000), pow2(-22));
    let s = two_sum(big, h);
    ((s.0 + (s.1 + l)) - big) * pow2(-1000)
}

// ---- e^x

/// e^r - 1 for |r| < 0.011.
#[inline]
fn expm1_near(r: D) -> D {
    let x = r.0;
    let tail = x * x * x * (1.0 / 6.0 + x * (1.0 / 24.0 + x * (1.0 / 120.0 + x * (1.0 / 720.0 + x * (1.0 / 5040.0 + x / 40320.0)))));
    let q = mul(r, r);
    add(r, quick(0.5 * q.0, 0.5 * q.1 + tail))
}
/// e^x = the result * 2^k, for |x| < 800.
fn exp2(x: D) -> (D, i64) {
    let n = round_even(x.0 * 46.166_241_308_446_83);
    let r = add(two_sum(x.0, -n * LN2_32_A), add((x.1, 0.0), neg(mul1(LN2_32_B, n))));
    let (n, t) = (n as i64, EXP[(n as i64 & 31) as usize]);
    (add(t, mul(t, expm1_near(r))), n >> 5)
}
/// e^x - 1 for |x| < 60.
fn expm1_d(x: D) -> D {
    if x.0.abs() < 0.0105 {
        return expm1_near(x);
    }
    let (e, k) = exp2(x);
    let s = if k < -1000 { 0.0 } else { pow2(k) };
    add1((e.0 * s, e.1 * s), -1.0)
}
fn round_even(x: f64) -> f64 {
    const C: f64 = 6_755_399_441_055_744.0;
    (x + C) - C
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 710.0 {
        return f64::INFINITY;
    }
    if x < -746.0 {
        return 0.0;
    }
    if x.abs() < 1e-17 {
        return 1.0 + x;
    }
    let (e, k) = exp2((x, 0.0));
    scaled(e, k)
}
pub fn expm1(x: f64) -> f64 {
    if x.is_nan() || x.abs() < 1e-17 {
        return x;
    }
    if x > 50.0 {
        return exp(x);
    }
    if x < -50.0 {
        return -1.0;
    }
    let e = expm1_d((x, 0.0));
    e.0 + e.1
}

// ---- logarithms

/// ln(1 + r) for |r| < 2^-6.
#[inline]
fn ln_near(r: D) -> D {
    let x = r.0;
    let p = -0.25 + x * (0.2 - x * (1.0 / 6.0 - x * (1.0 / 7.0 - x * (0.125 - x * (1.0 / 9.0 - x * (0.1 - x * (1.0 / 11.0 - x / 12.0)))))));
    let inner = add1(mul(r, THIRD), -0.5);
    let inner = quick(inner.0, inner.1 + x * x * p);
    add(r, mul(mul(r, r), inner))
}
/// ln x for a finite x > 0.
fn ln_d(x: f64) -> D {
    let (x, less) = if x < f64::MIN_POSITIVE { (x * pow2(60), 60) } else { (x, 0) };
    let (b, i) = (x.to_bits(), (x.to_bits() >> 45) as usize & 127);
    let half = i >= 53;
    let e = (b >> 52) as i64 - 1023 - less + half as i64;
    let m = f64::from_bits((b & ((1 << 52) - 1)) | if half { 1022 << 52 } else { 1023 << 52 });
    let p = two_prod(m, INV[i]);
    let s = two_sum(p.0, -1.0);
    let l = ln_near(quick(s.0, s.1 + p.1));
    if e == 0 && INV[i] == 1.0 {
        return l;
    }
    let e = e as f64;
    add(add(two_sum(e * LN2_A, LOG[i].0), (LOG[i].1, 0.0)), add(mul1(LN2_B, e), l))
}
/// ln of a sum of two.
fn ln_dd(x: D) -> D {
    add1(ln_d(x.0), x.1 / x.0)
}
/// ln(1 + u) for u > -1.
fn ln1p_d(u: D) -> D {
    let x = u.0;
    if x.abs() < 0.0078 {
        return ln_near(u);
    }
    let s = two_sum(1.0, x);
    ln_dd(quick(s.0, s.1 + u.1))
}

pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let l = ln_d(x);
    l.0 + l.1
}
fn by(x: f64, c: D) -> f64 {
    let l = ln(x);
    if !l.is_finite() {
        return l;
    }
    let l = mul(ln_d(x), c);
    l.0 + l.1
}
pub fn log2(x: f64) -> f64 {
    by(x, INV_LN2)
}
pub fn log10(x: f64) -> f64 {
    by(x, INV_LN10)
}
pub fn log1p(x: f64) -> f64 {
    if x.is_nan() || x < -1.0 {
        return f64::NAN;
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }
    if x.abs() < 1e-17 || x.is_infinite() {
        return x;
    }
    let l = ln1p_d((x, 0.0));
    l.0 + l.1
}

// ---- powers

/// a^b for a finite a > 0 and a finite b.
pub fn pow(a: f64, b: f64) -> f64 {
    if b == 2.0 {
        return a * a;
    }
    if b == 1.0 || a == 1.0 || b == 0.0 {
        return if b == 1.0 { a } else { 1.0 };
    }
    if b == 0.5 {
        return sqrt(a);
    }
    if b == -1.0 {
        return 1.0 / a;
    }
    let l = ln_d(a);
    let about = l.0 * b;
    if about > 710.0 {
        return f64::INFINITY;
    }
    if about < -746.0 {
        return 0.0;
    }
    if about.abs() < 1e-17 {
        return 1.0 + about;
    }
    // Small whole powers by products: a value that falls right between two doubles is rounded as it should.
    if b.abs() <= 32.0 && b as i64 as f64 == b && about.abs() < 600.0 && l.0.abs() < 300.0 {
        let (mut n, mut x, mut out) = (b.abs() as u32, (a, 0.0), (1.0, 0.0));
        loop {
            if n & 1 == 1 {
                out = mul(out, x);
            }
            n >>= 1;
            if n == 0 {
                break;
            }
            x = mul(x, x);
        }
        let r = if b < 0.0 { div((1.0, 0.0), out) } else { out };
        return r.0 + r.1;
    }
    let (e, k) = exp2(mul1(l, b));
    scaled(e, k)
}
pub fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let (e, k) = exp2(mul(ln_d(x.abs()), THIRD));
    let r = scaled(e, k);
    if x < 0.0 { -r } else { r }
}
pub fn hypot(vals: &[f64]) -> f64 {
    if vals.iter().any(|v| v.is_infinite()) {
        return f64::INFINITY;
    }
    if vals.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let m = vals.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    if m == 0.0 {
        return 0.0;
    }
    // (The biggest is brought near 1, so that no square is lost.)
    let e = if m < f64::MIN_POSITIVE { -1074 } else { (m.to_bits() >> 52) as i64 - 1023 };
    let near = |v: f64| if e < -1000 { v * pow2(1000) * pow2((-e - 1000).min(1000)) } else { v * pow2(-e) };
    let sum = vals.iter().fold((0.0, 0.0), |s, v| add(s, two_prod(near(*v), near(*v))));
    let r = root(sum);
    // (With a million of them the root is no longer near 1.)
    if r.0 < 4.0 { scaled(r, e) } else { (r.0 + r.1) * pow2((e / 2).max(-1022)) * pow2((e - e / 2).max(-1022)) }
}

// ---- angles

/// x = q * pi/2 + r, |r| <= pi/4 (a little more at the edge); q modulo 4.
fn reduce(x: f64) -> (u32, D) {
    let a = x.abs();
    if a < 0.785 {
        return (0, (x, 0.0));
    }
    if a > 1_000_000.0 {
        let (q, r) = reduce_big(a);
        return if x < 0.0 { (q.wrapping_neg() & 3, neg(r)) } else { (q, r) };
    }
    let n = round_even(x * core::f64::consts::FRAC_2_PI);
    let mut r = (x - n * HALF_PI_PARTS[0], 0.0);
    for p in &HALF_PI_PARTS[1..5] {
        r = add(r, (-n * p, 0.0));
    }
    (n as i64 as u32 & 3, add(r, neg(two_prod(n, HALF_PI_PARTS[5]))))
}
/// The same for a > 2^19, with as many bits of 2/pi as it needs.
fn reduce_big(a: f64) -> (u32, D) {
    let b = a.to_bits();
    let (m, e) = ((b & ((1 << 52) - 1)) | (1 << 52), (b >> 52) as i64 - 1075);
    // a * 2/pi = m * 2^e * 0.TWO_OVER_PI: the bits before place `from` give only whole turns.
    let from = (e - 2).max(0) as usize;
    let mut window = [0u64; 5];
    for (i, w) in window.iter_mut().enumerate() {
        let (j, s) = (from / 64 + i, from % 64);
        let at = |j: usize| TWO_OVER_PI.get(j).copied().unwrap_or(0);
        *w = if s == 0 { at(j) } else { at(j) << s | at(j + 1) >> (64 - s) };
    }
    // (Lowest word first.)
    let (mut product, mut carry) = ([0u64; 6], 0u128);
    for i in 0..5 {
        let t = window[4 - i] as u128 * m as u128 + carry;
        product[i] = t as u64;
        carry = t >> 64;
    }
    product[5] = carry as u64;
    // Its value is product * 2^(e - from - 320); moved so that the two highest bits of word 4 are the quarter turns.
    let right = (from as i64 - e + 2) as u32;
    if right > 0 {
        for i in 0..5 {
            product[i] = product[i] >> right | product[i + 1] << (64 - right);
        }
    }
    let mut f = [product[0], product[1], product[2], product[3], product[4]];
    let mut q = (f[4] >> 62) as u32;
    // The rest, below 1, in units of 2^-318; above a half = a little before the next quarter.
    f[4] &= (1 << 62) - 1;
    let minus = f[4] >> 61 == 1;
    if minus {
        q = (q + 1) & 3;
        let mut c = true;
        for w in &mut f {
            let (v, o) = (!*w).overflowing_add(c as u64);
            (*w, c) = (v, o);
        }
        f[4] &= (1 << 62) - 1;
    }
    let top = (0..5).rev().find(|i| f[*i] != 0).unwrap_or(0);
    let zeros = f[top].leading_zeros() as i64;
    let word = |i: i64| if i < 0 { 0 } else { f[i as usize] };
    let at = |k: i64| { let i = top as i64 - k; if zeros == 0 { word(i) } else { word(i) << zeros | word(i - 1) >> (64 - zeros) } };
    // 106 bits, as two doubles of 53.
    let (w0, w1) = (at(0), at(1));
    let (h, l) = ((w0 >> 11) as f64, ((w0 & 2047) << 42 | w1 >> 22) as f64);
    let place = top as i64 * 64 - zeros - 318 + 64;
    let r = quick(h * pow2(place - 53), l * pow2(place - 106));
    let r = mul(r, HALF_PI);
    (q, if minus { neg(r) } else { r })
}
/// sin and cos of r, |r| < 0.8.
fn both(r: D) -> (D, D) {
    let minus = r.0 < 0.0;
    let r = if minus { neg(r) } else { r };
    let j = round_even(r.0 * 32.0);
    let h = add1(r, -j / 32.0);
    let (x, x2) = (h.0, h.0 * h.0);
    let s = quick(h.0, h.1 + x * x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 / 362_880.0))));
    let q = mul(h, h);
    // (cos - 1)
    let c = quick(-0.5 * q.0, -0.5 * q.1 + x2 * x2 * (1.0 / 24.0 + x2 * (-1.0 / 720.0 + x2 * (1.0 / 40320.0 - x2 / 3_628_800.0))));
    let (sj, cj) = (SIN[j as usize], COS[j as usize]);
    if j == 0.0 {
        return (if minus { neg(s) } else { s }, add1(c, 1.0));
    }
    let sn = add(sj, add(mul(cj, s), mul(sj, c)));
    let cs = add(cj, add(mul(cj, c), neg(mul(sj, s))));
    (if minus { neg(sn) } else { sn }, cs)
}

pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    if x.abs() < 1e-9 {
        return x - x * x * x / 6.0;
    }
    let (q, r) = reduce(x);
    let (s, c) = both(r);
    let v = if q & 1 == 0 { s } else { c };
    if q & 2 == 0 { v.0 + v.1 } else { -(v.0 + v.1) }
}
pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (q, r) = reduce(x);
    let (s, c) = both(r);
    let v = if q & 1 == 0 { c } else { s };
    if q == 0 || q == 3 { v.0 + v.1 } else { -(v.0 + v.1) }
}
pub fn tan(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    if x.abs() < 1e-9 {
        return x + x * x * x / 3.0;
    }
    let (q, r) = reduce(x);
    let (s, c) = both(r);
    let v = if q & 1 == 0 { div(s, c) } else { neg(div(c, s)) };
    v.0 + v.1
}
/// atan t for t >= 0.
fn atan_d(t: D) -> D {
    if t.0 > 1.0 {
        return add(HALF_PI, neg(atan_d(div((1.0, 0.0), t))));
    }
    let j = round_even(t.0 * 32.0);
    let c = j / 32.0;
    let u = if j == 0.0 { t } else { div(add1(t, -c), add1(mul1(t, c), 1.0)) };
    let (x, x2) = (u.0, u.0 * u.0);
    let a = quick(u.0, u.1 + x * x2 * (-1.0 / 3.0 + x2 * (0.2 + x2 * (-1.0 / 7.0 + x2 * (1.0 / 9.0 + x2 * (-1.0 / 11.0 + x2 / 13.0))))));
    if j == 0.0 { a } else { add(ATAN[j as usize], a) }
}
pub fn atan(x: f64) -> f64 {
    if x.is_nan() || x.abs() < 1e-9 {
        return x - x * x * x / 3.0;
    }
    let a = x.abs();
    let r = if a > 1e18 { HALF_PI } else { atan_d((a, 0.0)) };
    let r = r.0 + r.1;
    if x < 0.0 { -r } else { r }
}
/// The angle of (x, y), both finite and not zero.
pub fn atan2(y: f64, x: f64) -> f64 {
    let (a, b) = (y.abs(), x.abs());
    let sign = |v: f64| if y < 0.0 { -v } else { v };
    let (less, more) = if a > b { (b, a) } else { (a, b) };
    let part = less / more;
    // (So small that it is its own tangent.)
    if a <= b && x > 0.0 && part < 1e-9 {
        return if part < 1e-290 { sign(part) } else { sign(part - part * part * part / 3.0) };
    }
    let q = if part < 1e-200 {
        (part, 0.0)
    } else {
        let s = if more > 1e150 { pow2(-700) } else if more < 1e-100 { pow2(600) } else { 1.0 };
        div((less * s, 0.0), (more * s, 0.0))
    };
    let t = atan_d(q);
    let t = if a > b { add(HALF_PI, neg(t)) } else { t };
    let t = if x < 0.0 { add(PI, neg(t)) } else { t };
    sign(t.0 + t.1)
}
pub fn asin(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    if x.abs() < 1e-9 {
        return x + x * x * x / 6.0;
    }
    let a = x.abs();
    let w = root(mul(two_sum(1.0, -a), two_sum(1.0, a)));
    let r = if a == 1.0 { HALF_PI } else { atan_d(div((a, 0.0), w)) };
    let r = r.0 + r.1;
    if x < 0.0 { -r } else { r }
}
pub fn acos(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x.abs() < 1e-17 {
        return HALF_PI.0;
    }
    let a = x.abs();
    let t = atan_d(div(root(mul(two_sum(1.0, -a), two_sum(1.0, a))), (a, 0.0)));
    let t = if x < 0.0 { add(PI, neg(t)) } else { t };
    t.0 + t.1
}

// ---- hyperbolic functions

pub fn sinh(x: f64) -> f64 {
    if x.abs() < 1e-9 || !x.is_finite() {
        return x + x * x * x / 6.0;
    }
    let a = x.abs();
    let r = if a > 40.0 {
        big_half(a)
    } else {
        let e = expm1_d((a, 0.0));
        let s = add(e, div(e, add1(e, 1.0)));
        0.5 * (s.0 + s.1)
    };
    if x < 0.0 { -r } else { r }
}
/// e^a / 2.
fn big_half(a: f64) -> f64 {
    if a > 711.0 {
        return f64::INFINITY;
    }
    let (e, k) = exp2((a, 0.0));
    scaled(e, k - 1)
}
pub fn cosh(x: f64) -> f64 {
    if !x.is_finite() {
        return x.abs();
    }
    let a = x.abs();
    if a > 40.0 {
        return big_half(a);
    }
    let e = add1(expm1_d((a, 0.0)), 1.0);
    let s = add(e, div((1.0, 0.0), e));
    0.5 * (s.0 + s.1)
}
pub fn tanh(x: f64) -> f64 {
    if x.is_nan() || x.abs() < 1e-9 {
        return x - x * x * x / 3.0;
    }
    let a = x.abs();
    let r = if a > 22.0 {
        (1.0, 0.0)
    } else {
        let e = expm1_d((2.0 * a, 0.0));
        div(e, add1(e, 2.0))
    };
    let r = r.0 + r.1;
    if x < 0.0 { -r } else { r }
}
pub fn asinh(x: f64) -> f64 {
    if !x.is_finite() || x.abs() < 1e-9 {
        return if x.is_finite() { x - x * x * x / 6.0 } else { x };
    }
    let a = x.abs();
    let r = if a > 1e10 {
        add(ln_d(a), LN2)
    } else {
        let s = two_prod(a, a);
        ln1p_d(add1(div(s, add1(root(add1(s, 1.0)), 1.0)), a))
    };
    let r = r.0 + r.1;
    if x < 0.0 { -r } else { r }
}
pub fn acosh(x: f64) -> f64 {
    if x.is_nan() || x < 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x.is_infinite() {
        return x;
    }
    let r = if x > 1e10 {
        add(ln_d(x), LN2)
    } else {
        let t = two_sum(x, -1.0);
        ln1p_d(add(t, root(mul(t, add1(t, 2.0)))))
    };
    r.0 + r.1
}
pub fn atanh(x: f64) -> f64 {
    if x.is_nan() || x.abs() > 1.0 {
        return f64::NAN;
    }
    if x.abs() == 1.0 {
        return x / 0.0;
    }
    if x.abs() < 1e-9 {
        return x + x * x * x / 3.0;
    }
    let a = x.abs();
    let l = ln1p_d(div((2.0 * a, 0.0), two_sum(1.0, -a)));
    let r = 0.5 * (l.0 + l.1);
    if x < 0.0 { -r } else { r }
}

/// The right values, worked out with a library of great precision (`mpmath`; the whole measure: `tools/masoara_exact.py`).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_digit() {
        let all: &[(&str, f64, f64)] = include!("exact_probe.in");
        for &(f, x, want) in all {
            let got = match f {
                "sin" => sin(x), "cos" => cos(x), "tan" => tan(x), "atan" => atan(x), "asin" => asin(x), "acos" => acos(x), "exp" => exp(x), "expm1" => expm1(x), "log" => ln(x), "log2" => log2(x),
                "log10" => log10(x), "log1p" => log1p(x), "sinh" => sinh(x), "cosh" => cosh(x), "tanh" => tanh(x), "asinh" => asinh(x), "acosh" => acosh(x), "atanh" => atanh(x), _ => cbrt(x),
            };
            assert_eq!(got.to_bits(), want.to_bits(), "{f}({x:?}) = {got:?}, not {want:?}");
        }
        assert_eq!((pow(134_217_729.0, 2.0), pow(10.0, 308.0), pow(10.0, -5.0), pow(2.0, -1074.0), pow(1.000_000_1, 1e7)), (18_014_398_777_917_440.0, 1e308, 1e-5, 5e-324, 2.7182816941320818));
        assert_eq!((hypot(&[3.0, 4.0]), hypot(&[3e300, 4e300]), hypot(&[3e-320, 4e-320]), hypot(&[1.0; 100])), (5.0, 5e300, 5e-320, 10.0));
        assert_eq!((atan2(1e-320, 1.0), atan2(1e-320, -1.0), atan2(3e300, 3e300), atan2(-1.0, 1e-320)), (1e-320, core::f64::consts::PI, core::f64::consts::FRAC_PI_4, -core::f64::consts::FRAC_PI_2));
    }
}
