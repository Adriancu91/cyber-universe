//! One rectangle of at most 64 x 64 pixels to bytes and back. `PROTOCOL.md` 3.3.

use crate::{Error, PALETTE, RAW, SOLID, TILE, TOKENS};
use alloc::vec::Vec;

/// The most colors of a `PALETTE` tile.
const PALETTE_MAX: usize = 16;

/// Token bytes: the top two bits say what, the low six how many (minus one) or which color.
const LEFT: u8 = 0x00;
const ABOVE: u8 = 0x40;
const KNOWN: u8 = 0x80;
const NEW: u8 = 0xC0;
const LONG_LEFT: u8 = 0xC1;
const LONG_ABOVE: u8 = 0xC2;

/// The place of a color in the table of 64 recent colors (both sides compute it the same way).
#[inline]
fn slot(c: u32) -> usize {
    (c.wrapping_mul(0x9E37_79B1) >> 26) as usize
}

fn put_rgb(out: &mut Vec<u8>, c: u32) {
    out.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
}

/// Bits of one palette index.
fn bits_for(colors: usize) -> usize {
    match colors {
        0..=2 => 1,
        3..=4 => 2,
        _ => 4,
    }
}

/// The colors of `px` in the order they appear, or `None` past [`PALETTE_MAX`].
fn palette(px: &[u32]) -> Option<([u32; PALETTE_MAX], usize)> {
    let mut colors = [0u32; PALETTE_MAX];
    let mut n = 0;
    let mut last = None;
    for &p in px {
        if last == Some(p) {
            continue;
        }
        last = Some(p);
        if !colors[..n].contains(&p) {
            if n == PALETTE_MAX {
                return None;
            }
            colors[n] = p;
            n += 1;
        }
    }
    Some((colors, n))
}

/// Writes `px` (`w` pixels a row, row after row) after `out`, in its shortest form. Returns the kind.
pub fn encode(px: &[u32], w: usize, out: &mut Vec<u8>) -> u8 {
    let raw = px.len() * 3;
    let pal = palette(px);
    if let Some((c, 1)) = pal {
        put_rgb(out, c[0]);
        return SOLID;
    }
    let h = px.len() / w;
    let packed = pal.map(|(_, n)| 1 + 3 * n + (w * bits_for(n)).div_ceil(8) * h).filter(|&n| n < raw);
    let limit = packed.unwrap_or(raw);
    let start = out.len();
    if tokens(px, w, out, limit) {
        return TOKENS;
    }
    out.truncate(start);
    if let (Some(_), Some((colors, n))) = (packed, pal) {
        out.push(n as u8);
        colors[..n].iter().for_each(|&c| put_rgb(out, c));
        let bits = bits_for(n);
        for row in px.chunks(w) {
            let (mut byte, mut have) = (0u8, 0);
            for p in row {
                let i = colors[..n].iter().position(|c| c == p).unwrap_or(0) as u8;
                byte = byte << bits | i;
                have += bits;
                if have == 8 {
                    out.push(byte);
                    (byte, have) = (0, 0);
                }
            }
            if have > 0 {
                out.push(byte << (8 - have));
            }
        }
        return PALETTE;
    }
    px.iter().for_each(|&p| put_rgb(out, p));
    RAW
}

fn put_run(out: &mut Vec<u8>, short: u8, long: u8, n: usize) {
    if n <= 64 {
        out.push(short | (n - 1) as u8);
    } else {
        out.push(long);
        out.extend_from_slice(&(n as u16).to_le_bytes());
    }
}

/// The token form; `false` when it would not be shorter than `limit` bytes (what was written must be dropped).
fn tokens(px: &[u32], w: usize, out: &mut Vec<u8>, limit: usize) -> bool {
    let end = out.len() + limit;
    let mut table = [0u32; 64];
    let mut i = 0;
    while i < px.len() {
        if out.len() + 4 >= end {
            return false;
        }
        let before = if i == 0 { 0 } else { px[i - 1] };
        let left = px[i..].iter().take_while(|&&p| p == before).count();
        let above = if i < w { 0 } else { px[i..].iter().zip(&px[i - w..]).take_while(|(a, b)| a == b).count() };
        if above > left {
            put_run(out, ABOVE, LONG_ABOVE, above);
            i += above;
        } else if left > 0 {
            put_run(out, LEFT, LONG_LEFT, left);
            i += left;
        } else {
            let (c, s) = (px[i], slot(px[i]));
            if table[s] == c {
                out.push(KNOWN | s as u8);
            } else {
                table[s] = c;
                out.push(NEW);
                put_rgb(out, c);
            }
            i += 1;
        }
    }
    out.len() < end
}

/// The bytes of a frame, read from the front.
pub struct Reader<'a> {
    pub data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (a, b) = self.data.split_at_checked(n).ok_or(Error::Length)?;
        self.data = b;
        Ok(a)
    }
    pub fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn rgb(&mut self) -> Result<u32, Error> {
        let b = self.take(3)?;
        Ok(u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]))
    }
}

/// Reads a `w` x `h` rectangle of the given kind into `px` (cleared first).
pub fn decode(kind: u8, w: usize, h: usize, r: &mut Reader, px: &mut Vec<u32>) -> Result<(), Error> {
    debug_assert!(w <= TILE && h <= TILE);
    let count = w * h;
    px.clear();
    match kind {
        SOLID => px.resize(count, r.rgb()?),
        PALETTE => {
            let n = r.u8()? as usize;
            if !(2..=PALETTE_MAX).contains(&n) {
                return Err(Error::Tile);
            }
            let mut colors = [0u32; PALETTE_MAX];
            for c in &mut colors[..n] {
                *c = r.rgb()?;
            }
            let bits = bits_for(n);
            let mask = (1u8 << bits) - 1;
            for _ in 0..h {
                let row = r.take((w * bits).div_ceil(8))?;
                for x in 0..w {
                    let at = x * bits;
                    let i = (row[at / 8] >> (8 - bits - at % 8) & mask) as usize;
                    if i >= n {
                        return Err(Error::Tile);
                    }
                    px.push(colors[i]);
                }
            }
        }
        TOKENS => {
            let mut table = [0u32; 64];
            while px.len() < count {
                let t = r.u8()?;
                let few = (t & 63) as usize + 1;
                match t {
                    0x00..=0x3F => left(px, few, count)?,
                    0x40..=0x7F => above(px, few, count, w)?,
                    0x80..=0xBF => px.push(table[few - 1]),
                    NEW => {
                        let c = r.rgb()?;
                        table[slot(c)] = c;
                        px.push(c);
                    }
                    LONG_LEFT => left(px, r.u16()? as usize, count)?,
                    LONG_ABOVE => above(px, r.u16()? as usize, count, w)?,
                    _ => return Err(Error::Tile),
                }
            }
        }
        RAW => {
            for b in r.take(count * 3)?.chunks_exact(3) {
                px.push(u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]));
            }
        }
        _ => return Err(Error::Tile),
    }
    Ok(())
}

fn left(px: &mut Vec<u32>, n: usize, count: usize) -> Result<(), Error> {
    if n == 0 || n > count - px.len() {
        return Err(Error::Tile);
    }
    let c = px.last().copied().unwrap_or(0);
    px.resize(px.len() + n, c);
    Ok(())
}

fn above(px: &mut Vec<u32>, n: usize, count: usize, w: usize) -> Result<(), Error> {
    if n == 0 || n > count - px.len() || px.len() < w {
        return Err(Error::Tile);
    }
    for _ in 0..n {
        px.push(px[px.len() - w]);
    }
    Ok(())
}
