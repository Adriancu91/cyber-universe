//! Sine and cosine without the standard library: reduced to |x| <= pi/4, then the Taylor series.

use core::f64::consts::FRAC_PI_2;

fn sin_small(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    let mut k = 1.0;
    for _ in 0..9 {
        term *= -x2 / ((k + 1.0) * (k + 2.0));
        sum += term;
        k += 2.0;
    }
    sum
}

fn cos_small(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    let mut k = 0.0;
    for _ in 0..9 {
        term *= -x2 / ((k + 1.0) * (k + 2.0));
        sum += term;
        k += 2.0;
    }
    sum
}

fn round(x: f64) -> f64 {
    let t = x as i64 as f64;
    let d = x - t;
    if d >= 0.5 {
        t + 1.0
    } else if d <= -0.5 {
        t - 1.0
    } else {
        t
    }
}

/// (sin x, cos x).
pub fn sin_cos(x: f64) -> (f64, f64) {
    if !x.is_finite() || x.abs() > 1e15 {
        return (0.0, 1.0);
    }
    let q = round(x / FRAC_PI_2);
    // Two parts of pi/2, so that the remainder stays exact for the sizes used here.
    let r = (x - q * 1.570_796_326_794_896_558) - q * 6.123_233_995_736_766e-17;
    let (s, c) = (sin_small(r), cos_small(r));
    match (q as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// Square root (0 for negative or NaN input).
pub fn sqrt(x: f64) -> f64 {
    if !(x > 0.0) {
        return 0.0;
    }
    if !x.is_finite() {
        return x;
    }
    let mut y = f64::from_bits((x.to_bits() >> 1) + (1023u64 << 51));
    for _ in 0..6 {
        y = 0.5 * (y + x / y);
    }
    y
}

/// Base-2 logarithm of a positive number (very negative for 0 or less).
pub fn log2(x: f64) -> f64 {
    if !(x > 0.0) {
        return -1.0e30;
    }
    if !x.is_finite() {
        return 1.0e30;
    }
    let mut x = x;
    let mut e = 0i32;
    if x < f64::MIN_POSITIVE {
        x *= 18_014_398_509_481_984.0; // 2^54
        e -= 54;
    }
    let bits = x.to_bits();
    e += ((bits >> 52) & 0x7FF) as i32 - 1023;
    let mut m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | (1023u64 << 52));
    if m > core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let mut term = t;
    let mut sum = 0.0;
    let mut k = 1.0;
    for _ in 0..12 {
        sum += term / k;
        term *= t2;
        k += 2.0;
    }
    e as f64 + 2.0 * sum / core::f64::consts::LN_2
}

/// Angle of the point (x, y) for x, y >= 0, between 0 and pi/2.
pub fn atan2_pos(y: f64, x: f64) -> f64 {
    let (y, x) = (y.abs(), x.abs());
    if !(x > 0.0) && !(y > 0.0) {
        return 0.0;
    }
    if !(x > 0.0) {
        return FRAC_PI_2;
    }
    if y > x {
        return FRAC_PI_2 - atan_unit(x / y);
    }
    atan_unit(y / x)
}

/// atan(z) for 0 <= z <= 1.
fn atan_unit(z: f64) -> f64 {
    let (base, w) = if z > 0.414_213_562_373_095 { (core::f64::consts::FRAC_PI_4, (z - 1.0) / (z + 1.0)) } else { (0.0, z) };
    let w2 = w * w;
    let mut term = w;
    let mut sum = 0.0;
    let mut k = 1.0;
    for i in 0..20 {
        sum += if i % 2 == 0 { term / k } else { -term / k };
        term *= w2;
        k += 2.0;
    }
    base + sum
}
