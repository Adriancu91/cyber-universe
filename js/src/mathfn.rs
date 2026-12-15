//! The rest of the Math object (ECMA-262 21.3.2): the special values of each function from the standard,
//! the values themselves from the elementary functions in `math.rs` (series, range reduction).

use crate::math;
use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

const LN2: f64 = core::f64::consts::LN_2;
const LN10: f64 = core::f64::consts::LN_10;
const PI: f64 = core::f64::consts::PI;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

pub fn expm1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        return x;
    }
    if x.abs() < 0.5 {
        let (mut term, mut sum) = (x, x);
        for n in 2..40 {
            term *= x / n as f64;
            sum += term;
            if term.abs() < 1e-18 * sum.abs() {
                break;
            }
        }
        return sum;
    }
    math::exp(x) - 1.0
}

pub fn log1p(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        return x;
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }
    if x < -1.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return x;
    }
    let u = 1.0 + x;
    if u == 1.0 {
        return x;
    }
    math::ln(u) * x / (u - 1.0)
}

fn log2(x: f64) -> f64 {
    if x > 0.0 && x.is_finite() {
        let bits = x.to_bits();
        if bits & ((1u64 << 52) - 1) == 0 && (bits >> 52) != 0 {
            return ((bits >> 52) as i64 - 1023) as f64;
        }
    }
    math::ln(x) / LN2
}

fn log10(x: f64) -> f64 {
    let r = math::ln(x) / LN10;
    if r.is_finite() {
        let k = math::round(r);
        if (k - r).abs() < 1e-9 && k.abs() <= 22.0 && math::pow(10.0, k) == x {
            return k;
        }
    }
    r
}

fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    let mut r = math::exp(math::ln(a) / 3.0);
    for _ in 0..3 {
        r -= (r * r * r - a) / (3.0 * r * r);
    }
    let rr = math::round(r);
    if rr * rr * rr == a {
        r = rr;
    }
    if x < 0.0 { -r } else { r }
}

fn sinh(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    if x.abs() < 1.0 {
        let e = expm1(x);
        return (e - (-e / (e + 1.0))) / 2.0;
    }
    let e = math::exp(x.abs() - LN2);
    let r = e - 0.25 / e;
    if x < 0.0 { -r } else { r }
}

fn cosh(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    if x == 0.0 {
        return 1.0;
    }
    let e = math::exp(x.abs() - LN2);
    e + 0.25 / e
}

fn tanh(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        return x;
    }
    if x > 22.0 {
        return 1.0;
    }
    if x < -22.0 {
        return -1.0;
    }
    let e = expm1(2.0 * x);
    e / (e + 2.0)
}

fn asinh(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    let r = if a > 1e8 { math::ln(a) + LN2 } else { log1p(a + a * a / (1.0 + math::sqrt(1.0 + a * a))) };
    if x < 0.0 { -r } else { r }
}

fn acosh(x: f64) -> f64 {
    if x.is_nan() || x < 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x.is_infinite() {
        return x;
    }
    if x > 1e8 {
        return math::ln(x) + LN2;
    }
    let t = x - 1.0;
    log1p(t + math::sqrt(2.0 * t + t * t))
}

fn atanh(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        return x;
    }
    if x.abs() > 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return f64::INFINITY;
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }
    0.5 * log1p(2.0 * x / (1.0 - x))
}

/// Math.atan2 (21.3.2.8), with the sign rules for zeros and infinities.
pub fn atan2(y: f64, x: f64) -> f64 {
    if y.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    let yneg = y.is_sign_negative();
    let sgn = |v: f64| if yneg { -v } else { v };
    if y.is_infinite() {
        if x == f64::INFINITY {
            return sgn(PI / 4.0);
        }
        if x == f64::NEG_INFINITY {
            return sgn(3.0 * PI / 4.0);
        }
        return sgn(PI / 2.0);
    }
    if x == f64::INFINITY {
        return sgn(0.0);
    }
    if x == f64::NEG_INFINITY {
        return sgn(PI);
    }
    if y == 0.0 {
        if x > 0.0 || (x == 0.0 && !x.is_sign_negative()) {
            return y;
        }
        return sgn(PI);
    }
    if x == 0.0 {
        return sgn(PI / 2.0);
    }
    let r = math::atan(y / x);
    if x > 0.0 {
        r
    } else if y > 0.0 {
        r + PI
    } else {
        r - PI
    }
}

fn hypot(vals: &[f64]) -> f64 {
    if vals.iter().any(|v| v.is_infinite()) {
        return f64::INFINITY;
    }
    if vals.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let m = vals.iter().fold(0.0f64, |a, v| if v.abs() > a { v.abs() } else { a });
    if m == 0.0 {
        return 0.0;
    }
    // Scaled sum of squares with compensation.
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for v in vals {
        let s = v / m;
        let y = s * s - comp;
        let t = sum + y;
        comp = (t - sum) - y;
        sum = t;
    }
    math::sqrt(sum) * m
}

fn num(vm: &mut Vm, args: &[Value]) -> Res<f64> {
    vm.to_number(&arg(args, 0))
}

macro_rules! unary {
    ($name:ident, $f:expr) => {
        pub fn $name(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
            let x = num(vm, args)?;
            let f: fn(f64) -> f64 = $f;
            Ok(Value::Num(f(x)))
        }
    };
}

unary!(m_acos, |x| if x == 1.0 { 0.0 } else { math::acos(x) });
unary!(m_acosh, acosh);
unary!(m_asin, |x| if x == 0.0 { x } else { math::asin(x) });
unary!(m_asinh, asinh);
unary!(m_atan, |x| if x == 0.0 { x } else { math::atan(x) });
unary!(m_atanh, atanh);
unary!(m_cbrt, cbrt);
unary!(m_cos, |x| if x == 0.0 { 1.0 } else { math::cos(x) });
unary!(m_cosh, cosh);
unary!(m_exp, |x| if x == f64::NEG_INFINITY { 0.0 } else { math::exp(x) });
unary!(m_expm1, |x| if x == f64::NEG_INFINITY { -1.0 } else if x == f64::INFINITY { x } else { expm1(x) });
unary!(m_fround, |x| x as f32 as f64);
unary!(m_log, math::ln);
unary!(m_log1p, log1p);
unary!(m_log10, log10);
unary!(m_log2, log2);
unary!(m_sin, |x| if x == 0.0 { x } else { math::sin(x) });
unary!(m_sinh, sinh);
unary!(m_tan, |x| if x == 0.0 { x } else { math::tan(x) });
unary!(m_tanh, tanh);

pub fn m_atan2(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let y = vm.to_number(&arg(args, 0))?;
    let x = vm.to_number(&arg(args, 1))?;
    Ok(Value::Num(atan2(y, x)))
}

pub fn m_clz32(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num(vm, args)?;
    Ok(Value::Num(to_uint32(x).leading_zeros() as f64))
}

pub fn m_imul(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let a = to_uint32(vm.to_number(&arg(args, 0))?);
    let b = to_uint32(vm.to_number(&arg(args, 1))?);
    Ok(Value::Num(a.wrapping_mul(b) as i32 as f64))
}

pub fn m_hypot(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut v = Vec::with_capacity(args.len());
    for a in args {
        v.push(vm.to_number(a)?);
    }
    Ok(Value::Num(hypot(&v)))
}

/// Math.sumPrecise (proposal tested by test262): the exactly rounded sum of an iterable of Numbers.
pub fn m_sum_precise(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let items = arg(args, 0);
    if items.is_nullish() {
        return vm.type_error("Math.sumPrecise requires an iterable");
    }
    let (it, next) = vm.get_iterator(&items)?;
    let mut vals: Vec<f64> = Vec::new();
    let mut count: u64 = 0;
    while let Some(x) = vm.iter_step(&it, &next)? {
        vm.charge()?;
        count += 1;
        if count >= 1u64 << 53 {
            let e = vm.make_error("RangeError", "too many values");
            let _ = vm.iter_close(&it);
            return Err(e);
        }
        let Value::Num(n) = x else {
            let e = vm.make_error("TypeError", "Math.sumPrecise: value is not a Number");
            let _ = vm.iter_close(&it);
            return Err(e);
        };
        vals.push(n);
    }
    Ok(Value::Num(sum_precise(&vals)))
}

/// Exact sum of doubles, rounded once (special values first, then a big fixed-point accumulator).
fn sum_precise(vals: &[f64]) -> f64 {
    let mut pos_inf = false;
    let mut neg_inf = false;
    let mut nan = false;
    let mut all_neg_zero = true;
    for v in vals {
        if v.is_nan() {
            nan = true;
        } else if *v == f64::INFINITY {
            pos_inf = true;
        } else if *v == f64::NEG_INFINITY {
            neg_inf = true;
        }
        if !(*v == 0.0 && v.is_sign_negative()) {
            all_neg_zero = false;
        }
    }
    if nan || (pos_inf && neg_inf) {
        return f64::NAN;
    }
    if pos_inf {
        return f64::INFINITY;
    }
    if neg_inf {
        return f64::NEG_INFINITY;
    }
    if all_neg_zero {
        return -0.0;
    }
    // Fixed point: value = acc * 2^-1074, acc as a signed big integer in 32-bit limbs (2^1024 * 2^1074 needs
    // 2098 bits; with up to 2^53 terms, 2160 bits are enough).
    const LIMBS: usize = 70;
    let mut acc = [0i64; LIMBS];
    for v in vals {
        if *v == 0.0 {
            continue;
        }
        let bits = v.to_bits();
        let e = ((bits >> 52) & 0x7ff) as i64;
        let mut m = bits & ((1u64 << 52) - 1);
        let shift = if e == 0 { 0 } else {
            m |= 1 << 52;
            e - 1
        };
        // value = m * 2^(shift - 1074 + 1074) in units of 2^-1074 => m << shift
        let neg = v.is_sign_negative();
        let limb = (shift / 32) as usize;
        let off = shift % 32;
        let wide = (m as u128) << off;
        for k in 0..3 {
            let part = ((wide >> (32 * k)) & 0xffff_ffff) as i64;
            if limb + k < LIMBS {
                if neg {
                    acc[limb + k] -= part;
                } else {
                    acc[limb + k] += part;
                }
            }
        }
        // normalize occasionally to keep limbs small
        for i in 0..LIMBS - 1 {
            let carry = acc[i] >> 32;
            acc[i] -= carry << 32;
            acc[i + 1] += carry;
        }
    }
    // Sign and magnitude.
    let neg = acc[LIMBS - 1] < 0;
    if neg {
        for x in acc.iter_mut() {
            *x = -*x;
        }
        for i in 0..LIMBS - 1 {
            let carry = acc[i] >> 32;
            acc[i] -= carry << 32;
            acc[i + 1] += carry;
        }
    }
    let mag: Vec<u32> = acc.iter().map(|x| *x as u32).collect();
    let top = match mag.iter().rposition(|x| *x != 0) {
        Some(t) => t,
        None => return 0.0,
    };
    let bitlen = top * 32 + (32 - mag[top].leading_zeros() as usize);
    // Take the top 54 bits plus a sticky bit, round to 53 bits (ties to even).
    let get_bit = |i: usize| (mag[i / 32] >> (i % 32)) & 1;
    let r = if bitlen <= 53 {
        let mut x = 0u64;
        for i in (0..bitlen).rev() {
            x = (x << 1) | get_bit(i) as u64;
        }
        x as f64 * pow2(-1074)
    } else {
        let lo = bitlen - 53;
        let mut x = 0u64;
        for i in (lo..bitlen).rev() {
            x = (x << 1) | get_bit(i) as u64;
        }
        let half = get_bit(lo - 1) == 1;
        let sticky = (0..lo - 1).any(|i| get_bit(i) == 1);
        if half && (sticky || x & 1 == 1) {
            x += 1;
        }
        let exp = lo as i32 - 1074;
        let xf = x as f64;
        if exp > 1000 { xf * pow2(exp - 1000) * pow2(1000) } else { xf * pow2(exp) }
    };
    if neg { -r } else { r }
}

fn pow2(e: i32) -> f64 {
    if e < -1074 {
        0.0
    } else if e < -1022 {
        f64::from_bits(1u64 << (e + 1074))
    } else if e > 1023 {
        f64::INFINITY
    } else {
        f64::from_bits(((e + 1023) as u64) << 52)
    }
}

pub fn setup(vm: &mut Vm, math: ObjId) {
    for (n, l, f) in [
        ("acos", 1, m_acos as NativeFn),
        ("acosh", 1, m_acosh),
        ("asin", 1, m_asin),
        ("asinh", 1, m_asinh),
        ("atan", 1, m_atan),
        ("atanh", 1, m_atanh),
        ("atan2", 2, m_atan2),
        ("cbrt", 1, m_cbrt),
        ("clz32", 1, m_clz32),
        ("cos", 1, m_cos),
        ("cosh", 1, m_cosh),
        ("exp", 1, m_exp),
        ("expm1", 1, m_expm1),
        ("fround", 1, m_fround),
        ("hypot", 2, m_hypot),
        ("imul", 2, m_imul),
        ("log", 1, m_log),
        ("log1p", 1, m_log1p),
        ("log10", 1, m_log10),
        ("log2", 1, m_log2),
        ("sin", 1, m_sin),
        ("sinh", 1, m_sinh),
        ("tan", 1, m_tan),
        ("tanh", 1, m_tanh),
        ("sumPrecise", 1, m_sum_precise),
    ] {
        crate::builtins::method(vm, math, n, l, f);
    }
}
