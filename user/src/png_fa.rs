//! A PNG writer (P6-TUF-18, the screenshot program): 8-bit RGB, each row filtered with the cheapest of None / Sub / Up
//! (the smallest sum of absolute differences, the usual rule of thumb), compressed with the DEFLATE of `arhiva.rs`.
//! Format: the PNG specification (W3C) and RFC 1950 (zlib); our own code. The kernel's `gfx/png.rs` writes only gray,
//! uncompressed pictures (for the live channel) and stays as it is.

use crate::arhiva::{crc32, deflate};
use alloc::vec::Vec;

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for part in data.chunks(5552) {
        for &x in part {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

/// The PNG file of a `w` x `h` picture (`pixels` 0x00RRGGBB, row after row).
pub fn encode(w: usize, h: usize, pixels: &[u32]) -> Vec<u8> {
    let stride = w * 3;
    let mut raw = Vec::with_capacity(h * (stride + 1));
    let mut prev = alloc::vec![0u8; stride];
    let mut row = alloc::vec![0u8; stride];
    let mut cand = [alloc::vec![0u8; stride], alloc::vec![0u8; stride], alloc::vec![0u8; stride]];
    for y in 0..h {
        for (x, p) in pixels[y * w..y * w + w].iter().enumerate() {
            row[x * 3] = (p >> 16) as u8;
            row[x * 3 + 1] = (p >> 8) as u8;
            row[x * 3 + 2] = *p as u8;
        }
        for i in 0..stride {
            let left = if i >= 3 { row[i - 3] } else { 0 };
            cand[0][i] = row[i];
            cand[1][i] = row[i].wrapping_sub(left);
            cand[2][i] = row[i].wrapping_sub(prev[i]);
        }
        let cost = |c: &Vec<u8>| c.iter().map(|&b| (b as i8).unsigned_abs() as u64).sum::<u64>();
        let best = (0..3).min_by_key(|&k| cost(&cand[k])).unwrap_or(0);
        raw.push(best as u8); // filter type: 0 None, 1 Sub, 2 Up
        raw.extend_from_slice(&cand[best]);
        core::mem::swap(&mut prev, &mut row);
    }
    let mut z = Vec::with_capacity(raw.len() / 4 + 64);
    z.extend_from_slice(&[0x78, 0x01]);
    z.extend_from_slice(&deflate(&raw));
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = Vec::with_capacity(z.len() + 64);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bits, RGB, deflate, adaptive filters, no interlace
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
