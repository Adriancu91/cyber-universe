//! The instructions on vectors of 128 bits (core specification 3.0, §4.4.3), relaxed ones included (each with one of
//! the results the specification allows: that of the ordinary instruction). A vector is a `u128`, lane 0 in the low bits.

use super::exec::{max32, max64, min32, min64, nearest, round32, round64};
use super::types::VT;
use crate::math::FloatExt;

/// What an instruction takes and gives.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Two vectors, one, three; a vector and a shift.
    Two,
    One,
    Three,
    Shift,
    /// A vector; gives an i32.
    Test,
    /// A number of this type; gives a vector.
    Splat(VT),
    /// A vector and a lane (how many there are); gives or takes a number.
    Get(VT, u8),
    Put(VT, u8),
    /// Memory: the power of two of the size; with a lane: how many there are.
    Load(u32),
    Store(u32),
    LoadLane(u32),
    StoreLane(u32),
    Const,
    Shuffle,
}

pub fn kind(op: u32) -> Option<Kind> {
    use Kind::*;
    Some(match op {
        0 => Load(4),
        1..=6 => Load(3),
        7 => Load(0),
        8 => Load(1),
        9 | 92 => Load(2),
        10 | 93 => Load(3),
        11 => Store(4),
        12 => Const,
        13 => Shuffle,
        14 => Two,
        15..=17 => Splat(VT::I32),
        18 => Splat(VT::I64),
        19 => Splat(VT::F32),
        20 => Splat(VT::F64),
        21 | 22 => Get(VT::I32, 16),
        23 => Put(VT::I32, 16),
        24 | 25 => Get(VT::I32, 8),
        26 => Put(VT::I32, 8),
        27 => Get(VT::I32, 4),
        28 => Put(VT::I32, 4),
        29 => Get(VT::I64, 2),
        30 => Put(VT::I64, 2),
        31 => Get(VT::F32, 4),
        32 => Put(VT::F32, 4),
        33 => Get(VT::F64, 2),
        34 => Put(VT::F64, 2),
        35..=76 | 78..=81 => Two,
        77 => One,
        82 => Three,
        83 | 99 | 100 | 131 | 132 | 163 | 164 | 195 | 196 => Test,
        84..=87 => LoadLane(op - 84),
        88..=91 => StoreLane(op - 88),
        94..=98 | 103..=106 | 116 | 117 | 122 | 124..=129 | 135..=138 | 148 | 160 | 161 | 167..=170 | 192 | 193 | 199..=202 => One,
        107..=109 | 139..=141 | 171..=173 | 203..=205 => Shift,
        101 | 102 | 110..=115 | 118..=121 | 123 | 130 | 133 | 134 | 142..=147 | 149..=153 | 155..=159 => Two,
        174 | 177 | 181..=186 | 188..=191 | 206 | 209 | 213..=223 => Two,
        224 | 225 | 227 | 236 | 237 | 239 | 248..=255 => One,
        228..=235 | 240..=247 => Two,
        256 | 269..=274 => Two,
        257..=260 => One,
        261..=268 | 275 => Three,
        _ => return None,
    })
}

macro_rules! lanes {
    ($get:ident, $put:ident, $map:ident, $zip:ident, $t:ty, $n:literal, $s:literal) => {
        fn $get(v: u128) -> [$t; $n] {
            let mut o = [<$t>::default(); $n];
            for (x, b) in o.iter_mut().zip(v.to_le_bytes().chunks_exact($s)) {
                let mut k = [0u8; $s];
                k.copy_from_slice(b);
                *x = <$t>::from_le_bytes(k);
            }
            o
        }
        fn $put(l: [$t; $n]) -> u128 {
            let mut o = [0u8; 16];
            for (x, b) in l.iter().zip(o.chunks_exact_mut($s)) {
                b.copy_from_slice(&x.to_le_bytes());
            }
            u128::from_le_bytes(o)
        }
        #[allow(dead_code)]
        fn $map(a: u128, f: impl Fn($t) -> $t) -> u128 {
            $put($get(a).map(f))
        }
        #[allow(dead_code)]
        fn $zip(a: u128, b: u128, f: impl Fn($t, $t) -> $t) -> u128 {
            let (mut a, b) = ($get(a), $get(b));
            for (x, y) in a.iter_mut().zip(b) {
                *x = f(*x, y);
            }
            $put(a)
        }
    };
}
lanes!(i8s, of_i8s, map8, zip8, i8, 16, 1);
lanes!(u8s, of_u8s, map8u, zip8u, u8, 16, 1);
lanes!(i16s, of_i16s, map16, zip16, i16, 8, 2);
lanes!(u16s, of_u16s, map16u, zip16u, u16, 8, 2);
lanes!(i32s, of_i32s, map32, zip32, i32, 4, 4);
lanes!(u32s, of_u32s, map32u, zip32u, u32, 4, 4);
lanes!(i64s, of_i64s, map64, zip64, i64, 2, 8);
lanes!(u64s, of_u64s, map64u, zip64u, u64, 2, 8);
lanes!(f32s, of_f32s, mapf32, zipf32, f32, 4, 4);
lanes!(f64s, of_f64s, mapf64, zipf64, f64, 2, 8);

/// The ten comparisons of whole numbers in their usual order; `k` = which.
macro_rules! compare {
    ($k:expr, $a:expr, $b:expr, $zs:ident, $zu:ident) => {{
        let (a, b) = ($a, $b);
        match $k {
            0 => $zs(a, b, |x, y| if x == y { -1 } else { 0 }),
            1 => $zs(a, b, |x, y| if x != y { -1 } else { 0 }),
            2 => $zs(a, b, |x, y| if x < y { -1 } else { 0 }),
            3 => $zu(a, b, |x, y| if x < y { !0 } else { 0 }),
            4 => $zs(a, b, |x, y| if x > y { -1 } else { 0 }),
            5 => $zu(a, b, |x, y| if x > y { !0 } else { 0 }),
            6 => $zs(a, b, |x, y| if x <= y { -1 } else { 0 }),
            7 => $zu(a, b, |x, y| if x <= y { !0 } else { 0 }),
            8 => $zs(a, b, |x, y| if x >= y { -1 } else { 0 }),
            _ => $zu(a, b, |x, y| if x >= y { !0 } else { 0 }),
        }
    }};
}

fn cmp_f32(k: u32, a: u128, b: u128) -> u128 {
    let (a, b) = (f32s(a), f32s(b));
    of_u32s(core::array::from_fn(|i| {
        let (x, y) = (a[i], b[i]);
        let r = match k {
            0 => x == y,
            1 => x != y,
            2 => x < y,
            3 => x > y,
            4 => x <= y,
            _ => x >= y,
        };
        if r { !0 } else { 0 }
    }))
}

fn cmp_f64(k: u32, a: u128, b: u128) -> u128 {
    let (a, b) = (f64s(a), f64s(b));
    of_u64s(core::array::from_fn(|i| {
        let (x, y) = (a[i], b[i]);
        let r = match k {
            0 => x == y,
            1 => x != y,
            2 => x < y,
            3 => x > y,
            4 => x <= y,
            _ => x >= y,
        };
        if r { !0 } else { 0 }
    }))
}

/// The low (`k` even) or high half of a vector, its lanes made twice as wide: signed for `k` < 2.
fn widen8(k: u32, v: u128) -> [i32; 8] {
    let at = if k & 1 == 1 { 8 } else { 0 };
    core::array::from_fn(|i| if k < 2 { i8s(v)[at + i] as i32 } else { u8s(v)[at + i] as i32 })
}
fn widen16(k: u32, v: u128) -> [i64; 4] {
    let at = if k & 1 == 1 { 4 } else { 0 };
    core::array::from_fn(|i| if k < 2 { i16s(v)[at + i] as i64 } else { u16s(v)[at + i] as i64 })
}
fn widen32(k: u32, v: u128) -> [i128; 2] {
    let at = if k & 1 == 1 { 2 } else { 0 };
    core::array::from_fn(|i| if k < 2 { i32s(v)[at + i] as i128 } else { u32s(v)[at + i] as i128 })
}

fn q15(x: i16, y: i16) -> i16 {
    ((x as i32 * y as i32 + 0x4000) >> 15).clamp(-32768, 32767) as i16
}

fn swizzle(a: u128, b: u128) -> u128 {
    let l = u8s(a);
    map8u(b, |i| l.get(i as usize).copied().unwrap_or(0))
}

pub fn shuffle(a: u128, b: u128, lanes: u128) -> u128 {
    let (x, y) = (u8s(a), u8s(b));
    map8u(lanes, |i| if i < 16 { x[i as usize] } else { y[(i & 15) as usize] })
}

/// Instructions with one, two or three vectors.
pub fn vectors(op: u32, a: u128, b: u128, c: u128) -> u128 {
    match op {
        14 | 256 => swizzle(a, b),
        35..=44 => compare!(op - 35, a, b, zip8, zip8u),
        45..=54 => compare!(op - 45, a, b, zip16, zip16u),
        55..=64 => compare!(op - 55, a, b, zip32, zip32u),
        214 | 215 => compare!(op - 214, a, b, zip64, zip64u),
        216..=219 => compare!((op - 215) * 2, a, b, zip64, zip64u),
        65..=70 => cmp_f32(op - 65, a, b),
        71..=76 => cmp_f64(op - 71, a, b),
        77 => !a,
        78 => a & b,
        79 => a & !b,
        80 => a | b,
        81 => a ^ b,
        82 | 265..=268 => a & c | b & !c,
        94 => {
            let x = f64s(a);
            of_f32s([x[0] as f32, x[1] as f32, 0.0, 0.0])
        }
        95 => {
            let x = f32s(a);
            of_f64s([x[0] as f64, x[1] as f64])
        }
        96 => map8(a, i8::wrapping_abs),
        97 => map8(a, i8::wrapping_neg),
        98 => map8u(a, |x| x.count_ones() as u8),
        101 | 102 => {
            let (x, y) = (i16s(a), i16s(b));
            let all: [i16; 16] = core::array::from_fn(|i| if i < 8 { x[i] } else { y[i - 8] });
            if op == 101 { of_i8s(all.map(|v| v.clamp(-128, 127) as i8)) } else { of_u8s(all.map(|v| v.clamp(0, 255) as u8)) }
        }
        103 => map32u(a, |x| round32(x, crate::math::ceil)),
        104 => map32u(a, |x| round32(x, crate::math::floor)),
        105 => map32u(a, |x| round32(x, FloatExt::trunc)),
        106 => map32u(a, |x| round32(x, nearest)),
        116 => map64u(a, |x| round64(x, crate::math::ceil)),
        117 => map64u(a, |x| round64(x, crate::math::floor)),
        122 => map64u(a, |x| round64(x, FloatExt::trunc)),
        148 => map64u(a, |x| round64(x, nearest)),
        110 => zip8(a, b, i8::wrapping_add),
        111 => zip8(a, b, i8::saturating_add),
        112 => zip8u(a, b, u8::saturating_add),
        113 => zip8(a, b, i8::wrapping_sub),
        114 => zip8(a, b, i8::saturating_sub),
        115 => zip8u(a, b, u8::saturating_sub),
        118 => zip8(a, b, Ord::min),
        119 => zip8u(a, b, Ord::min),
        120 => zip8(a, b, Ord::max),
        121 => zip8u(a, b, Ord::max),
        123 => zip8u(a, b, |x, y| ((x as u16 + y as u16 + 1) / 2) as u8),
        124 => {
            let x = i8s(a);
            of_i16s(core::array::from_fn(|i| x[2 * i] as i16 + x[2 * i + 1] as i16))
        }
        125 => {
            let x = u8s(a);
            of_u16s(core::array::from_fn(|i| x[2 * i] as u16 + x[2 * i + 1] as u16))
        }
        126 => {
            let x = i16s(a);
            of_i32s(core::array::from_fn(|i| x[2 * i] as i32 + x[2 * i + 1] as i32))
        }
        127 => {
            let x = u16s(a);
            of_u32s(core::array::from_fn(|i| x[2 * i] as u32 + x[2 * i + 1] as u32))
        }
        128 => map16(a, i16::wrapping_abs),
        129 => map16(a, i16::wrapping_neg),
        130 | 273 => zip16(a, b, q15),
        133 | 134 => {
            let (x, y) = (i32s(a), i32s(b));
            let all: [i32; 8] = core::array::from_fn(|i| if i < 4 { x[i] } else { y[i - 4] });
            if op == 133 { of_i16s(all.map(|v| v.clamp(-32768, 32767) as i16)) } else { of_u16s(all.map(|v| v.clamp(0, 65535) as u16)) }
        }
        135..=138 => of_i16s(widen8(op - 135, a).map(|v| v as i16)),
        142 => zip16(a, b, i16::wrapping_add),
        143 => zip16(a, b, i16::saturating_add),
        144 => zip16u(a, b, u16::saturating_add),
        145 => zip16(a, b, i16::wrapping_sub),
        146 => zip16(a, b, i16::saturating_sub),
        147 => zip16u(a, b, u16::saturating_sub),
        149 => zip16(a, b, i16::wrapping_mul),
        150 => zip16(a, b, Ord::min),
        151 => zip16u(a, b, Ord::min),
        152 => zip16(a, b, Ord::max),
        153 => zip16u(a, b, Ord::max),
        155 => zip16u(a, b, |x, y| ((x as u32 + y as u32 + 1) / 2) as u16),
        156..=159 => {
            let (x, y) = (widen8(op - 156, a), widen8(op - 156, b));
            of_i16s(core::array::from_fn(|i| (x[i] * y[i]) as i16))
        }
        160 => map32(a, i32::wrapping_abs),
        161 => map32(a, i32::wrapping_neg),
        167..=170 => of_i32s(widen16(op - 167, a).map(|v| v as i32)),
        174 => zip32(a, b, i32::wrapping_add),
        177 => zip32(a, b, i32::wrapping_sub),
        181 => zip32(a, b, i32::wrapping_mul),
        182 => zip32(a, b, Ord::min),
        183 => zip32u(a, b, Ord::min),
        184 => zip32(a, b, Ord::max),
        185 => zip32u(a, b, Ord::max),
        186 => {
            let (x, y) = (i16s(a), i16s(b));
            let m = |i: usize| x[i] as i32 * y[i] as i32;
            of_i32s(core::array::from_fn(|i| m(2 * i).wrapping_add(m(2 * i + 1))))
        }
        188..=191 => {
            let (x, y) = (widen16(op - 188, a), widen16(op - 188, b));
            of_i32s(core::array::from_fn(|i| (x[i] * y[i]) as i32))
        }
        192 => map64(a, i64::wrapping_abs),
        193 => map64(a, i64::wrapping_neg),
        199..=202 => of_i64s(widen32(op - 199, a).map(|v| v as i64)),
        206 => zip64(a, b, i64::wrapping_add),
        209 => zip64(a, b, i64::wrapping_sub),
        213 => zip64(a, b, i64::wrapping_mul),
        220..=223 => {
            let (x, y) = (widen32(op - 220, a), widen32(op - 220, b));
            of_i64s(core::array::from_fn(|i| (x[i] * y[i]) as i64))
        }
        224 => map32u(a, |x| x & 0x7fff_ffff),
        225 => map32u(a, |x| x ^ 0x8000_0000),
        227 => mapf32(a, |x| crate::math::sqrt(x as f64) as f32),
        228 => zipf32(a, b, |x, y| x + y),
        229 => zipf32(a, b, |x, y| x - y),
        230 => zipf32(a, b, |x, y| x * y),
        231 => zipf32(a, b, |x, y| x / y),
        232 | 269 => zipf32(a, b, min32),
        233 | 270 => zipf32(a, b, max32),
        234 => zipf32(a, b, |x, y| if y < x { y } else { x }),
        235 => zipf32(a, b, |x, y| if x < y { y } else { x }),
        236 => map64u(a, |x| x & !(1 << 63)),
        237 => map64u(a, |x| x ^ 1 << 63),
        239 => mapf64(a, crate::math::sqrt),
        240 => zipf64(a, b, |x, y| x + y),
        241 => zipf64(a, b, |x, y| x - y),
        242 => zipf64(a, b, |x, y| x * y),
        243 => zipf64(a, b, |x, y| x / y),
        244 | 271 => zipf64(a, b, min64),
        245 | 272 => zipf64(a, b, max64),
        246 => zipf64(a, b, |x, y| if y < x { y } else { x }),
        247 => zipf64(a, b, |x, y| if x < y { y } else { x }),
        248 | 257 => of_i32s(f32s(a).map(|x| x as i32)),
        249 | 258 => of_u32s(f32s(a).map(|x| x as u32)),
        250 => of_f32s(i32s(a).map(|x| x as f32)),
        251 => of_f32s(u32s(a).map(|x| x as f32)),
        252 | 259 => {
            let x = f64s(a);
            of_i32s([x[0] as i32, x[1] as i32, 0, 0])
        }
        253 | 260 => {
            let x = f64s(a);
            of_u32s([x[0] as u32, x[1] as u32, 0, 0])
        }
        254 => {
            let x = i32s(a);
            of_f64s([x[0] as f64, x[1] as f64])
        }
        255 => {
            let x = u32s(a);
            of_f64s([x[0] as f64, x[1] as f64])
        }
        261 | 262 => {
            let (x, y, z) = (f32s(a), f32s(b), f32s(c));
            let s = if op == 262 { -1.0 } else { 1.0 };
            of_f32s(core::array::from_fn(|i| s * x[i] * y[i] + z[i]))
        }
        263 | 264 => {
            let (x, y, z) = (f64s(a), f64s(b), f64s(c));
            let s = if op == 264 { -1.0 } else { 1.0 };
            of_f64s(core::array::from_fn(|i| s * x[i] * y[i] + z[i]))
        }
        274 => dot(a, b),
        275 => {
            let x = i16s(dot(a, b));
            let z = i32s(c);
            of_i32s(core::array::from_fn(|i| (x[2 * i] as i32 + x[2 * i + 1] as i32).wrapping_add(z[i])))
        }
        _ => 0,
    }
}

/// The products of signed bytes, added two by two.
fn dot(a: u128, b: u128) -> u128 {
    let (x, y) = (i8s(a), i8s(b));
    let m = |i: usize| x[i] as i32 * y[i] as i32;
    of_i16s(core::array::from_fn(|i| (m(2 * i) + m(2 * i + 1)).clamp(-32768, 32767) as i16))
}

pub fn shift(op: u32, a: u128, n: u32) -> u128 {
    match op {
        107 => map8(a, |x| x.wrapping_shl(n)),
        108 => map8(a, |x| x.wrapping_shr(n)),
        109 => map8u(a, |x| x.wrapping_shr(n)),
        139 => map16(a, |x| x.wrapping_shl(n)),
        140 => map16(a, |x| x.wrapping_shr(n)),
        141 => map16u(a, |x| x.wrapping_shr(n)),
        171 => map32(a, |x| x.wrapping_shl(n)),
        172 => map32(a, |x| x.wrapping_shr(n)),
        173 => map32u(a, |x| x.wrapping_shr(n)),
        203 => map64(a, |x| x.wrapping_shl(n)),
        204 => map64(a, |x| x.wrapping_shr(n)),
        _ => map64u(a, |x| x.wrapping_shr(n)),
    }
}

/// A bit for each lane below zero.
fn signs(l: impl Iterator<Item = bool>) -> u64 {
    l.enumerate().map(|(i, b)| (b as u64) << i).sum()
}

pub fn test(op: u32, a: u128) -> u64 {
    match op {
        83 => (a != 0) as u64,
        99 => i8s(a).iter().all(|x| *x != 0) as u64,
        131 => i16s(a).iter().all(|x| *x != 0) as u64,
        163 => i32s(a).iter().all(|x| *x != 0) as u64,
        195 => i64s(a).iter().all(|x| *x != 0) as u64,
        100 => signs(i8s(a).iter().map(|x| *x < 0)),
        132 => signs(i16s(a).iter().map(|x| *x < 0)),
        164 => signs(i32s(a).iter().map(|x| *x < 0)),
        _ => signs(i64s(a).iter().map(|x| *x < 0)),
    }
}

pub fn splat(op: u32, v: u64) -> u128 {
    match op {
        15 => of_u8s([v as u8; 16]),
        16 => of_u16s([v as u16; 8]),
        17 | 19 => of_u32s([v as u32; 4]),
        _ => of_u64s([v; 2]),
    }
}

pub fn get(op: u32, a: u128, lane: u32) -> u64 {
    let i = lane as usize & 15;
    match op {
        21 => i8s(a)[i] as i32 as u32 as u64,
        22 => u8s(a)[i] as u64,
        24 => i16s(a)[i & 7] as i32 as u32 as u64,
        25 => u16s(a)[i & 7] as u64,
        27 | 31 => u32s(a)[i & 3] as u64,
        _ => u64s(a)[i & 1],
    }
}

/// Puts the low `size` bytes of `v` in a lane.
pub fn put(a: u128, v: u64, size: usize, lane: u32) -> u128 {
    let mut b = a.to_le_bytes();
    let at = lane as usize * size;
    if let Some(p) = b.get_mut(at..at + size) {
        p.copy_from_slice(&v.to_le_bytes()[..size]);
    }
    u128::from_le_bytes(b)
}

/// How many bytes the number has that `Put` takes.
pub fn put_size(op: u32) -> usize {
    match op {
        23 => 1,
        26 => 2,
        28 | 32 => 4,
        _ => 8,
    }
}

/// The vector from the bytes a load read (the rest are 0).
pub fn loaded(op: u32, v: u128) -> u128 {
    let x = v as u64;
    match op {
        1 => of_i16s(widen8(0, v).map(|v| v as i16)),
        2 => of_i16s(widen8(2, v).map(|v| v as i16)),
        3 => of_i32s(widen16(0, v).map(|v| v as i32)),
        4 => of_i32s(widen16(2, v).map(|v| v as i32)),
        5 => of_i64s(widen32(0, v).map(|v| v as i64)),
        6 => of_i64s(widen32(2, v).map(|v| v as i64)),
        7 => splat(15, x),
        8 => splat(16, x),
        9 => splat(17, x),
        10 => splat(18, x),
        _ => v,
    }
}
