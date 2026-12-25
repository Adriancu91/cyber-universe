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
