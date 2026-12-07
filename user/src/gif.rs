//! GIF pictures (P6-TUF-92, the browser's step N1): GIF87a and GIF89a, the first frame only (the animation comes at
//! N4), global and local colour tables, interlaced frames, transparency (composited over white, as PNG). The frame
//! is placed on the logical screen; the rest of the screen is the background colour (white when transparent).
//! Written from the public "Graphics Interchange Format, Version 89a" (CompuServe, 1990) and the description of LZW
//! there (variable-length codes, least significant bit first, clear and end codes); no code from other decoders.
//! Included with `#[path]` together with `png.rs` (it returns a `png::Picture`).

use crate::png::{MAX_PIXELS, Picture};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub fn is_gif(data: &[u8]) -> bool {
    data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")
}

const WHITE: u32 = 0x00FF_FFFF;

fn le16(d: &[u8], at: usize) -> Result<usize, String> {
    match (d.get(at), d.get(at + 1)) {
        (Some(&a), Some(&b)) => Ok(a as usize | (b as usize) << 8),
        _ => Err(String::from("GIF taiat")),
    }
}

fn read_table(d: &[u8], at: usize, n: usize) -> Result<Vec<u32>, String> {
    let t = d.get(at..at + 3 * n).ok_or_else(|| String::from("GIF taiat: tabel de culori"))?;
    Ok(t.chunks(3).map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect())
}

/// The data sub-blocks starting at `at` joined; returns them and the position after the terminator.
fn sub_blocks(d: &[u8], mut at: usize) -> Result<(Vec<u8>, usize), String> {
    let mut out = Vec::new();
    loop {
        let n = *d.get(at).ok_or_else(|| String::from("GIF taiat: blocuri de date"))? as usize;
        at += 1;
        if n == 0 {
            return Ok((out, at));
        }
        out.extend_from_slice(d.get(at..at + n).ok_or_else(|| String::from("GIF taiat: blocuri de date"))?);
        at += n;
    }
}

/// Skips the sub-blocks starting at `at`.
fn skip_blocks(d: &[u8], mut at: usize) -> Result<usize, String> {
    loop {
        let n = *d.get(at).ok_or_else(|| String::from("GIF taiat"))? as usize;
        at += 1 + n;
        if n == 0 {
            return Ok(at);
        }
    }
}

/// LZW with variable code sizes (GIF Appendix F): `min` = the code size of the raw values; up to `count` indices.
fn lzw(data: &[u8], min: u32, count: usize) -> Result<Vec<u8>, String> {
    if !(2..=8).contains(&min) {
        return Err(String::from("GIF stricat: marime de cod LZW gresita"));
    }
    let clear = 1u32 << min;
    let end = clear + 1;
    // The dictionary: for each code, the code before it and its last byte; strings are rebuilt backwards.
    let mut prefix = vec![0u16; 4096];
    let mut last = vec![0u8; 4096];
    let mut first = vec![0u8; 4096];
    let mut len = vec![0u16; 4096];
    for i in 0..clear {
        last[i as usize] = i as u8;
        first[i as usize] = i as u8;
        len[i as usize] = 1;
    }
    let mut out = Vec::with_capacity(count);
    let (mut size, mut next) = (min + 1, end + 1);
    let mut prev: Option<u32> = None;
    let (mut acc, mut have, mut pos) = (0u32, 0u32, 0usize);
    while out.len() < count {
        while have < size {
            let Some(&b) = data.get(pos) else { return Ok(out) };
            pos += 1;
            acc |= (b as u32) << have;
            have += 8;
        }
        let code = acc & ((1 << size) - 1);
        acc >>= size;
        have -= size;
        if code == clear {
            size = min + 1;
            next = end + 1;
            prev = None;
            continue;
        }
        if code == end {
            break;
        }
        let Some(p) = prev else {
            if code >= clear {
                return Err(String::from("GIF stricat: primul cod LZW"));
            }
            out.push(code as u8);
            prev = Some(code);
            continue;
        };
        // The string of `code` (or, for the code being defined right now, prev's string + its first byte).
        let (src, extra) = if code < next { (code, None) } else if code == next { (p, Some(first[p as usize])) } else { return Err(String::from("GIF stricat: cod LZW inainte de vreme")) };
        let n = len[src as usize] as usize;
        let start = out.len();
        out.resize(start + n, 0);
        let mut c = src;
        for i in (0..n).rev() {
            out[start + i] = last[c as usize];
            c = prefix[c as usize] as u32;
        }
        if let Some(e) = extra {
            out.push(e);
        }
        let head = out[start];
        if next < 4096 {
            prefix[next as usize] = p as u16;
            last[next as usize] = head;
            first[next as usize] = first[p as usize];
            len[next as usize] = len[p as usize] + 1;
            next += 1;
            if next == 1 << size && size < 12 {
                size += 1;
            }
        }
        prev = Some(code);
    }
    out.truncate(count);
    Ok(out)
}

pub fn decode(data: &[u8]) -> Result<Picture, String> {
    decode_inner(data).map(|r| r.0)
}

/// The picture and its opacity per pixel (0 where the GIF is transparent, 255 elsewhere; empty when all opaque).
/// The pixels themselves stay composited over white, as `decode` gives them.
pub fn decode_alpha(data: &[u8]) -> Result<(Picture, Vec<u8>), String> {
    decode_inner(data)
}

fn decode_inner(data: &[u8]) -> Result<(Picture, Vec<u8>), String> {
    if !is_gif(data) {
        return Err(String::from("nu e GIF"));
    }
    let (sw, sh) = (le16(data, 6)?, le16(data, 8)?);
    let flags = *data.get(10).ok_or_else(|| String::from("GIF taiat"))?;
    let bg_index = data[11] as usize;
    let mut at = 13;
    let mut global = Vec::new();
    if flags & 0x80 != 0 {
        let n = 2 << (flags & 7);
        global = read_table(data, at, n)?;
        at += 3 * n;
    }
    let mut transparent: Option<usize> = None;
    loop {
        let b = *data.get(at).ok_or_else(|| String::from("GIF taiat: fara imagine"))?;
        at += 1;
        match b {
            0x21 => {
                // An extension: the graphic control one gives the transparent colour of the next frame.
                let label = *data.get(at).ok_or_else(|| String::from("GIF taiat"))?;
                if label == 0xF9 && data.get(at + 1) == Some(&4) {
                    let packed = *data.get(at + 2).ok_or_else(|| String::from("GIF taiat"))?;
                    transparent = if packed & 1 != 0 { Some(*data.get(at + 5).ok_or_else(|| String::from("GIF taiat"))? as usize) } else { None };
                }
                at = skip_blocks(data, at + 1)?;
            }
            0x2C => {
                let (fx, fy, fw, fh) = (le16(data, at)?, le16(data, at + 2)?, le16(data, at + 4)?, le16(data, at + 6)?);
                let f = *data.get(at + 8).ok_or_else(|| String::from("GIF taiat"))?;
                at += 9;
                let table = if f & 0x80 != 0 {
                    let n = 2 << (f & 7);
                    let t = read_table(data, at, n)?;
                    at += 3 * n;
                    t
                } else {
                    global.clone()
                };
                if table.is_empty() {
                    return Err(String::from("GIF fara tabel de culori"));
                }
                // A logical screen of 0 x 0 (some encoders): the frame's own size.
                let (w, h) = if sw == 0 || sh == 0 { (fx + fw, fy + fh) } else { (sw, sh) };
                if w == 0 || h == 0 || w * h > MAX_PIXELS || fw * fh > MAX_PIXELS {
                    return Err(format!("GIF prea mare sau gol: {}x{}", w, h));
                }
                let min = *data.get(at).ok_or_else(|| String::from("GIF taiat"))? as u32;
                let (codes, _) = sub_blocks(data, at + 1)?;
                let idx = lzw(&codes, min, fw * fh)?;
                // The screen: the background colour (white when the frame's background is transparent).
                let bg = if transparent == Some(bg_index) || global.is_empty() { WHITE } else { global.get(bg_index).copied().unwrap_or(WHITE) };
                let mut pixels = vec![bg; w * h];
                // What the frame does not cover is transparent when the GIF has transparency.
                let mut alpha = vec![if transparent.is_some() { 0u8 } else { 255 }; w * h];
                let interlaced = f & 0x40 != 0;
                // The rows of an interlaced frame come in four passes: every 8th from 0, every 8th from 4, every 4th
                // from 2, every 2nd from 1.
                let rows: Vec<usize> = if interlaced {
                    let mut r = Vec::with_capacity(fh);
                    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                        r.extend((start..fh).step_by(step));
                    }
                    r
                } else {
                    (0..fh).collect()
                };
                for (i, &row) in rows.iter().enumerate() {
                    let y = fy + row;
                    if y >= h {
                        continue;
                    }
                    for col in 0..fw {
                        let x = fx + col;
                        let Some(&v) = idx.get(i * fw + col) else { break };
                        if x >= w || transparent == Some(v as usize) {
                            continue;
                        }
                        pixels[y * w + x] = table.get(v as usize).copied().unwrap_or(0);
                        alpha[y * w + x] = 255;
                    }
                }
                let anim = if has_more_frames(data, at + 1) { ", animat (primul cadru)" } else { "" };
                if alpha.iter().all(|&a| a == 255) {
                    alpha = Vec::new();
                }
                return Ok((Picture { width: w, height: h, pixels, kind: format!("GIF {} culori{}", table.len(), anim) }, alpha));
            }
            0x3B => return Err(String::from("GIF fara imagine")),
            _ => return Err(format!("GIF stricat: bloc necunoscut 0x{:02x}", b)),
        }
    }
}

/// True when another frame follows the first one's data (starting at its LZW sub-blocks).
fn has_more_frames(data: &[u8], blocks: usize) -> bool {
    let Ok(mut at) = skip_blocks(data, blocks) else { return false };
    while let Some(&b) = data.get(at) {
        match b {
            0x2C => return true,
            0x21 => match skip_blocks(data, at + 2) {
                Ok(n) => at = n,
                Err(_) => return false,
            },
            _ => return false,
        }
    }
    false
}
