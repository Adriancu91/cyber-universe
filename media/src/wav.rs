//! WAV: the RIFF container (and its big-endian twin RIFX, and RF64 / BW64 for files over 4 GiB) with the
//! `fmt ` chunk of Microsoft's WAVEFORMATEX / WAVEFORMATEXTENSIBLE. Kinds of samples: whole numbers of 8 (unsigned),
//! 16, 24 and 32 bits, floating point of 32 and 64 bits, and A-law and µ-law (ITU-T G.711).

use crate::{Limit, Samples, Sound};
use alloc::vec::Vec;

pub fn is_wav(b: &[u8]) -> bool {
    matches!(b.get(..4), Some(b"RIFF" | b"RIFX" | b"RF64" | b"BW64")) && b.get(8..12) == Some(b"WAVE")
}

struct Form {
    tag: u16,
    channels: usize,
    rate: u32,
    align: usize,
    bits: u32,
}

/// One G.711 µ-law byte as a 16-bit sample.
pub fn mu_law(x: u8) -> i16 {
    let u = !x;
    let (exp, man) = ((u >> 4) & 7, (u & 0x0F) as i32);
    let v = ((man << 3) + 0x84) << exp;
    (if u & 0x80 != 0 { 0x84 - v } else { v - 0x84 }) as i16
}

/// One G.711 A-law byte as a 16-bit sample.
pub fn a_law(x: u8) -> i16 {
    let a = x ^ 0x55;
    let (exp, man) = ((a >> 4) & 7, (a & 0x0F) as i32);
    let v = if exp == 0 { (man << 4) + 8 } else { ((man << 4) + 0x108) << (exp - 1) };
    (if a & 0x80 != 0 { v } else { -v }) as i16
}

pub fn decode(b: &[u8], limit: Limit) -> Option<Sound> {
    if !is_wav(b) {
        return None;
    }
    let big = &b[..4] == b"RIFX";
    let wide = matches!(&b[..4], b"RF64" | b"BW64");
    let u16_at = |i: usize| -> Option<u16> {
        let x: [u8; 2] = b.get(i..i.checked_add(2)?)?.try_into().ok()?;
        Some(if big { u16::from_be_bytes(x) } else { u16::from_le_bytes(x) })
    };
    let u32_at = |i: usize| -> Option<u32> {
        let x: [u8; 4] = b.get(i..i.checked_add(4)?)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(x) } else { u32::from_le_bytes(x) })
    };
    let u64_at = |i: usize| -> Option<u64> { Some(u32_at(i)? as u64 | (u32_at(i + 4)? as u64) << 32) };
    let (mut at, mut form, mut data64) = (12usize, None, None);
    loop {
        let name = b.get(at..at.checked_add(4)?)?;
        let mut len = u32_at(at + 4)? as u64;
        let body = at + 8;
        match name {
            b"ds64" if wide => data64 = u64_at(body + 8),
            b"fmt " => {
                let mut tag = u16_at(body)?;
                if tag == 0xFFFE {
                    tag = u16_at(body + 24)?;
                }
                form = Some(Form {
                    tag,
                    channels: u16_at(body + 2)? as usize,
                    rate: u32_at(body + 4)?,
                    align: u16_at(body + 12)? as usize,
                    bits: u16_at(body + 14)? as u32,
                });
            }
            b"data" => {
                if wide && len == 0xFFFF_FFFF {
                    len = data64.unwrap_or(u64::MAX);
                }
                let f = form?;
                let end = (body as u64).saturating_add(len).min(b.len() as u64) as usize;
                return samples(b.get(body..end)?, &f, big, limit);
            }
            _ => {}
        }
        at = (body as u64).checked_add(len + len % 2)?.try_into().ok()?;
    }
}

fn samples(d: &[u8], f: &Form, big: bool, limit: Limit) -> Option<Sound> {
    let n = f.channels;
    let size = match (f.tag, f.bits) {
        (1, 1..=8) | (6 | 7, 8) => 1,
        (1, 9..=16) => 2,
        (1, 17..=24) => 3,
        (1, 25..=32) | (3, 32) => 4,
        (3, 64) => 8,
        _ => return None,
    };
    if n == 0 || n > 64 || f.rate == 0 || f.align < size * n {
        return None;
    }
    let frames = (d.len() / f.align).min(limit.samples / n);
    let mut word = |x: &[u8]| -> u64 {
        let mut v = 0u64;
        for i in 0..size {
            v |= (x[if big { size - 1 - i } else { i }] as u64) << (8 * i);
        }
        v
    };
    let each = |c: usize, read: &mut dyn FnMut(&[u8]) -> u64| -> Vec<u64> {
        (0..frames).map(|i| read(&d[i * f.align + c * size..][..size])).collect()
    };
    let samples = match f.tag {
        3 if size == 4 => Samples::Float((0..n).map(|c| each(c, &mut word).into_iter().map(|v| f32::from_bits(v as u32)).collect()).collect()),
        3 => Samples::Double((0..n).map(|c| each(c, &mut word).into_iter().map(f64::from_bits).collect()).collect()),
        6 | 7 => {
            let g: fn(u8) -> i16 = if f.tag == 6 { a_law } else { mu_law };
            Samples::Int { bits: 16, ch: (0..n).map(|c| each(c, &mut word).into_iter().map(|v| g(v as u8) as i32).collect()).collect() }
        }
        _ => {
            let bits = size as u32 * 8;
            let ch = (0..n)
                .map(|c| {
                    each(c, &mut word)
                        .into_iter()
                        .map(|v| if size == 1 { v as i32 - 128 } else { ((v as u32) << (32 - bits)) as i32 >> (32 - bits) })
                        .collect()
                })
                .collect();
            Samples::Int { bits, ch }
        }
    };
    Some(Sound { rate: f.rate, samples })
}
