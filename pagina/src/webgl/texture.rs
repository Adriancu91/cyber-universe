//! Pictures of WebGL: their formats, how they are read from and written to memory, and how shaders look at them
//! (OpenGL ES 3.0, chapter 3.8; the formats of section 3.8.3).

use super::run::{Dim, Lane, Level, TexOp, W, exp2, flo, from_half, log2, sqrt, to_half};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Unorm,
    Snorm,
    Float,
    Int,
    Uint,
    Depth,
    DepthStencil,
    Stencil,
}

/// A sized format of the standard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Format {
    pub gl: u32,
    /// The format it is given in (`RGBA`, `RED_INTEGER` …).
    pub outer: u32,
    pub kind: Kind,
    /// Bits of red, green, blue, alpha (or depth, stencil).
    pub bits: [u8; 4],
    pub srgb: bool,
    /// 0 = no, 1 = yes, 2 = only with an extension for float pictures
    pub draw: u8,
    pub filter: bool,
    /// The types it may be given in.
    pub types: &'static [u32],
}

pub const BYTE: u32 = 0x1400;
pub const UBYTE: u32 = 0x1401;
pub const SHORT: u32 = 0x1402;
pub const USHORT: u32 = 0x1403;
pub const INT: u32 = 0x1404;
pub const UINT: u32 = 0x1405;
pub const FLOAT: u32 = 0x1406;
pub const HALF: u32 = 0x140B;
pub const HALF_OES: u32 = 0x8D61;
const S565: u32 = 0x8363;
const S4444: u32 = 0x8033;
const S5551: u32 = 0x8034;
const I2101010: u32 = 0x8368;
const I111110: u32 = 0x8C3B;
const I5999: u32 = 0x8C3E;
const I248: u32 = 0x84FA;
const F32248: u32 = 0x8DAD;

pub const RED: u32 = 0x1903;
pub const RG: u32 = 0x8227;
pub const RGB: u32 = 0x1907;
pub const RGBA: u32 = 0x1908;
pub const ALPHA: u32 = 0x1906;
pub const LUM: u32 = 0x1909;
pub const LUM_A: u32 = 0x190A;
pub const DEPTH: u32 = 0x1902;
pub const DEPTH_STENCIL: u32 = 0x84F9;
const RED_I: u32 = 0x8D94;
const RG_I: u32 = 0x8228;
const RGB_I: u32 = 0x8D98;
pub const RGBA_I: u32 = 0x8D99;
pub const RGBA8: u32 = 0x8058;
pub const SRGB: u32 = 0x8C40;
pub const SRGB_A: u32 = 0x8C42;

macro_rules! formats {
    ($($gl:literal $outer:ident $kind:ident [$($b:literal),*] $srgb:literal $draw:literal $filter:literal [$($t:ident),*];)*) => {
        &[$(Format { gl: $gl, outer: $outer, kind: Kind::$kind, bits: [$($b),*], srgb: $srgb, draw: $draw, filter: $filter, types: &[$($t),*] }),*]
    };
}
pub const FORMATS: &[Format] = formats![
    0x8058 RGBA Unorm [8, 8, 8, 8] false 1 true [UBYTE];
    0x8051 RGB Unorm [8, 8, 8, 0] false 1 true [UBYTE];
    0x8C43 RGBA Unorm [8, 8, 8, 8] true 1 true [UBYTE];
    0x8C41 RGB Unorm [8, 8, 8, 0] true 0 true [UBYTE];
    0x8229 RED Unorm [8, 0, 0, 0] false 1 true [UBYTE];
    0x822B RG Unorm [8, 8, 0, 0] false 1 true [UBYTE];
    0x8D62 RGB Unorm [5, 6, 5, 0] false 1 true [UBYTE, S565];
    0x8057 RGBA Unorm [5, 5, 5, 1] false 1 true [UBYTE, S5551, I2101010];
    0x8056 RGBA Unorm [4, 4, 4, 4] false 1 true [UBYTE, S4444];
    0x8059 RGBA Unorm [10, 10, 10, 2] false 1 true [I2101010];
    0x8F94 RED Snorm [8, 0, 0, 0] false 0 true [BYTE];
    0x8F95 RG Snorm [8, 8, 0, 0] false 0 true [BYTE];
    0x8F96 RGB Snorm [8, 8, 8, 0] false 0 true [BYTE];
    0x8F97 RGBA Snorm [8, 8, 8, 8] false 0 true [BYTE];
    0x822D RED Float [16, 0, 0, 0] false 2 true [HALF, FLOAT];
    0x822F RG Float [16, 16, 0, 0] false 2 true [HALF, FLOAT];
    0x881B RGB Float [16, 16, 16, 0] false 0 true [HALF, FLOAT];
    0x881A RGBA Float [16, 16, 16, 16] false 2 true [HALF, FLOAT];
    0x822E RED Float [32, 0, 0, 0] false 2 false [FLOAT];
    0x8230 RG Float [32, 32, 0, 0] false 2 false [FLOAT];
    0x8815 RGB Float [32, 32, 32, 0] false 0 false [FLOAT];
    0x8814 RGBA Float [32, 32, 32, 32] false 2 false [FLOAT];
    0x8C3A RGB Float [11, 11, 10, 0] false 2 true [I111110, HALF, FLOAT];
    0x8C3D RGB Float [9, 9, 9, 0] false 0 true [I5999, HALF, FLOAT];
    0x8232 RED_I Uint [8, 0, 0, 0] false 1 false [UBYTE];
    0x8231 RED_I Int [8, 0, 0, 0] false 1 false [BYTE];
    0x8234 RED_I Uint [16, 0, 0, 0] false 1 false [USHORT];
    0x8233 RED_I Int [16, 0, 0, 0] false 1 false [SHORT];
    0x8236 RED_I Uint [32, 0, 0, 0] false 1 false [UINT];
    0x8235 RED_I Int [32, 0, 0, 0] false 1 false [INT];
    0x8238 RG_I Uint [8, 8, 0, 0] false 1 false [UBYTE];
    0x8237 RG_I Int [8, 8, 0, 0] false 1 false [BYTE];
    0x823A RG_I Uint [16, 16, 0, 0] false 1 false [USHORT];
    0x8239 RG_I Int [16, 16, 0, 0] false 1 false [SHORT];
    0x823C RG_I Uint [32, 32, 0, 0] false 1 false [UINT];
    0x823B RG_I Int [32, 32, 0, 0] false 1 false [INT];
    0x8D7D RGB_I Uint [8, 8, 8, 0] false 0 false [UBYTE];
    0x8D8F RGB_I Int [8, 8, 8, 0] false 0 false [BYTE];
    0x8D77 RGB_I Uint [16, 16, 16, 0] false 0 false [USHORT];
    0x8D89 RGB_I Int [16, 16, 16, 0] false 0 false [SHORT];
    0x8D71 RGB_I Uint [32, 32, 32, 0] false 0 false [UINT];
    0x8D83 RGB_I Int [32, 32, 32, 0] false 0 false [INT];
    0x8D7C RGBA_I Uint [8, 8, 8, 8] false 1 false [UBYTE];
    0x8D8E RGBA_I Int [8, 8, 8, 8] false 1 false [BYTE];
    0x906F RGBA_I Uint [10, 10, 10, 2] false 1 false [I2101010];
    0x8D76 RGBA_I Uint [16, 16, 16, 16] false 1 false [USHORT];
    0x8D88 RGBA_I Int [16, 16, 16, 16] false 1 false [SHORT];
    0x8D70 RGBA_I Uint [32, 32, 32, 32] false 1 false [UINT];
    0x8D82 RGBA_I Int [32, 32, 32, 32] false 1 false [INT];
    0x81A5 DEPTH Depth [16, 0, 0, 0] false 1 false [USHORT, UINT];
    0x81A6 DEPTH Depth [24, 0, 0, 0] false 1 false [UINT];
    0x8CAC DEPTH Depth [32, 0, 0, 0] false 1 false [FLOAT];
    0x88F0 DEPTH_STENCIL DepthStencil [24, 8, 0, 0] false 1 false [I248];
    0x8CAD DEPTH_STENCIL DepthStencil [32, 8, 0, 0] false 1 false [F32248];
    0x8D48 DEPTH_STENCIL Stencil [0, 8, 0, 0] false 1 false [UBYTE];
    // The old ones have no size of their own: here are numbers that the standard does not use.
    0x1906 ALPHA Unorm [0, 0, 0, 8] false 0 true [UBYTE];
    0x1909 LUM Unorm [8, 8, 8, 0] false 0 true [UBYTE];
    0x190A LUM_A Unorm [8, 8, 8, 8] false 0 true [UBYTE];
    0xF0001 ALPHA Float [0, 0, 0, 16] false 0 true [HALF, FLOAT];
    0xF0002 LUM Float [16, 16, 16, 0] false 0 true [HALF, FLOAT];
    0xF0003 LUM_A Float [16, 16, 16, 16] false 0 true [HALF, FLOAT];
    0xF0011 ALPHA Float [0, 0, 0, 32] false 0 false [FLOAT];
    0xF0012 LUM Float [32, 32, 32, 0] false 0 false [FLOAT];
    0xF0013 LUM_A Float [32, 32, 32, 32] false 0 false [FLOAT];
    // Compressed (S3TC); kept open.
    0x83F0 RGB Unorm [8, 8, 8, 0] false 0 true [];
    0x83F1 RGBA Unorm [8, 8, 8, 8] false 0 true [];
    0x83F2 RGBA Unorm [8, 8, 8, 8] false 0 true [];
    0x83F3 RGBA Unorm [8, 8, 8, 8] false 0 true [];
    0x8C4C RGB Unorm [8, 8, 8, 0] true 0 true [];
    0x8C4D RGBA Unorm [8, 8, 8, 8] true 0 true [];
    0x8C4E RGBA Unorm [8, 8, 8, 8] true 0 true [];
    0x8C4F RGBA Unorm [8, 8, 8, 8] true 0 true [];
];

pub fn sized(gl: u32) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.gl == gl)
}
/// The sized format of `texImage2D(…, internal, …, format, type)`; `None` = they do not go together.
pub fn format_for(internal: u32, format: u32, kind: u32) -> Option<&'static Format> {
    let kind = if kind == HALF_OES { HALF } else { kind };
    if internal == format || (internal == SRGB && format == SRGB) {
        let float = |h: u32, f: u32| match kind {
            HALF => h,
            FLOAT => f,
            _ => 0,
        };
        return sized(match (format, kind) {
            (RGBA, UBYTE) => RGBA8,
            (RGBA, S4444) => 0x8056,
            (RGBA, S5551) => 0x8057,
            (RGB, UBYTE) => 0x8051,
            (RGB, S565) => 0x8D62,
            (ALPHA | LUM | LUM_A, UBYTE) => format,
            (RGBA, _) => float(0x881A, 0x8814),
            (RGB, _) => float(0x881B, 0x8815),
            (ALPHA, _) => float(0xF0001, 0xF0011),
            (LUM, _) => float(0xF0002, 0xF0012),
            (LUM_A, _) => float(0xF0003, 0xF0013),
            (DEPTH, USHORT) => 0x81A5,
            (DEPTH, UINT) => 0x81A6,
            (DEPTH_STENCIL, I248) => 0x88F0,
            (SRGB, UBYTE) => 0x8C41,
            (SRGB_A, UBYTE) => 0x8C43,
            _ => return None,
        });
    }
    sized(internal).filter(|f| f.outer == format && f.types.contains(&kind))
}
pub fn compressed(gl: u32) -> bool {
    matches!(gl, 0x83F0..=0x83F3 | 0x8C4C..=0x8C4F)
}

/// Bytes for one pixel, and the size of one part (for alignment).
pub fn pixel_size(format: u32, kind: u32) -> Option<(usize, usize)> {
    let n = channels(format)?;
    Some(match kind {
        BYTE | UBYTE => (n, 1),
        SHORT | USHORT | HALF | HALF_OES => (2 * n, 2),
        INT | UINT | FLOAT => (4 * n, 4),
        S565 if n == 3 => (2, 2),
        S4444 | S5551 if n == 4 => (2, 2),
        I2101010 if n == 4 => (4, 4),
        I111110 | I5999 if n == 3 => (4, 4),
        I248 if format == DEPTH_STENCIL => (4, 4),
        F32248 if format == DEPTH_STENCIL => (8, 4),
        _ => return None,
    })
}
pub fn channels(format: u32) -> Option<usize> {
    Some(match format {
        RED | RED_I | ALPHA | LUM | DEPTH => 1,
        RG | RG_I | LUM_A | DEPTH_STENCIL => 2,
        RGB | RGB_I | SRGB => 3,
        RGBA | RGBA_I | SRGB_A => 4,
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub enum Store {
    Bytes(Vec<[u8; 4]>),
    Floats(Vec<[f32; 4]>),
    /// Whole numbers, with or without sign.
    Ints(Vec<[u32; 4]>),
    Depth(Vec<f32>),
}

/// One level of a texture (all its layers), or a renderbuffer, or a part of the canvas. Rows from the bottom up.
#[derive(Clone, Debug)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub d: u32,
    pub format: &'static Format,
    pub store: Store,
    pub stencil: Vec<u8>,
}

impl Image {
    /// All zero (alpha 1 where the format has none, depth 1 only when asked for).
    pub fn new(format: &'static Format, w: u32, h: u32, d: u32) -> Image {
        let n = w as usize * h as usize * d as usize;
        let one = format.bits[3] == 0;
        let store = match format.kind {
            Kind::Unorm if format.bits[0] <= 8 => Store::Bytes(vec![[0, 0, 0, if one { 255 } else { 0 }]; n]),
            Kind::Unorm | Kind::Snorm | Kind::Float => Store::Floats(vec![[0.0, 0.0, 0.0, one as u8 as f32]; n]),
            Kind::Int | Kind::Uint => Store::Ints(vec![[0, 0, 0, one as u32]; n]),
            Kind::Depth | Kind::DepthStencil => Store::Depth(vec![0.0; n]),
            Kind::Stencil => Store::Depth(Vec::new()),
        };
        let stencil = if matches!(format.kind, Kind::DepthStencil | Kind::Stencil) { vec![0; n] } else { Vec::new() };
        Image { w, h, d, format, store, stencil }
    }
    pub fn empty() -> Image {
        Image { w: 0, h: 0, d: 0, format: &FORMATS[0], store: Store::Bytes(Vec::new()), stencil: Vec::new() }
    }
    pub fn place(&self, x: u32, y: u32, z: u32) -> usize {
        (z as usize * self.h as usize + y as usize) * self.w as usize + x as usize
    }
    /// The pixel as numbers (bits of whole numbers for `Ints`).
    pub fn get(&self, i: usize) -> [f32; 4] {
        match &self.store {
            Store::Bytes(v) => v.get(i).map_or([0.0; 4], |p| p.map(|b| b as f32 * (1.0 / 255.0))),
            Store::Floats(v) => v.get(i).copied().unwrap_or([0.0; 4]),
            Store::Ints(v) => v.get(i).map_or([0.0; 4], |p| p.map(f32::from_bits)),
            Store::Depth(v) => [v.get(i).copied().unwrap_or(0.0), 0.0, 0.0, 1.0],
        }
    }
    /// Writes a pixel as the format can keep it.
    pub fn put(&mut self, i: usize, p: [f32; 4]) {
        let f = self.format;
        match &mut self.store {
            Store::Bytes(v) => {
                if let Some(x) = v.get_mut(i) {
                    *x = to_bytes(f, p);
                }
            }
            Store::Floats(v) => {
                if let Some(x) = v.get_mut(i) {
                    for k in 0..4 {
                        x[k] = keep(f, k, p[k]);
                    }
                }
            }
            Store::Ints(v) => {
                if let Some(x) = v.get_mut(i) {
                    for k in 0..4 {
                        x[k] = keep_int(f, k, p[k].to_bits());
                    }
                }
            }
            Store::Depth(v) => {
                if let Some(x) = v.get_mut(i) {
                    *x = p[0];
                }
            }
        }
    }
    pub fn bytes(&self) -> usize {
        self.stencil.len()
            + match &self.store {
                Store::Bytes(v) => 4 * v.len(),
                Store::Floats(v) => 16 * v.len(),
                Store::Ints(v) => 16 * v.len(),
                Store::Depth(v) => 4 * v.len(),
            }
    }
}

fn round(x: f32) -> f32 {
    flo(x + 0.5)
}
pub fn to_bytes(f: &Format, p: [f32; 4]) -> [u8; 4] {
    let mut o = [0; 4];
    for k in 0..4 {
        o[k] = match f.bits[k] {
            8 => (p[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            0 => [0, 0, 0, 255][k],
            b => {
                let m = ((1u32 << b) - 1) as f32;
                (round(p[k].clamp(0.0, 1.0) * m) * 255.0 / m + 0.5) as u8
            }
        };
    }
    o
}
fn keep(f: &Format, k: usize, v: f32) -> f32 {
    let b = f.bits[k];
    if b == 0 {
        return [0.0, 0.0, 0.0, 1.0][k];
    }
    match f.kind {
        Kind::Unorm => {
            let m = ((1u32 << b) - 1) as f32;
            round(v.clamp(0.0, 1.0) * m) / m
        }
        Kind::Snorm => {
            let m = ((1u32 << (b - 1)) - 1) as f32;
            round(v.clamp(-1.0, 1.0) * m) / m
        }
        _ if b == 16 => from_half(to_half(v)),
        _ if b < 16 => v.max(0.0),
        _ => v,
    }
}
fn keep_int(f: &Format, k: usize, v: u32) -> u32 {
    match f.bits[k] {
        0 => (k == 3) as u32,
        32 => v,
        b if f.kind == Kind::Int => (v as i32).clamp(-(1 << (b - 1)), (1 << (b - 1)) - 1) as u32,
        b => v.min((1 << b) - 1),
    }
}

pub fn from_srgb(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { exp2(2.4 * log2((v + 0.055) / 1.055)) }
}
pub fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * exp2(log2(v) / 2.4) - 0.055 }
}

/// A float without sign, with 5 bits of exponent and `m` bits after it.
fn small(v: u32, m: u32) -> f32 {
    from_half((v << (10 - m)) & 0x7fff)
}
fn to_small(v: f32, m: u32) -> u32 {
    if v.is_nan() {
        return (31 << m) | 1;
    }
    let h = to_half(v.max(0.0).min(if m == 6 { 65024.0 } else { 64512.0 }));
    h >> (10 - m)
}

/// Reads one pixel given by a script. Numbers come as numbers (normalized ones between 0 and 1 or -1 and 1), whole ones
/// as bits, depth and stencil as the first two.
pub fn read_pixel(b: &[u8], format: u32, kind: u32) -> [f32; 4] {
    let n = channels(format).unwrap_or(4);
    let whole = matches!(format, RED_I | RG_I | RGB_I | RGBA_I);
    let u16_at = |i: usize| b.get(i..i + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |i: usize| b.get(i..i + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let mut p = [0.0f32; 4];
    match kind {
        S565 => {
            let v = u16_at(0);
            p = [(v >> 11) as f32 / 31.0, (v >> 5 & 63) as f32 / 63.0, (v & 31) as f32 / 31.0, 1.0];
        }
        S4444 => {
            let v = u16_at(0);
            p = [12, 8, 4, 0].map(|s| (v >> s & 15) as f32 / 15.0);
        }
        S5551 => {
            let v = u16_at(0);
            p = [(v >> 11) as f32 / 31.0, (v >> 6 & 31) as f32 / 31.0, (v >> 1 & 31) as f32 / 31.0, (v & 1) as f32];
        }
        I2101010 => {
            let v = u32_at(0);
            let q = [v & 1023, v >> 10 & 1023, v >> 20 & 1023, v >> 30];
            p = if whole { q.map(f32::from_bits) } else { [q[0] as f32 / 1023.0, q[1] as f32 / 1023.0, q[2] as f32 / 1023.0, q[3] as f32 / 3.0] };
        }
        I111110 => {
            let v = u32_at(0);
            p = [small(v & 0x7ff, 6), small(v >> 11 & 0x7ff, 6), small(v >> 22, 5), 1.0];
        }
        I5999 => {
            let v = u32_at(0);
            let k = exp2((v >> 27) as f32 - 24.0);
            p = [(v & 511) as f32 * k, (v >> 9 & 511) as f32 * k, (v >> 18 & 511) as f32 * k, 1.0];
        }
        I248 => {
            let v = u32_at(0);
            p = [((v >> 8) as f64 / 16_777_215.0) as f32, (v & 255) as f32, 0.0, 0.0];
        }
        F32248 => p = [f32::from_bits(u32_at(0)).clamp(0.0, 1.0), (u32_at(4) & 255) as f32, 0.0, 0.0],
        _ => {
            for (k, o) in p.iter_mut().enumerate().take(n) {
                *o = match (kind, whole) {
                    (UBYTE, false) => b.get(k).copied().unwrap_or(0) as f32 / 255.0,
                    (UBYTE, true) => f32::from_bits(b.get(k).copied().unwrap_or(0) as u32),
                    (BYTE, false) => (b.get(k).copied().unwrap_or(0) as i8 as f32 / 127.0).max(-1.0),
                    (BYTE, true) => f32::from_bits(b.get(k).copied().unwrap_or(0) as i8 as i32 as u32),
                    (HALF | HALF_OES, _) => from_half(u16_at(2 * k) as u32),
                    (USHORT, true) => f32::from_bits(u16_at(2 * k) as u32),
                    (SHORT, true) => f32::from_bits(u16_at(2 * k) as i16 as i32 as u32),
                    (USHORT, false) => u16_at(2 * k) as f32 / 65535.0,
                    (UINT, false) => (u32_at(4 * k) as f64 / u32::MAX as f64) as f32,
                    _ => f32::from_bits(u32_at(4 * k)),
                };
            }
            let one = if whole { f32::from_bits(1) } else { 1.0 };
            p = match format {
                ALPHA => [0.0, 0.0, 0.0, p[0]],
                LUM => [p[0], p[0], p[0], 1.0],
                LUM_A => [p[0], p[0], p[0], p[1]],
                RED | RED_I => [p[0], 0.0, 0.0, one],
                RG | RG_I => [p[0], p[1], 0.0, one],
                RGB | RGB_I | SRGB => [p[0], p[1], p[2], one],
                _ => p,
            };
        }
    }
    p
}

/// Writes one pixel for a script (`readPixels`, and pictures made into textures).
pub fn write_pixel(out: &mut Vec<u8>, p: [f32; 4], format: u32, kind: u32) {
    let q = match format {
        ALPHA => [p[3], 0.0, 0.0, 0.0],
        LUM_A => [p[0], p[3], 0.0, 0.0],
        _ => p,
    };
    let m = |v: f32, k: f32| round(v.clamp(0.0, 1.0) * k) as u32;
    match kind {
        S565 => out.extend(((m(q[0], 31.0) << 11 | m(q[1], 63.0) << 5 | m(q[2], 31.0)) as u16).to_le_bytes()),
        S4444 => out.extend(((m(q[0], 15.0) << 12 | m(q[1], 15.0) << 8 | m(q[2], 15.0) << 4 | m(q[3], 15.0)) as u16).to_le_bytes()),
        S5551 => out.extend(((m(q[0], 31.0) << 11 | m(q[1], 31.0) << 6 | m(q[2], 31.0) << 1 | m(q[3], 1.0)) as u16).to_le_bytes()),
        I2101010 if format == RGBA_I => out.extend((q[0].to_bits().min(1023) | q[1].to_bits().min(1023) << 10 | q[2].to_bits().min(1023) << 20 | q[3].to_bits().min(3) << 30).to_le_bytes()),
        I2101010 => out.extend((m(q[0], 1023.0) | m(q[1], 1023.0) << 10 | m(q[2], 1023.0) << 20 | m(q[3], 3.0) << 30).to_le_bytes()),
        I111110 => out.extend((to_small(q[0], 6) | to_small(q[1], 6) << 11 | to_small(q[2], 5) << 22).to_le_bytes()),
        I5999 => {
            let c = [q[0], q[1], q[2]].map(|v| if v > 0.0 { v.min(65408.0) } else { 0.0 });
            let top = c[0].max(c[1]).max(c[2]);
            let mut e = (if top > 0.0 { flo(log2(top)) } else { -16.0 }).max(-16.0) + 16.0;
            if round(top * exp2(24.0 - e)) >= 512.0 {
                e += 1.0;
            }
            let v = c.map(|v| round(v * exp2(24.0 - e)) as u32);
            out.extend((v[0] | v[1] << 9 | v[2] << 18 | (e as u32) << 27).to_le_bytes());
        }
        _ => {
            let whole = matches!(format, RED_I | RG_I | RGB_I | RGBA_I);
            for v in q.iter().take(channels(format).unwrap_or(4)) {
                match (kind, whole) {
                    (UBYTE, false) => out.push(m(*v, 255.0) as u8),
                    (UBYTE | BYTE, true) => out.push(v.to_bits() as u8),
                    (BYTE, false) => out.push(round(v.clamp(-1.0, 1.0) * 127.0) as i8 as u8),
                    (HALF | HALF_OES, _) => out.extend((to_half(*v) as u16).to_le_bytes()),
                    (USHORT | SHORT, true) => out.extend((v.to_bits() as u16).to_le_bytes()),
                    (USHORT, false) => out.extend((m(*v, 65535.0) as u16).to_le_bytes()),
                    _ => out.extend(v.to_bits().to_le_bytes()),
                }
            }
        }
    }
}

/// The blocks of S3TC ("EXT_texture_compression_s3tc"), as open pixels.
pub fn blocks(gl: u32, w: u32, h: u32, data: &[u8], image: &mut Image, x0: u32, y0: u32, z: u32) {
    let kind = match gl {
        0x83F0 | 0x8C4C => 0,
        0x83F1 | 0x8C4D => 1,
        0x83F2 | 0x8C4E => 2,
        _ => 3,
    };
    let size = if kind < 2 { 8 } else { 16 };
    for (i, b) in data.chunks_exact(size).enumerate() {
        let i = i as u32;
        let across = w.div_ceil(4).max(1);
        let (bx, by) = (i % across * 4, i / across * 4);
        let c = &b[size - 8..];
        let (c0, c1) = (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]));
        let open = |v: u16| {
            let (r, g, b) = ((v >> 11) as u32, (v >> 5 & 63) as u32, (v & 31) as u32);
            [(r << 3 | r >> 2), (g << 2 | g >> 4), (b << 3 | b >> 2), 255]
        };
        let (p, q) = (open(c0), open(c1));
        let mix = |a: u32, b: u32, d: u32| core::array::from_fn::<u32, 4, _>(|k| if k == 3 { 255 } else { (a * p[k] + b * q[k]) / d });
        let four = if kind > 1 || c0 > c1 { [p, q, mix(2, 1, 3), mix(1, 2, 3)] } else { [p, q, mix(1, 1, 2), [0, 0, 0, if kind == 1 { 0 } else { 255 }]] };
        let codes = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        for k in 0..16u32 {
            let (x, y) = (bx + k % 4, by + k / 4);
            if x >= w || y >= h {
                continue;
            }
            let mut o = four[(codes >> (2 * k) & 3) as usize];
            if kind == 2 {
                let a = b[(k / 2) as usize] as u32 >> (4 * (k % 2)) & 15;
                o[3] = a * 17;
            } else if kind == 3 {
                let (a0, a1) = (b[0] as u32, b[1] as u32);
                let bits = (0..6).fold(0u64, |s, j| s | (b[2 + j] as u64) << (8 * j));
                let c = (bits >> (3 * k) & 7) as u32;
                o[3] = match c {
                    0 => a0,
                    1 => a1,
                    _ if a0 > a1 => ((8 - c) * a0 + (c - 1) * a1) / 7,
                    6 => 0,
                    7 => 255,
                    _ => ((6 - c) * a0 + (c - 1) * a1) / 5,
                };
            }
            if x0 + x < image.w && y0 + y < image.h {
                let at = image.place(x0 + x, y0 + y, z);
                if let Store::Bytes(v) = &mut image.store
                    && let Some(t) = v.get_mut(at)
                {
                    *t = o.map(|v| v as u8);
                }
            }
        }
    }
}

// ---- how a texture is seen

#[derive(Clone, Debug)]
pub struct Look {
    pub min: u32,
    pub mag: u32,
    pub wrap: [u32; 3],
    pub min_lod: f32,
    pub max_lod: f32,
    pub compare: bool,
    pub func: u32,
    pub aniso: f32,
}

impl Look {
    pub fn new() -> Look {
        Look { min: 0x2702, mag: 0x2601, wrap: [0x2901; 3], min_lod: -1000.0, max_lod: 1000.0, compare: false, func: 0x0203, aniso: 1.0 }
    }
}

pub struct Bound<'a> {
    pub dim: Dim,
    /// One list of levels, or six (the faces of a cube).
    pub faces: &'a [Vec<Image>],
    pub look: &'a Look,
    pub base: usize,
    pub last: usize,
}

#[derive(Default)]
pub struct Units<'a> {
    pub list: Vec<Option<Bound<'a>>>,
    pub srgb: &'a [f32],
}

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

#[inline]
fn wrap(i: i32, n: i32, how: u32) -> i32 {
    match how {
        0x812F => i.clamp(0, n - 1),
        0x8370 => {
            let k = i.rem_euclid(2 * n);
            if k < n { k } else { 2 * n - 1 - k }
        }
        _ => {
            if i >= 0 && i < n {
                i
            } else {
                i.rem_euclid(n)
            }
        }
    }
}

impl Bound<'_> {
    fn image(&self, face: usize, level: usize) -> Option<&Image> {
        self.faces.get(face)?.get(level).filter(|i| i.w > 0)
    }
    fn texel(&self, m: &Image, x: i32, y: i32, z: i32, srgb: &[f32]) -> [f32; 4] {
        let i = m.place(x as u32, y as u32, z as u32);
        if m.format.srgb
            && let Store::Bytes(v) = &m.store
        {
            let p = v.get(i).copied().unwrap_or([0; 4]);
            let s = |b: u8| srgb.get(b as usize).copied().unwrap_or(0.0);
            return [s(p[0]), s(p[1]), s(p[2]), p[3] as f32 / 255.0];
        }
        m.get(i)
    }
    /// One level, with or without a filter; `c` = the place, 0 to 1; `reference` = the depth to compare with.
    fn level(&self, face: usize, level: usize, c: [f32; 3], linear: bool, op: &TexOp, reference: Option<f32>, srgb: &[f32]) -> [f32; 4] {
        let Some(m) = self.image(face, level) else { return BLACK };
        // Nearly everything that is ever drawn: a flat picture of bytes.
        if let (Store::Bytes(v), true, None, [0, 0, 0]) = (&m.store, !m.format.srgb && matches!(self.dim, Dim::D2 | Dim::Cube), reference, op.offset) {
            return quick(v, m.w as i32, m.h as i32, c, linear, if self.dim == Dim::Cube { [0x812F; 2] } else { [self.look.wrap[0], self.look.wrap[1]] });
        }
        let wraps = if self.dim == Dim::Cube { [0x812F; 3] } else { self.look.wrap };
        let (w, h, d) = (m.w as i32, m.h as i32, m.d as i32);
        // (Not a number, or far away: somewhere near 0.)
        let fine = |v: f32| if v.abs() < 1.0e9 { v } else { 0.0 };
        let (u, v) = (fine(c[0] * w as f32) + op.offset[0] as f32, fine(c[1] * h as f32) + op.offset[1] as f32);
        let deep = self.dim == Dim::D3;
        let test = |p: [f32; 4]| match reference {
            Some(r) if self.look.compare => [compare(self.look.func, r, p[0]) as u8 as f32, 0.0, 0.0, 1.0],
            _ => p,
        };
        let layer = match self.dim {
            Dim::Layers => (flo(fine(c[2]) + 0.5) as i32).clamp(0, d - 1),
            _ => 0,
        };
        if !linear {
            let z = if deep { wrap(flo(fine(c[2] * d as f32)) as i32 + op.offset[2], d, wraps[2]) } else { layer };
            return test(self.texel(m, wrap(flo(u) as i32, w, wraps[0]), wrap(flo(v) as i32, h, wraps[1]), z, srgb));
        }
        let (u, v) = (u - 0.5, v - 0.5);
        let (fu, fv) = (flo(u), flo(v));
        let (a, b) = (u - fu, v - fv);
        let (x0, y0) = (fu as i32, fv as i32);
        let (x1, y1) = (wrap(x0 + 1, w, wraps[0]), wrap(y0 + 1, h, wraps[1]));
        let (x0, y0) = (wrap(x0, w, wraps[0]), wrap(y0, h, wraps[1]));
        let flat = |z: i32| {
            let p = [self.texel(m, x0, y0, z, srgb), self.texel(m, x1, y0, z, srgb), self.texel(m, x0, y1, z, srgb), self.texel(m, x1, y1, z, srgb)].map(test);
            let k = [(1.0 - a) * (1.0 - b), a * (1.0 - b), (1.0 - a) * b, a * b];
            core::array::from_fn::<f32, 4, _>(|i| p[0][i] * k[0] + p[1][i] * k[1] + p[2][i] * k[2] + p[3][i] * k[3])
        };
        if !deep {
            return flat(layer);
        }
        let t = fine(c[2] * d as f32) + op.offset[2] as f32 - 0.5;
        let ft = flo(t);
        let (p, q) = (flat(wrap(ft as i32, d, wraps[2])), flat(wrap(ft as i32 + 1, d, wraps[2])));
        core::array::from_fn(|i| p[i] + (q[i] - p[i]) * (t - ft))
    }
}

fn quick(v: &[[u8; 4]], w: i32, h: i32, c: [f32; 3], linear: bool, wraps: [u32; 2]) -> [f32; 4] {
    let (x, y) = (c[0] * w as f32, c[1] * h as f32);
    let (x, y) = (if x.abs() < 1.0e9 { x } else { 0.0 }, if y.abs() < 1.0e9 { y } else { 0.0 });
    let around = |i: i32, n: i32, how: u32| if (i as u32) < n as u32 { i } else { wrap(i, n, how) };
    const K: f32 = 1.0 / 255.0;
    if !linear {
        let i = around(flo(y) as i32, h, wraps[1]) as usize * w as usize + around(flo(x) as i32, w, wraps[0]) as usize;
        return v.get(i).copied().unwrap_or([0; 4]).map(|b| b as f32 * K);
    }
    let (x, y) = (x - 0.5, y - 0.5);
    let (fx, fy) = (flo(x), flo(y));
    let (a, b) = (x - fx, y - fy);
    let (x0, y0) = (fx as i32, fy as i32);
    let (x1, y1) = (around(x0 + 1, w, wraps[0]) as usize, around(y0 + 1, h, wraps[1]) as usize * w as usize);
    let (x0, y0) = (around(x0, w, wraps[0]) as usize, around(y0, h, wraps[1]) as usize * w as usize);
    let g = |i: usize| v.get(i).copied().unwrap_or([0; 4]).map(|b| b as f32);
    let (p, q, r, s) = (g(y0 + x0), g(y0 + x1), g(y1 + x0), g(y1 + x1));
    let k = [(1.0 - a) * (1.0 - b) * K, a * (1.0 - b) * K, (1.0 - a) * b * K, a * b * K];
    core::array::from_fn(|i| p[i] * k[0] + q[i] * k[1] + r[i] * k[2] + s[i] * k[3])
}

pub fn compare(func: u32, a: f32, b: f32) -> bool {
    match func {
        0x0200 => false,
        0x0201 => a < b,
        0x0202 => a == b,
        0x0203 => a <= b,
        0x0204 => a > b,
        0x0205 => a != b,
        0x0206 => a >= b,
        _ => true,
    }
}

/// The face of a cube that a direction goes through: its number, and how to find the place on it.
fn face_of(v: [f32; 3]) -> usize {
    let a = v.map(f32::abs);
    if a[0] >= a[1] && a[0] >= a[2] {
        (v[0] < 0.0) as usize
    } else if a[1] >= a[2] {
        2 + (v[1] < 0.0) as usize
    } else {
        4 + (v[2] < 0.0) as usize
    }
}
fn on_face(face: usize, v: [f32; 3]) -> [f32; 2] {
    let [x, y, z] = v;
    let (s, t, m) = match face {
        0 => (-z, -y, x),
        1 => (z, -y, -x),
        2 => (x, z, y),
        3 => (x, -z, -y),
        4 => (x, -y, z),
        _ => (-x, -y, -z),
    };
    let k = 0.5 / m.max(1.0e-30);
    [s * k + 0.5, t * k + 0.5]
}

impl Units<'_> {
    pub fn sample(&self, op: &TexOp, unit: u32, args: &[Lane], on: u32) -> [Lane; 4] {
        let mut out = [[0u32; W], [0; W], [0; W], [1.0f32.to_bits(); W]];
        let Some(b) = self.list.get(unit as usize).and_then(|u| u.as_ref()).filter(|b| b.dim == op.dim) else {
            return out;
        };
        let g = |k: usize, i: usize| f32::from_bits(args[k][i]);
        let whole = |k: usize, i: usize| args[k][i] as i32;
        let mut give = |i: usize, p: [f32; 4]| {
            for k in 0..4 {
                out[k][i] = p[k].to_bits();
            }
        };
        match op.level {
            Level::Size | Level::Fetch => {
                for i in 0..W {
                    if on >> i & 1 == 0 {
                        continue;
                    }
                    let l = whole(4, i);
                    let m = if l >= 0 { b.image(0, b.base + l as usize) } else { None };
                    let Some(m) = m else {
                        give(i, [0.0; 4]);
                        continue;
                    };
                    if op.level == Level::Size {
                        give(i, [m.w, m.h, m.d, 0].map(f32::from_bits));
                        continue;
                    }
                    let (x, y) = (whole(0, i).wrapping_add(op.offset[0]), whole(1, i).wrapping_add(op.offset[1]));
                    let z = if op.dim == Dim::D2 { 0 } else { whole(2, i).wrapping_add(op.offset[2]) };
                    let inside = x >= 0 && y >= 0 && z >= 0 && x < m.w as i32 && y < m.h as i32 && z < m.d as i32;
                    give(i, if inside { b.texel(m, x, y, z, self.srgb) } else { [0.0; 4] });
                }
                return out;
            }
            _ => {}
        }
        let look = b.look;
        let levels = matches!(look.min, 0x2700..=0x2703);
        let mag_linear = look.mag == 0x2601;
        let min_linear = matches!(look.min, 0x2601 | 0x2701 | 0x2703);
        let between = matches!(look.min, 0x2702 | 0x2703);
        let Some(first) = b.image(0, b.base) else { return out };
        let size = [first.w as f32, first.h as f32, if op.dim == Dim::D3 { first.d as f32 } else { 0.0 }];
        // What is seen does not depend on the level: no need to know it.
        let plain = !levels && mag_linear == min_linear;
        let mut lod = [0.0f32; W];
        if !plain && op.level != Level::Given {
            let length = |d: [f32; 3]| d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            for q in [0, 2, 8, 10] {
                if on >> q & 0x33 == 0 {
                    continue;
                }
                let four = [q, q + 1, q + 4, q + 5];
                if op.level == Level::Own {
                    let r = if op.dim == Dim::Cube {
                        let v = |i: usize| [g(0, i), g(1, i), g(2, i)];
                        let f = face_of(v(four.into_iter().find(|i| on >> i & 1 != 0).unwrap_or(q)));
                        let p = [q, q + 1, q + 4].map(|i| on_face(f, v(i)));
                        let d = |a: [f32; 2], b: [f32; 2]| length([(a[0] - b[0]) * size[0], (a[1] - b[1]) * size[1], 0.0]);
                        d(p[1], p[0]).max(d(p[2], p[0]))
                    } else {
                        let d = |a: usize, b: usize| length(core::array::from_fn(|k| (g(k, a) - g(k, b)) * size[k]));
                        d(q + 1, q).max(d(q + 4, q))
                    };
                    let l = 0.5 * log2(r);
                    for i in four {
                        lod[i] = l + g(4, i);
                    }
                } else {
                    for i in four {
                        let (dx, dy) = ([g(5, i), g(6, i), g(7, i)], [g(8, i), g(9, i), g(10, i)]);
                        let r = if op.dim == Dim::Cube {
                            let v = [g(0, i), g(1, i), g(2, i)];
                            let f = face_of(v);
                            let p = on_face(f, v);
                            let d = |e: [f32; 3]| {
                                let n = on_face(f, [v[0] + e[0], v[1] + e[1], v[2] + e[2]]);
                                length([(n[0] - p[0]) * size[0], (n[1] - p[1]) * size[1], 0.0])
                            };
                            d(dx).max(d(dy))
                        } else {
                            let d = |e: [f32; 3]| length(core::array::from_fn(|k| if k == 2 && op.dim == Dim::Layers { 0.0 } else { e[k] * size[k] }));
                            d(dx).max(d(dy))
                        };
                        lod[i] = 0.5 * log2(r);
                    }
                }
            }
        }
        for i in 0..W {
            if on >> i & 1 == 0 {
                continue;
            }
            let mut c = [g(0, i), g(1, i), g(2, i)];
            let mut face = 0;
            if op.dim == Dim::Cube {
                face = face_of(c);
                let p = on_face(face, c);
                c = [p[0], p[1], 0.0];
            }
            let reference = op.compare.then(|| if matches!(first.format.gl, 0x8CAC | 0x8CAD) { g(3, i) } else { g(3, i).clamp(0.0, 1.0) });
            let l = if op.level == Level::Given { g(4, i) } else { lod[i] };
            let l = if l.is_nan() { 0.0 } else { l.max(look.min_lod).min(look.max_lod) };
            let one = |level: usize, linear: bool| b.level(face, level, c, linear, op, reference, self.srgb);
            let p = if plain || l <= 0.0 {
                one(b.base, if plain { min_linear } else { mag_linear })
            } else if !levels {
                one(b.base, min_linear)
            } else {
                let most = (b.last - b.base.min(b.last)) as f32;
                let l = l.min(most);
                if between {
                    let f = flo(l);
                    let (k, t) = (b.base + f as usize, l - f);
                    let p = one(k.min(b.last), min_linear);
                    if t > 0.0 {
                        let q = one((k + 1).min(b.last), min_linear);
                        core::array::from_fn(|i| p[i] + (q[i] - p[i]) * t)
                    } else {
                        p
                    }
                } else {
                    one(b.base + flo(l + 0.499_99) as usize, min_linear)
                }
            };
            give(i, p);
        }
        out
    }
}

/// The smaller levels of a picture, each from the one before it.
pub fn smaller(m: &Image, deep: bool, srgb: &[f32]) -> Image {
    let (w, h, d) = ((m.w / 2).max(1), (m.h / 2).max(1), if deep { (m.d / 2).max(1) } else { m.d });
    let mut o = Image::new(m.format, w, h, d);
    let s = m.format.srgb;
    let read = |x: u32, y: u32, z: u32| {
        let p = m.get(m.place(x.min(m.w - 1), y.min(m.h - 1), z.min(m.d - 1)));
        if s { [0, 1, 2, 3].map(|k| if k == 3 { p[3] } else { srgb.get((p[k] * 255.0 + 0.5) as usize).copied().unwrap_or(0.0) }) } else { p }
    };
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0f32; 4];
                let zs = if deep { [2 * z, 2 * z + 1] } else { [z, z] };
                for zz in zs {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = read(2 * x + dx, 2 * y + dy, zz);
                        for k in 0..4 {
                            sum[k] += p[k] * 0.125;
                        }
                    }
                }
                if s {
                    for v in &mut sum[..3] {
                        *v = to_srgb(*v);
                    }
                }
                let i = o.place(x, y, z);
                o.put(i, sum);
            }
        }
    }
    o
}

/// The middle of the length of a vector, for the rasterizer.
pub fn root(x: f32) -> f32 {
    sqrt(x)
}
