//! The machine that runs compiled shaders: every register holds one number for each of sixteen vertices or pixels, and
//! every instruction works on all sixteen. `if`, loops and calls only change which of the sixteen are switched on.

use super::texture::Units;
use alloc::vec::Vec;
use cyber_js::numbers;

/// How many vertices or pixels go together. For pixels: a square of 4 × 4, row after row.
pub const W: usize = 16;
pub const ALL: u32 = 0xffff;
pub type Lane = [u32; W];
pub type Reg = u32;
const ZERO: Lane = [0; W];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Un {
    FNeg, FAbs, FSign, Floor, Ceil, Trunc, Round, RoundEven, Fract, Sqrt, InvSqrt, Exp, Log, Exp2, Log2, Sin, Cos, Tan, Asin, Acos, Atan, Sinh, Cosh, Tanh, Asinh, Acosh, Atanh, Rcp,
    INeg, IAbs, ISign, Not, F2I, F2U, I2F, U2F, F2B, I2B, B2F, B2I, IsNan, IsInf, Dfdx, Dfdy, ToHalf, FromHalf,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bi {
    FAdd, FSub, FMul, FDiv, FMin, FMax, FMod, Pow, Atan2, FLt, FLe, FEq, FNe,
    IAdd, ISub, IMul, IDiv, IRem, UDiv, URem, IMin, IMax, UMin, UMax, ILt, ILe, ULt, ULe, IEq, INe, And, Or, Xor, Shl, Shr, UShr,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dim {
    D2,
    Cube,
    D3,
    Layers,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    /// From how fast the place changes between neighbours, plus the bias in register 4.
    Own,
    /// Register 4.
    Given,
    /// Registers 5–7 and 8–10: how the place changes.
    Grad,
    /// Whole coordinates, the level in register 4, no filter.
    Fetch,
    /// The size of the level in register 4.
    Size,
}

/// One use of a texture. Its arguments are eleven registers in a row: the place (0–2), the depth to compare with (3), the
/// level or bias (4), the changes (5–10).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TexOp {
    pub dim: Dim,
    pub level: Level,
    pub compare: bool,
    pub offset: [i32; 3],
}
pub const TEX_ARGS: u32 = 11;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ins {
    U(Un, Reg, Reg),
    B(Bi, Reg, Reg, Reg),
    /// d = a * b + c
    Mad(Reg, Reg, Reg, Reg),
    /// d = c ? a : b
    Sel(Reg, Reg, Reg, Reg),
    Mov(Reg, Reg),
    /// Only where the lanes are on.
    MovOn(Reg, Reg),
    /// (d, base, offset)
    Load(Reg, Reg, Reg),
    /// (base, offset, value), only where the lanes are on.
    Store(Reg, Reg, Reg),
    /// (which, d, sampler, args)
    Tex(u32, Reg, Reg, Reg),
    /// (condition, where its `Else` or `EndIf` is)
    If(Reg, u32),
    Else(u32),
    EndIf,
    Loop,
    /// Lanes without the condition leave the loop; nobody is left: go there.
    Test(Reg, u32),
    /// Lanes that said `continue` come back.
    Next,
    Back(u32),
    EndLoop,
    Switch,
    /// The lanes with the condition join those that are on.
    Case(Reg),
    EndSwitch,
    Break,
    Continue,
    Return,
    Call(u32),
    EndCall,
    Discard,
    End,
}

#[derive(Default)]
pub struct Program {
    pub code: Vec<Ins>,
    pub tex: Vec<TexOp>,
    /// Where each function begins.
    pub starts: Vec<u32>,
    pub regs: u32,
}

#[derive(Default)]
pub struct Machine {
    pub r: Vec<Lane>,
    ifs: Vec<(u32, u32)>,
    /// (lanes at the start, gone by `break`)
    breaks: Vec<(u32, u32)>,
    continues: Vec<u32>,
    /// (lanes at the start, gone by `return`, where to go back, heights of `breaks` and `continues`)
    calls: Vec<(u32, u32, u32)>,
}

pub struct TooLong;

const fn f(x: u32) -> f32 {
    f32::from_bits(x)
}

/// The largest whole number that is not above `x`. (Without branches, so that sixteen can be done together: a float added
/// to 2^23 loses what comes after its point.)
#[inline(always)]
pub fn flo(x: f32) -> f32 {
    const BIG: f32 = 8_388_608.0;
    let a = f32::from_bits(x.to_bits() & 0x7fff_ffff);
    let r = f32::from_bits(((a + BIG) - BIG).to_bits() | x.to_bits() & 0x8000_0000);
    let t = r - if r > x { 1.0 } else { 0.0 };
    if a < BIG { t } else { x }
}

#[inline(always)]
fn map1(a: &Lane, g: impl Fn(f32) -> f32) -> Lane {
    let mut o = ZERO;
    for i in 0..W {
        o[i] = g(f(a[i])).to_bits();
    }
    o
}
#[inline(always)]
fn map1i(a: &Lane, g: impl Fn(u32) -> u32) -> Lane {
    let mut o = ZERO;
    for i in 0..W {
        o[i] = g(a[i]);
    }
    o
}
#[inline(always)]
fn map2(a: &Lane, b: &Lane, g: impl Fn(f32, f32) -> f32) -> Lane {
    let mut o = ZERO;
    for i in 0..W {
        o[i] = g(f(a[i]), f(b[i])).to_bits();
    }
    o
}
#[inline(always)]
fn map2i(a: &Lane, b: &Lane, g: impl Fn(u32, u32) -> u32) -> Lane {
    let mut o = ZERO;
    for i in 0..W {
        o[i] = g(a[i], b[i]);
    }
    o
}
#[inline(always)]
fn yes(b: bool) -> u32 {
    (b as u32).wrapping_neg()
}

/// Sine and cosine: the rest of the division by a quarter turn, then their series.
#[inline(always)]
fn wave(r: f32, k: i32) -> f32 {
    let r2 = r * r;
    let s = r * (1.0 + r2 * (-1.0 / 6.0 + r2 * (1.0 / 120.0 + r2 * (-1.0 / 5040.0 + r2 * (1.0 / 362_880.0)))));
    let c = 1.0 + r2 * (-0.5 + r2 * (1.0 / 24.0 + r2 * (-1.0 / 720.0 + r2 * (1.0 / 40_320.0))));
    let v = if k & 1 == 0 { s } else { c };
    f32::from_bits(v.to_bits() ^ ((k as u32 & 2) << 30))
}
fn sines(a: &Lane, quarter: i32) -> Lane {
    use core::f64::consts::FRAC_PI_2 as Q;
    // A quarter turn in three parts; the first two have so few bits that their products with `k` are exact.
    const A: f32 = 201.0 / 128.0;
    const B: f32 = 2029.0 / 4_194_304.0;
    const C: f32 = (Q - 201.0 / 128.0 - 2029.0 / 4_194_304.0) as f32;
    let mut near = true;
    for x in a {
        near &= f(x & 0x7fff_ffff) < 8000.0;
    }
    if near {
        return map1(a, |x| {
            const M: f32 = 12_582_912.0;
            let t = x * core::f32::consts::FRAC_2_PI + M;
            let k = t - M;
            wave(((x - k * A) - k * B) - k * C, (t.to_bits() as i32).wrapping_sub(M.to_bits() as i32).wrapping_add(quarter))
        });
    }
    map1(a, |x| {
        let x = x as f64;
        let q = x * (1.0 / Q);
        let k = (if q < 0.0 { q - 0.5 } else { q + 0.5 }) as i32;
        wave((x - k as f64 * Q) as f32, k.wrapping_add(quarter))
    })
}

#[inline(always)]
pub fn exp2(x: f32) -> f32 {
    const M: f32 = 12_582_912.0;
    let y = if x < 150.0 { x } else { 150.0 };
    let y = if y > -160.0 { y } else { -160.0 };
    let m = y + M;
    let t = (y - (m - M)) * core::f32::consts::LN_2;
    let p = 1.0 + t * (1.0 + t * (0.5 + t * (1.0 / 6.0 + t * (1.0 / 24.0 + t * (1.0 / 120.0 + t * (1.0 / 720.0 + t * (1.0 / 5040.0)))))));
    // The power of two in two steps, so that neither is too large or too small.
    let k = (m.to_bits() as i32).wrapping_sub(M.to_bits() as i32);
    let h = k >> 1;
    let v = p * f32::from_bits((h.wrapping_add(127) as u32) << 23) * f32::from_bits((k.wrapping_sub(h).wrapping_add(127) as u32) << 23);
    if x == x { v } else { x }
}

/// 1 / √x, near enough: the halved exponent (C. Lomont, "Fast inverse square root", 2003), then Newton's steps.
#[inline(always)]
fn one_by_root(x: f32) -> f32 {
    let y = f32::from_bits(0x5f37_5a86u32.wrapping_sub(x.to_bits() >> 1));
    let y = y * (1.5 - 0.5 * x * y * y);
    let y = y * (1.5 - 0.5 * x * y * y);
    y * (1.5 - 0.5 * x * y * y)
}
#[inline(always)]
pub fn sqrt(x: f32) -> f32 {
    let y = one_by_root(x);
    let s = x * y;
    let s = s + 0.5 * y * (x - s * s);
    let s = if x < f32::INFINITY { s } else { x };
    if x >= f32::MIN_POSITIVE {
        s
    } else if x >= 0.0 {
        0.0
    } else {
        f32::NAN
    }
}
#[inline(always)]
fn inverse_sqrt(x: f32) -> f32 {
    let y = one_by_root(x);
    let y = y + 0.5 * y * (1.0 - x * y * y);
    let y = if x < f32::INFINITY { y } else { 0.0 };
    if x >= f32::MIN_POSITIVE {
        y
    } else if x >= 0.0 {
        f32::INFINITY
    } else {
        f32::NAN
    }
}

/// The angle of a point: in an eighth of the turn by its series, then put where it belongs.
#[inline(always)]
fn angle(y: f32, x: f32) -> f32 {
    use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let (a, b) = (f32::from_bits(x.to_bits() & 0x7fff_ffff), f32::from_bits(y.to_bits() & 0x7fff_ffff));
    let (low, high) = (if a < b { a } else { b }, if a < b { b } else { a });
    let z = if high > 0.0 { low / high } else { 0.0 };
    let far = z > core::f32::consts::SQRT_2 - 1.0;
    let w = if far { (z - 1.0) / (z + 1.0) } else { z };
    let q = w * w;
    let p = w * (1.0 - q * (1.0 / 3.0 - q * (1.0 / 5.0 - q * (1.0 / 7.0 - q * (1.0 / 9.0 - q * (1.0 / 11.0 - q * (1.0 / 13.0 - q * (1.0 / 15.0))))))));
    let p = if far { p + FRAC_PI_4 } else { p };
    let p = if a < b { FRAC_PI_2 - p } else { p };
    let p = if x.to_bits() >> 31 != 0 { PI - p } else { p };
    f32::from_bits(p.to_bits() | y.to_bits() & 0x8000_0000)
}

#[inline(always)]
pub fn log2(x: f32) -> f32 {
    let b = x.to_bits() as i32;
    // The exponent, for a number between √½ and √2.
    let e = (b - 0x3f35_04f3) >> 23;
    let m = f32::from_bits((b - (e << 23)) as u32);
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let ln = 2.0 * s * (1.0 + s2 * (1.0 / 3.0 + s2 * (1.0 / 5.0 + s2 * (1.0 / 7.0 + s2 * (1.0 / 9.0)))));
    let v = e as f32 + ln * core::f32::consts::LOG2_E;
    if x >= f32::MIN_POSITIVE && x < f32::INFINITY {
        v
    } else if x >= f32::INFINITY {
        x
    } else if x >= 0.0 {
        f32::NEG_INFINITY
    } else {
        f32::NAN
    }
}

pub fn to_half(x: f32) -> u32 {
    let b = x.to_bits();
    let sign = b >> 16 & 0x8000;
    let a = b & 0x7fff_ffff;
    sign | if a > 0x7f80_0000 {
        0x7e00
    } else if a >= 0x4780_0000 {
        0x7c00
    } else if a < 0x3880_0000 {
        // Smaller than the smallest ordinary one: so many times 2^-24, to the nearest even.
        let v = f32::from_bits(a) * 16_777_216.0;
        let n = v as u32;
        let d = v - n as f32;
        n + (d > 0.5 || (d == 0.5 && n & 1 == 1)) as u32
    } else {
        let n = (a - 0x3800_0000) >> 13;
        let rest = a & 0x1fff;
        n + (rest > 0x1000 || (rest == 0x1000 && n & 1 == 1)) as u32
    }
}

pub fn from_half(h: u32) -> f32 {
    let (sign, e, m) = ((h & 0x8000) << 16, h >> 10 & 31, h & 0x3ff);
    if e == 0 {
        let v = m as f32 / 16_777_216.0;
        return if sign != 0 { -v } else { v };
    }
    f32::from_bits(sign | if e == 31 { 0x7f80_0000 | m << 13 } else { (e + 112) << 23 | m << 13 })
}

pub fn unary(op: Un, a: &Lane) -> Lane {
    use Un::*;
    let wide = |g: fn(f64) -> f64| map1(a, |x| g(x as f64) as f32);
    match op {
        FNeg => map1i(a, |x| x ^ 0x8000_0000),
        FAbs => map1i(a, |x| x & 0x7fff_ffff),
        FSign => map1(a, |x| (x > 0.0) as i32 as f32 - (x < 0.0) as i32 as f32),
        Floor => map1(a, flo),
        Ceil => map1(a, |x| -flo(-x)),
        Trunc => map1(a, |x| f32::from_bits(flo(f32::from_bits(x.to_bits() & 0x7fff_ffff)).to_bits() | x.to_bits() & 0x8000_0000)),
        Round => map1(a, |x| if x.abs() < 8_388_608.0 { flo(x + 0.5) } else { x }),
        RoundEven => map1(a, |x| {
            if x.abs() >= 8_388_608.0 {
                return x;
            }
            let r = flo(x + 0.5);
            if x + 0.5 == r && r as i32 & 1 != 0 { r - 1.0 } else { r }
        }),
        Fract => map1(a, |x| x - flo(x)),
        Sqrt => map1(a, sqrt),
        InvSqrt => map1(a, inverse_sqrt),
        Rcp => map1(a, |x| 1.0 / x),
        Exp => map1(a, |x| exp2(x * core::f32::consts::LOG2_E)),
        Log => map1(a, |x| log2(x) * core::f32::consts::LN_2),
        Exp2 => map1(a, exp2),
        Log2 => map1(a, log2),
        Sin => sines(a, 0),
        Cos => sines(a, 1),
        Tan => map2(&sines(a, 0), &sines(a, 1), |s, c| s / c),
        Asin => wide(|x| numbers::atan2(x, numbers::sqrt(1.0 - x * x))),
        Acos => wide(numbers::acos),
        Atan => map1(a, |x| angle(x, 1.0)),
        Sinh => wide(|x| (numbers::exp(x) - numbers::exp(-x)) / 2.0),
        Cosh => wide(|x| (numbers::exp(x) + numbers::exp(-x)) / 2.0),
        Tanh => wide(|x| if x > 20.0 { 1.0 } else if x < -20.0 { -1.0 } else { let e = numbers::exp(2.0 * x); (e - 1.0) / (e + 1.0) }),
        Asinh => wide(|x| { let v = ln(x.abs() + numbers::sqrt(x * x + 1.0)); if x < 0.0 { -v } else { v } }),
        Acosh => wide(|x| ln(x + numbers::sqrt(x * x - 1.0))),
        Atanh => wide(|x| 0.5 * ln((1.0 + x) / (1.0 - x))),
        INeg => map1i(a, u32::wrapping_neg),
        IAbs => map1i(a, |x| (x as i32).wrapping_abs() as u32),
        ISign => map1i(a, |x| (x as i32).signum() as u32),
        Not => map1i(a, |x| !x),
        F2I => map1i(a, |x| f(x) as i32 as u32),
        // (Negative numbers go round, as they do on the cards: the standard leaves them open.)
        F2U => map1i(a, |x| if f(x) < 0.0 { f(x) as i32 as u32 } else { f(x) as u32 }),
        I2F => map1i(a, |x| (x as i32 as f32).to_bits()),
        U2F => map1i(a, |x| (x as f32).to_bits()),
        F2B => map1i(a, |x| yes(f(x) != 0.0)),
        I2B => map1i(a, |x| yes(x != 0)),
        B2F => map1i(a, |x| x & 0x3f80_0000),
        B2I => map1i(a, |x| x & 1),
        IsNan => map1i(a, |x| yes(x & 0x7fff_ffff > 0x7f80_0000)),
        IsInf => map1i(a, |x| yes(x & 0x7fff_ffff == 0x7f80_0000)),
        Dfdx => {
            let mut o = ZERO;
            for i in 0..W {
                o[i] = (f(a[i | 1]) - f(a[i & !1])).to_bits();
            }
            o
        }
        Dfdy => {
            let mut o = ZERO;
            for i in 0..W {
                o[i] = (f(a[i | 4]) - f(a[i & !4])).to_bits();
            }
            o
        }
        ToHalf => map1i(a, |x| to_half(f(x))),
        FromHalf => map1i(a, |x| from_half(x & 0xffff).to_bits()),
    }
}

fn ln(x: f64) -> f64 {
    // Newton's steps from the short logarithm.
    let mut y = (log2(x as f32) * core::f32::consts::LN_2) as f64;
    if y.is_finite() {
        for _ in 0..2 {
            y += x / numbers::exp(y) - 1.0;
        }
    }
    y
}

pub fn binary(op: Bi, a: &Lane, b: &Lane) -> Lane {
    use Bi::*;
    match op {
        FAdd => map2(a, b, |x, y| x + y),
        FSub => map2(a, b, |x, y| x - y),
        FMul => map2(a, b, |x, y| x * y),
        FDiv => map2(a, b, |x, y| x / y),
        FMin => map2(a, b, |x, y| if y < x { y } else { x }),
        FMax => map2(a, b, |x, y| if x < y { y } else { x }),
        FMod => map2(a, b, |x, y| x - y * flo(x / y)),
        Pow => map2(a, b, |x, y| {
            let v = exp2(y * log2(x));
            if y != 0.0 { v } else { 1.0 }
        }),
        Atan2 => map2(a, b, angle),
        FLt => map2i(a, b, |x, y| yes(f(x) < f(y))),
        FLe => map2i(a, b, |x, y| yes(f(x) <= f(y))),
        FEq => map2i(a, b, |x, y| yes(f(x) == f(y))),
        FNe => map2i(a, b, |x, y| yes(f(x) != f(y))),
        IAdd => map2i(a, b, u32::wrapping_add),
        ISub => map2i(a, b, u32::wrapping_sub),
        IMul => map2i(a, b, u32::wrapping_mul),
        IDiv => map2i(a, b, |x, y| if y == 0 { 0 } else { (x as i32).wrapping_div(y as i32) as u32 }),
        IRem => map2i(a, b, |x, y| if y == 0 { 0 } else { (x as i32).wrapping_rem(y as i32) as u32 }),
        UDiv => map2i(a, b, |x, y| x.checked_div(y).unwrap_or(0)),
        URem => map2i(a, b, |x, y| x.checked_rem(y).unwrap_or(0)),
        IMin => map2i(a, b, |x, y| (x as i32).min(y as i32) as u32),
        IMax => map2i(a, b, |x, y| (x as i32).max(y as i32) as u32),
        UMin => map2i(a, b, u32::min),
        UMax => map2i(a, b, u32::max),
        ILt => map2i(a, b, |x, y| yes((x as i32) < y as i32)),
        ILe => map2i(a, b, |x, y| yes(x as i32 <= y as i32)),
        ULt => map2i(a, b, |x, y| yes(x < y)),
        ULe => map2i(a, b, |x, y| yes(x <= y)),
        IEq => map2i(a, b, |x, y| yes(x == y)),
        INe => map2i(a, b, |x, y| yes(x != y)),
        And => map2i(a, b, |x, y| x & y),
        Or => map2i(a, b, |x, y| x | y),
        Xor => map2i(a, b, |x, y| x ^ y),
        Shl => map2i(a, b, |x, y| x << (y & 31)),
        Shr => map2i(a, b, |x, y| ((x as i32) >> (y & 31)) as u32),
        UShr => map2i(a, b, |x, y| x >> (y & 31)),
    }
}

/// Which lanes hold true.
#[inline(always)]
fn bits(a: &Lane) -> u32 {
    let mut m = 0;
    for (i, v) in a.iter().enumerate() {
        m |= ((*v != 0) as u32) << i;
    }
    m
}

impl Machine {
    /// Runs the program for the lanes in `on`; gives back those that were not thrown away by `discard`.
    pub fn run(&mut self, p: &Program, on: u32, units: &Units, left: &mut u64) -> Result<u32, TooLong> {
        let Machine { r, ifs, breaks, continues, calls } = self;
        ifs.clear();
        breaks.clear();
        continues.clear();
        calls.clear();
        let mut on = on;
        let mut dead = 0u32;
        let mut pc = 0usize;
        macro_rules! g {
            ($i:expr) => {
                match r.get($i as usize) {
                    Some(x) => x,
                    None => &ZERO,
                }
            };
        }
        macro_rules! put {
            ($i:expr, $v:expr) => {{
                let v = $v;
                if let Some(x) = r.get_mut($i as usize) {
                    *x = v;
                }
            }};
        }
        // The lanes that were on before something, without those that have left in the meantime.
        macro_rules! again {
            ($m:expr) => {
                $m & !dead & !breaks.last().map_or(0, |b| b.1) & !continues.last().copied().unwrap_or(0) & !calls.last().map_or(0, |c| c.1)
            };
        }
        while let Some(i) = p.code.get(pc) {
            pc += 1;
            match *i {
                Ins::B(op, d, a, b) => match op {
                    Bi::FMul => put!(d, map2(g!(a), g!(b), |x, y| x * y)),
                    Bi::FAdd => put!(d, map2(g!(a), g!(b), |x, y| x + y)),
                    _ => put!(d, binary(op, g!(a), g!(b))),
                },
                Ins::Mad(d, a, b, c) => {
                    let (a, b, c) = (g!(a), g!(b), g!(c));
                    let mut o = ZERO;
                    for i in 0..W {
                        o[i] = (f(a[i]) * f(b[i]) + f(c[i])).to_bits();
                    }
                    put!(d, o)
                }
                Ins::U(op, d, a) => put!(d, unary(op, g!(a))),
                Ins::Mov(d, a) => put!(d, *g!(a)),
                Ins::MovOn(d, a) => {
                    let v = *g!(a);
                    if on == ALL {
                        put!(d, v)
                    } else if let Some(x) = r.get_mut(d as usize) {
                        for i in 0..W {
                            x[i] = if on >> i & 1 != 0 { v[i] } else { x[i] };
                        }
                    }
                }
                Ins::Sel(d, c, a, b) => {
                    let (c, a, b) = (g!(c), g!(a), g!(b));
                    let mut o = ZERO;
                    for i in 0..W {
                        o[i] = a[i] & c[i] | b[i] & !c[i];
                    }
                    put!(d, o)
                }
                Ins::Load(d, base, off) => {
                    let k = *g!(off);
                    let mut o = ZERO;
                    for i in 0..W {
                        o[i] = r.get(base.wrapping_add(k[i]) as usize).map_or(0, |x| x[i]);
                    }
                    put!(d, o)
                }
                Ins::Store(base, off, v) => {
                    let (k, v) = (*g!(off), *g!(v));
                    for i in 0..W {
                        if on >> i & 1 != 0
                            && let Some(x) = r.get_mut(base.wrapping_add(k[i]) as usize)
                        {
                            x[i] = v[i];
                        }
                    }
                }
                Ins::Tex(t, d, s, args) => {
                    let unit = if on == 0 { 0 } else { g!(s)[on.trailing_zeros() as usize & 15] };
                    if let (Some(t), Some(a)) = (p.tex.get(t as usize), r.get(args as usize..(args + TEX_ARGS) as usize)) {
                        let o = units.sample(t, unit, a, on);
                        for (k, v) in o.into_iter().enumerate() {
                            put!(d + k as u32, v);
                        }
                    }
                }
                Ins::If(c, other) => {
                    let m = bits(g!(c));
                    ifs.push((on, on & !m));
                    on &= m;
                    if on == 0 {
                        pc = other as usize;
                    }
                }
                Ins::Else(end) => {
                    if let Some((_, rest)) = ifs.last() {
                        on = *rest;
                    }
                    if on == 0 {
                        pc = end as usize;
                    }
                }
                Ins::EndIf => {
                    if let Some((m, _)) = ifs.pop() {
                        on = again!(m);
                    }
                }
                Ins::Loop => {
                    breaks.push((on, 0));
                    continues.push(0);
                }
                Ins::Test(c, end) => {
                    let m = bits(g!(c));
                    if let Some(b) = breaks.last_mut() {
                        b.1 |= on & !m;
                    }
                    on &= m;
                    if on == 0 {
                        pc = end as usize;
                    }
                }
                Ins::Next => {
                    if let Some(c) = continues.last_mut() {
                        *c = 0;
                    }
                    if let Some((m, _)) = breaks.last() {
                        on = again!(*m);
                    }
                }
                Ins::Back(to) => {
                    let work = (pc as u64).saturating_sub(to as u64);
                    if *left < work {
                        return Err(TooLong);
                    }
                    *left -= work;
                    if on != 0 {
                        pc = to as usize;
                    }
                }
                Ins::EndLoop => {
                    continues.pop();
                    if let Some((m, _)) = breaks.pop() {
                        on = again!(m);
                    }
                }
                Ins::Switch => {
                    breaks.push((on, 0));
                    on = 0;
                }
                Ins::Case(c) => {
                    if let Some((m, _)) = breaks.last() {
                        on = again!(on | (m & bits(g!(c))));
                    }
                }
                Ins::EndSwitch => {
                    if let Some((m, _)) = breaks.pop() {
                        on = again!(m);
                    }
                }
                Ins::Break => {
                    if let Some(b) = breaks.last_mut() {
                        b.1 |= on;
                    }
                    on = 0;
                }
                Ins::Continue => {
                    if let Some(c) = continues.last_mut() {
                        *c |= on;
                    }
                    on = 0;
                }
                Ins::Return => {
                    match calls.last_mut() {
                        Some(c) => c.1 |= on,
                        None => dead |= 0,
                    }
                    on = 0;
                }
                Ins::Call(n) => {
                    let to = p.starts.get(n as usize).copied().unwrap_or(0) as usize;
                    let work = 4 + p.code.len().min(64) as u64;
                    if calls.len() > 200 || *left < work {
                        return Err(TooLong);
                    }
                    *left -= work;
                    calls.push((on, 0, pc as u32));
                    // (The loops of the caller have nothing to say inside.)
                    breaks.push((on, 0));
                    continues.push(0);
                    if on != 0 {
                        pc = to;
                    } else {
                        breaks.pop();
                        continues.pop();
                        calls.pop();
                    }
                }
                Ins::EndCall => {
                    breaks.pop();
                    continues.pop();
                    let Some((m, _, back)) = calls.pop() else { break };
                    on = m & !dead;
                    pc = back as usize;
                }
                Ins::Discard => {
                    dead |= on;
                    on = 0;
                }
                Ins::End => break,
            }
        }
        *left = left.saturating_sub(p.code.len() as u64);
        Ok(!dead)
    }
}
