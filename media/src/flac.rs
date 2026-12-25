//! FLAC, written from RFC 9639 ("Free Lossless Audio Codec", December 2024): the native stream (`fLaC`, the
//! metadata blocks, the frames with their four kinds of subframes, the joined channels, both blocking strategies,
//! CRC-8 and CRC-16). A frame that is broken is left out and the next one is looked for, as section 9.1 suggests.

use crate::bits::Bits;
use crate::{Limit, Samples, Sound};
use alloc::vec;
use alloc::vec::Vec;

/// What STREAMINFO says (RFC 9639, 8.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub min_block: u32,
    pub max_block: u32,
    pub rate: u32,
    pub channels: u32,
    pub bits: u32,
    /// 0 = not known.
    pub total: u64,
}

/// Where the ID3v2 tag that some files start with ends.
fn after_id3(b: &[u8]) -> usize {
    if b.len() >= 10 && &b[..3] == b"ID3" && b[6..10].iter().all(|x| x & 0x80 == 0) {
        let n = b[6..10].iter().fold(0usize, |a, &x| a << 7 | x as usize);
        let footer = if b[5] & 0x10 != 0 { 10 } else { 0 };
        10 + n + footer
    } else {
        0
    }
}

pub fn is_flac(b: &[u8]) -> bool {
    let at = after_id3(b);
    b.get(at..at + 4) == Some(b"fLaC")
}

/// STREAMINFO, and where the first frame starts.
pub fn info(b: &[u8]) -> Option<(Info, usize)> {
    let mut at = after_id3(b);
    if b.get(at..at + 4)? != b"fLaC" {
        return None;
    }
    at += 4;
    let mut info = None;
    loop {
        let h = *b.get(at)?;
        let len = (*b.get(at + 1)? as usize) << 16 | (*b.get(at + 2)? as usize) << 8 | *b.get(at + 3)? as usize;
        let body = b.get(at + 4..at + 4 + len)?;
        if info.is_none() {
            // STREAMINFO must come first.
            if h & 0x7F != 0 || len < 34 {
                return None;
            }
            let mut r = Bits::new(body);
            let i = Info {
                min_block: r.u(16)?,
                max_block: r.u(16)?,
                rate: {
                    r.skip(48)?;
                    r.u(20)?
                },
                channels: r.u(3)? + 1,
                bits: r.u(5)? + 1,
                total: r.u64(36)?,
            };
            if i.bits < 4 {
                return None;
            }
            info = Some(i);
        }
        at += 4 + len;
        if h & 0x80 != 0 {
            return Some((info?, at));
        }
    }
}

const fn crc8_table() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x80 != 0 { c << 1 ^ 0x07 } else { c << 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
const fn crc16_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000 != 0 { c << 1 ^ 0x8005 } else { c << 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static CRC8: [u8; 256] = crc8_table();
static CRC16: [u16; 256] = crc16_table();

/// CRC-8 of a frame header (polynomial x^8 + x^2 + x + 1).
pub fn crc8(b: &[u8]) -> u8 {
    b.iter().fold(0, |c, &x| CRC8[(c ^ x) as usize])
}
/// CRC-16 of a frame (polynomial x^16 + x^15 + x^2 + 1).
pub fn crc16(b: &[u8]) -> u16 {
    b.iter().fold(0, |c, &x| c << 8 ^ CRC16[((c >> 8) as u8 ^ x) as usize])
}

/// The frame header (RFC 9639, 9.1).
struct Header {
    block: usize,
    channels: usize,
    /// 0 independent, 1 left/side, 2 side/right, 3 mid/side.
    joint: u8,
    bits: u32,
    /// Bytes.
    len: usize,
}

fn header(b: &[u8], info: &Info) -> Option<Header> {
    let mut r = Bits::new(b);
    if r.u(15)? != 0x7FFC {
        return None;
    }
    let variable = r.bit()?;
    let (bs, sr, ch, ss) = (r.u(4)?, r.u(4)?, r.u(4)?, r.u(3)?);
    if r.bit()? {
        return None;
    }
    // The coded frame or sample number, like UTF-8 (9.1.5).
    let first = r.u(8)?;
    let more = match (first as u8).leading_ones() {
        0 => 0,
        n @ 2..=6 => n - 1,
        7 if variable => 6,
        _ => return None,
    };
    for _ in 0..more {
        if r.u(2)? != 0b10 {
            return None;
        }
        r.skip(6)?;
    }
    let block = match bs {
        0 => return None,
        1 => 192,
        2..=5 => 576 << (bs - 2),
        6 => r.u(8)? as usize + 1,
        7 => r.u(16)? as usize + 1,
        _ => 256 << (bs - 8),
    };
    match sr {
        12 => {
            r.skip(8)?;
        }
        13 | 14 => {
            r.skip(16)?;
        }
        15 => return None,
        _ => {}
    }
    let (channels, joint) = match ch {
        0..=7 => (ch as usize + 1, 0),
        8..=10 => (2, ch as u8 - 7),
        _ => return None,
    };
    let bits = match ss {
        0 => info.bits,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        7 => 32,
        _ => return None,
    };
    let at = r.bytes();
    if crc8(b.get(..at)?) != *b.get(at)? {
        return None;
    }
    Some(Header { block, channels, joint, bits, len: at + 1 })
}

/// The residual of one subframe, added to `out[order..]` (9.2.7).
fn residual(r: &mut Bits, out: &mut [i64], order: usize) -> Option<()> {
    let n = out.len();
    let wide = match r.u(2)? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let parts = r.u(4)?;
    let each = n >> parts;
    if each << parts != n || each < order {
        return None;
    }
    let (pbits, escape) = if wide { (5, 31) } else { (4, 15) };
    let mut i = order;
    for p in 0..1usize << parts {
        let end = (p + 1) * each;
        let k = r.u(pbits)?;
        if k == escape {
            let w = r.u(5)?;
            for v in &mut out[i..end] {
                *v = r.s(w)?;
            }
        } else {
            for v in &mut out[i..end] {
                // A quotient this long cannot make a residual that fits 32 bits.
                let q = r.unary(if k >= 32 { 0 } else { u32::MAX >> k })? as u64;
                let u = q << k | r.u(k)? as u64;
                *v = (u >> 1) as i64 ^ -((u & 1) as i64);
            }
        }
        i = end;
    }
    Some(())
}

fn fits(v: i64, bits: u32) -> bool {
    let h = 1i64 << (bits - 1);
    (-h..h).contains(&v)
}

/// One subframe of `bits` bits into `out` (9.2).
fn subframe(r: &mut Bits, out: &mut [i64], bits: u32) -> Option<()> {
    if r.bit()? {
        return None;
    }
    let kind = r.u(6)?;
    let mut wasted = 0;
    if r.bit()? {
        wasted = r.unary(bits)? + 1;
        if wasted >= bits {
            return None;
        }
    }
    let bits = bits - wasted;
    let n = out.len();
    match kind {
        0 => {
            let v = r.s(bits)?;
            out.iter_mut().for_each(|x| *x = v);
        }
        1 => {
            for x in out.iter_mut() {
                *x = r.s(bits)?;
            }
        }
        8..=12 => {
            let order = (kind - 8) as usize;
            if order > n {
                return None;
            }
            for x in &mut out[..order] {
                *x = r.s(bits)?;
            }
            residual(r, out, order)?;
            for i in order..n {
                let p = match order {
                    0 => 0,
                    1 => out[i - 1],
                    2 => 2 * out[i - 1] - out[i - 2],
                    3 => 3 * out[i - 1] - 3 * out[i - 2] + out[i - 3],
                    _ => 4 * out[i - 1] - 6 * out[i - 2] + 4 * out[i - 3] - out[i - 4],
                };
                out[i] = out[i].wrapping_add(p);
                if !fits(out[i], bits) {
                    return None;
                }
            }
        }
        32..=63 => {
            let order = (kind - 31) as usize;
            if order > n {
                return None;
            }
            for x in &mut out[..order] {
                *x = r.s(bits)?;
            }
            let precision = r.u(4)? + 1;
            if precision == 16 {
                return None;
            }
            let shift = r.s(5)?;
            if shift < 0 {
                return None;
            }
            let mut c = [0i64; 32];
            for x in &mut c[..order] {
                *x = r.s(precision)?;
            }
            residual(r, out, order)?;
            for i in order..n {
                let mut sum = 0i64;
                for (j, k) in c[..order].iter().enumerate() {
                    sum = sum.wrapping_add(k.wrapping_mul(out[i - 1 - j]));
                }
                out[i] = out[i].wrapping_add(sum >> shift);
                if !fits(out[i], bits) {
                    return None;
                }
            }
        }
        _ => return None,
    }
    if wasted > 0 {
        out.iter_mut().for_each(|x| *x <<= wasted);
    }
    Some(())
}

/// One frame at the start of `b`: its samples appended to `ch`. The length in bytes.
fn frame(b: &[u8], info: &Info, ch: &mut [Vec<i32>], work: &mut [Vec<i64>], spent: &mut u64) -> Option<usize> {
    let h = header(b, info)?;
    if h.channels != ch.len() || h.bits != info.bits || (info.max_block >= 16 && h.block > info.max_block as usize) {
        return None;
    }
    *spent += (h.block * h.channels) as u64;
    if *spent > WORK {
        return None;
    }
    let mut r = Bits::new(b);
    r.skip(h.len * 8)?;
    for (c, w) in work.iter_mut().enumerate().take(h.channels) {
        w.clear();
        w.resize(h.block, 0);
        let side = matches!((h.joint, c), (1, 1) | (2, 0) | (3, 1));
        subframe(&mut r, w, h.bits + side as u32)?;
    }
    r.align();
    let end = r.bytes();
    let want = u16::from_be_bytes([*b.get(end)?, *b.get(end + 1)?]);
    if crc16(&b[..end]) != want {
        return None;
    }
    if h.joint != 0 {
        let (a, rest) = work.split_at_mut(1);
        let (a, s) = (&mut a[0], &mut rest[0]);
        for i in 0..h.block {
            let (x, y) = (a[i], s[i]);
            (a[i], s[i]) = match h.joint {
                1 => (x, x - y),
                2 => (x + y, y),
                _ => {
                    let m = x << 1 | (y & 1);
                    ((m + y) >> 1, (m - y) >> 1)
                }
            };
        }
    }
    if work.iter().take(h.channels).any(|w| w.iter().any(|&v| !fits(v, h.bits))) {
        return None;
    }
    for (c, w) in ch.iter_mut().zip(work.iter()) {
        c.extend(w.iter().map(|&v| v as i32));
    }
    Some(end + 2)
}

/// Samples worked out in all, good frames and broken ones: so that a file full of false starts cannot keep us forever.
const WORK: u64 = 1 << 31;

/// The whole stream.
pub fn decode(b: &[u8], limit: Limit) -> Option<Sound> {
    run(b, limit, None)
}

/// Where the good frames are: (first byte, length in bytes).
pub fn frames(b: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let _ = run(b, Limit::default(), Some(&mut spans));
    spans
}

fn run(b: &[u8], limit: Limit, mut spans: Option<&mut Vec<(usize, usize)>>) -> Option<Sound> {
    let (info, mut at) = info(b)?;
    let n = info.channels as usize;
    let most = (limit.samples / n) as u64;
    let want = if info.total == 0 { most } else { info.total.min(most) };
    let mut ch: Vec<Vec<i32>> = vec![Vec::new(); n];
    if info.total != 0 {
        for c in ch.iter_mut() {
            c.reserve(want.min(b.len() as u64 * 4).min(1 << 24) as usize);
        }
    }
    let mut work: Vec<Vec<i64>> = vec![Vec::new(); n];
    let mut spent = 0u64;
    while at + 2 <= b.len() && (ch[0].len() as u64) < want && spent <= WORK {
        if b[at] == 0xFF && b[at + 1] & 0xFE == 0xF8 {
            if let Some(len) = frame(&b[at..], &info, &mut ch, &mut work, &mut spent) {
                if let Some(s) = spans.as_deref_mut() {
                    s.push((at, len));
                }
                at += len;
                continue;
            }
        }
        at += 1;
    }
    let keep = (want.min(ch[0].len() as u64)) as usize;
    ch.iter_mut().for_each(|c| c.truncate(keep));
    Some(Sound { rate: info.rate, samples: Samples::Int { bits: info.bits, ch } })
}

/// FLAC in Ogg (RFC 9639, 10.1): the first packet is `\x7FFLAC`, the version, the number of header packets and the
/// native `fLaC` with STREAMINFO; then the other metadata blocks, one per packet; then one frame per packet.
pub fn is_ogg_flac(b: &[u8]) -> bool {
    crate::ogg::is_ogg(b) && crate::ogg::stream(b, |p| p.starts_with(b"\x7FFLAC"), 64).is_some()
}

pub fn decode_ogg(b: &[u8], limit: Limit) -> Option<Sound> {
    let packets = crate::ogg::stream(b, |p| p.starts_with(b"\x7FFLAC"), b.len())?;
    let first = &packets.first()?.data;
    if first.get(5)? != &1 || first.get(9..13)? != b"fLaC" {
        return None;
    }
    let info = first.get(13..13 + 4 + 34)?;
    if info[0] & 0x7F != 0 {
        return None;
    }
    let mut native = Vec::with_capacity(b.len());
    native.extend_from_slice(b"fLaC");
    native.push(0x80);
    native.extend_from_slice(&info[1..]);
    // The other header packets are metadata blocks (their number may be 0 = not said): what is not a frame is left out.
    for p in &packets[1..] {
        if p.data.len() >= 2 && p.data[0] == 0xFF && p.data[1] & 0xFE == 0xF8 {
            native.extend_from_slice(&p.data);
        }
    }
    decode(&native, limit)
}
