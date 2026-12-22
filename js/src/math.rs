//! Elementary functions without a maths library: copied from `cyber-universe` `user/src/mate.rs` (commit
//! `f2f6806`, our own code, P6-TUF-17), lines 13-264; textbook methods (series, range reduction).
//! See PROVENIENTA.md.

#![allow(dead_code)]


pub const PI: f64 = core::f64::consts::PI;
const LN2: f64 = core::f64::consts::LN_2;
const LN10: f64 = core::f64::consts::LN_10;

pub fn sqrt(x: f64) -> f64 {
    if x < 0.0 {
        return f64::NAN;
    }
    // SAFETY: SSE2 is part of x86_64; the intrinsics only work on registers.
    unsafe {
        use core::arch::x86_64::{_mm_cvtsd_f64, _mm_set_sd, _mm_sqrt_sd};
        let v = _mm_set_sd(x);
        _mm_cvtsd_f64(_mm_sqrt_sd(v, v))
    }
}

pub fn floor(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 4.503_599_627_370_496e15 {
        return x; // already whole
    }
    let t = x as i64 as f64;
    if t > x { t - 1.0 } else { t }
}

pub fn ceil(x: f64) -> f64 {
    -floor(-x)
}

pub fn round(x: f64) -> f64 {
    if x < 0.0 { -floor(-x + 0.5) } else { floor(x + 0.5) }
}

/// 2^k for whole k (by the exponent bits; gives 0 or infinity outside the range).
fn pow2(k: i64) -> f64 {
    if k > 1023 {
        f64::INFINITY
    } else if k < -1074 {
        0.0
    } else if k < -1022 {
        f64::from_bits(1u64 << (k + 1074))
    } else {
        f64::from_bits(((k + 1023) as u64) << 52)
    }
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.8 {
        return f64::INFINITY;
    }
    if x < -745.2 {
        return 0.0;
    }
    let k = round(x / LN2);
    let r = x - k * LN2;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..30 {
        term *= r / n as f64;
        sum += term;
        if term.abs() < 1e-18 * sum.abs() {
            break;
        }
    }
    // Two steps so a k near the ends of the range does not overflow 2^k on its own.
    let half = (k / 2.0) as i64;
    sum * pow2(half) * pow2(k as i64 - half)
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
    let mut bits = x.to_bits();
    let mut k: i64 = ((bits >> 52) & 0x7FF) as i64;
    if k == 0 {
        // a subnormal: scale it up first
        let y = x * pow2(54);
        bits = y.to_bits();
        k = ((bits >> 52) & 0x7FF) as i64 - 54;
    }
    k -= 1023;
    let mut m = f64::from_bits((bits & !(0x7FFu64 << 52)) | (1023u64 << 52)); // in [1, 2)
    if m > core::f64::consts::SQRT_2 {
        m /= 2.0;
        k += 1;
    }
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let (mut term, mut sum) = (s, s);
    let mut n = 3.0;
    loop {
        term *= s2;
        let add = term / n;
        sum += add;
        if add.abs() < 1e-18 {
            break;
        }
        n += 2.0;
    }
    2.0 * sum + k as f64 * LN2
}

/// sin and cos of x in [-pi/4, pi/4].
fn sin_small(x: f64) -> f64 {
    let x2 = x * x;
    let (mut term, mut sum) = (x, x);
    for n in 1..14 {
        term *= -x2 / ((2 * n) as f64 * (2 * n + 1) as f64);
        sum += term;
    }
    sum
}

fn cos_small(x: f64) -> f64 {
    let x2 = x * x;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..14 {
        term *= -x2 / ((2 * n - 1) as f64 * (2 * n) as f64);
        sum += term;
    }
    sum
}

/// (quadrant 0..3, reduced angle in [-pi/4, pi/4]).
fn reduce(x: f64) -> (i64, f64) {
    let q = round(x / (PI / 2.0));
    // pi/2 in two parts, so the reduction keeps its precision for large arguments.
    const P1: f64 = 1.570_796_326_794_896_558;
    const P2: f64 = 6.123_233_995_736_766e-17;
    let r = (x - q * P1) - q * P2;
    ((q as i64).rem_euclid(4), r)
}

pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (q, r) = reduce(x);
    match q {
        0 => sin_small(r),
        1 => cos_small(r),
        2 => -sin_small(r),
        _ => -cos_small(r),
    }
}

pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (q, r) = reduce(x);
    match q {
        0 => cos_small(r),
        1 => -sin_small(r),
        2 => -cos_small(r),
        _ => sin_small(r),
    }
}

pub fn tan(x: f64) -> f64 {
    sin(x) / cos(x)
}

pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < 0.0 {
        return -atan(-x);
    }
    if x > 1.0 {
        return PI / 2.0 - atan(1.0 / x);
    }
    // Two halvings bring x under tan(pi/16) ~ 0.2, where the series is quick.
    let mut y = x;
    let mut scale = 1.0;
    for _ in 0..2 {
        y /= 1.0 + sqrt(1.0 + y * y);
        scale *= 2.0;
    }
    let y2 = y * y;
    let (mut term, mut sum) = (y, y);
    let mut n = 3.0;
    loop {
        term *= -y2;
        let add = term / n;
        sum += add;
        if add.abs() < 1e-19 {
            break;
        }
        n += 2.0;
    }
    scale * sum
}

pub fn asin(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    if x == 1.0 || x == -1.0 {
        return x * PI / 2.0;
    }
    atan(x / sqrt(1.0 - x * x))
}

pub fn acos(x: f64) -> f64 {
    PI / 2.0 - asin(x)
}

pub fn pow(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return 1.0;
    }
    if b == floor(b) && b.abs() < 1e15 {
        let mut n = b.abs() as u64;
        let (mut base, mut out) = (a, 1.0);
        while n > 0 {
            if n & 1 == 1 {
                out *= base;
            }
            base *= base;
            n >>= 1;
        }
        return if b < 0.0 { 1.0 / out } else { out };
    }
    if a < 0.0 {
        return f64::NAN;
    }
    if a == 0.0 {
        return if b > 0.0 { 0.0 } else { f64::INFINITY };
    }
    exp(b * ln(a))
}

/// Number::exponentiate (ECMA-262 6.1.6.1.3): the special cases first, then `pow`.
pub fn js_pow(base: f64, e: f64) -> f64 {
    if e.is_nan() {
        return f64::NAN;
    }
    if e == 0.0 {
        return 1.0;
    }
    if base.is_nan() {
        return f64::NAN;
    }
    let odd_int = e.is_finite() && floor(e) == e && (e.abs() < 9007199254740992.0) && (e.abs() as u64) % 2 == 1;
    if base == f64::INFINITY {
        return if e > 0.0 { f64::INFINITY } else { 0.0 };
    }
    if base == f64::NEG_INFINITY {
        return if e > 0.0 {
            if odd_int { f64::NEG_INFINITY } else { f64::INFINITY }
        } else if odd_int {
            -0.0
        } else {
            0.0
        };
    }
    if base == 0.0 {
        let neg = base.is_sign_negative();
        return if e > 0.0 {
            if neg && odd_int { -0.0 } else { 0.0 }
        } else if neg && odd_int {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    if e.is_infinite() {
        let a = base.abs();
        if a == 1.0 {
            return f64::NAN;
        }
        return if (a > 1.0) == (e > 0.0) { f64::INFINITY } else { 0.0 };
    }
    if base < 0.0 {
        if floor(e) != e {
            return f64::NAN;
        }
        let r = crate::exact::pow(-base, e);
        return if odd_int { -r } else { r };
    }
    crate::exact::pow(base, e)
}

/// The f64 methods `core` does not have without a maths library.
pub trait FloatExt {
    fn trunc(self) -> f64;
    fn fract(self) -> f64;
    fn floor(self) -> f64;
    fn rem_euclid(self, m: f64) -> f64;
}

impl FloatExt for f64 {
    fn trunc(self) -> f64 {
        if !self.is_finite() || self.abs() >= 4_503_599_627_370_496.0 {
            return self;
        }
        let t = self as i64 as f64;
        if t == 0.0 && self.is_sign_negative() { -0.0 } else { t }
    }
    fn fract(self) -> f64 {
        self - FloatExt::trunc(self)
    }
    fn floor(self) -> f64 {
        floor(self)
    }
    fn rem_euclid(self, m: f64) -> f64 {
        let r = self % m;
        if r < 0.0 { r + m.abs() } else { r }
    }
}
