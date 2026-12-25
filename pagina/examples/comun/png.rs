//! Pictures for the test runner: PNG (PNG 1.2) and the first frame of a GIF (GIF89a), plain BMP of 24 and 32 bits. The browser has its own.

use super::inflate::unpack;

pub fn decode(_kind: &str, b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if b.starts_with(b"GIF8") {
        gif(b)
    } else if b.starts_with(b"BM") {
        bmp(b)
    } else if cyber_media::jpeg::is_jpeg(b) {
        cyber_media::jpeg::decode(b, 1 << 26).map(|p| (p.w, p.h, p.rgba))
    } else {
        png(b)
    }
}

/// Rows from the bottom up, blue first, each filled up to four bytes.
fn bmp(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let n = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let (from, w, h) = (n(10)? as usize, n(18)?, n(22)?);
    let bits = *b.get(28)? as usize;
    if w <= 0 || h == 0 || w > 1 << 14 || h.unsigned_abs() > 1 << 14 || !matches!(bits, 24 | 32) || n(30)? != 0 {
        return None;
    }
    let (wide, high) = (w as usize, h.unsigned_abs() as usize);
    let row = (wide * bits / 8).next_multiple_of(4);
    let mut out = Vec::with_capacity(wide * high * 4);
    for y in 0..high {
        let y = if h > 0 { high - 1 - y } else { y };
        for x in 0..wide {
            let p = b.get(from + y * row + x * bits / 8..)?.get(..3)?;
            out.extend([p[2], p[1], p[0], 255]);
        }
    }
    Some((wide as u32, high as u32, out))
}

fn png(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if !b.starts_with(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10]) {
        return None;
    }
    let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let (mut i, mut data, mut palette, mut clear) = (8, Vec::new(), Vec::new(), Vec::new());
    let mut head = None;
    while let Some(n) = be(i) {
        let body = b.get(i + 8..i + 8 + n as usize)?;
        match &b[i + 4..i + 8] {
            b"IHDR" => head = Some((be(i + 8)?, be(i + 12)?, *body.get(8)?, *body.get(9)?, *body.get(12)?)),
            b"IDAT" => data.extend_from_slice(body),
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => clear = body.to_vec(),
            b"IEND" => break,
            _ => {}
        }
        i += n as usize + 12;
    }
    let (w, h, depth, kind, lace) = head?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 1 << 26 {
        return None;
    }
    let raw = unpack("deflate", &data)?;
    let parts = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let bits = parts * depth as usize;
    let mut out = vec![0u8; w as usize * h as usize * 4];
    let mut at = 0;
    let passes: &[(u32, u32, u32, u32)] = if lace == 1 { &[(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] } else { &[(0, 0, 1, 1)] };
    for &(x0, y0, dx, dy) in passes {
        if x0 >= w || y0 >= h {
            continue;
        }
        let (pw, ph) = ((w - x0).div_ceil(dx), (h - y0).div_ceil(dy));
        let (line, back) = ((pw as usize * bits).div_ceil(8), bits.div_ceil(8));
        let mut above = vec![0u8; line];
        for y in 0..ph {
            let how = *raw.get(at)?;
            let mut row = raw.get(at + 1..at + 1 + line)?.to_vec();
            at += 1 + line;
            for k in 0..line {
                let a = if k >= back { row[k - back] } else { 0 };
                let (u, c) = (above[k], if k >= back { above[k - back] } else { 0 });
                let add = match how {
                    0 => 0,
                    1 => a,
                    2 => u,
                    3 => ((a as u16 + u as u16) / 2) as u8,
                    4 => {
                        let p = a as i32 + u as i32 - c as i32;
                        let (da, du, dc) = ((p - a as i32).abs(), (p - u as i32).abs(), (p - c as i32).abs());
                        if da <= du && da <= dc { a } else if du <= dc { u } else { c }
                    }
                    _ => return None,
                };
                row[k] = row[k].wrapping_add(add);
            }
            for x in 0..pw {
                // The part `k` of the pixel, as it is written.
                let part = |k: usize| -> u32 {
                    let bit = x as usize * bits + k * depth as usize;
                    match depth {
                        16 => (row[bit / 8] as u32) << 8 | row[bit / 8 + 1] as u32,
                        8 => row[bit / 8] as u32,
                        d => row[bit / 8] as u32 >> (8 - d as usize - bit % 8) & ((1 << d) - 1),
                    }
                };
                let full = ((1u32 << depth) - 1) as f32;
                let byte = |v: u32| (v as f32 * 255.0 / full + 0.5) as u8;
                let same = |k: usize| clear.get(k * 2..k * 2 + 2).map(|c| (c[0] as u32) << 8 | c[1] as u32);
                let c = match kind {
                    0 => [byte(part(0)), byte(part(0)), byte(part(0)), if same(0) == Some(part(0)) { 0 } else { 255 }],
                    2 => [byte(part(0)), byte(part(1)), byte(part(2)), if (0..3).all(|k| same(k) == Some(part(k))) { 0 } else { 255 }],
                    3 => {
                        let i = part(0) as usize;
                        let p = palette.get(i * 3..i * 3 + 3)?;
                        [p[0], p[1], p[2], clear.get(i).copied().unwrap_or(255)]
                    }
                    4 => [byte(part(0)), byte(part(0)), byte(part(0)), byte(part(1))],
                    _ => [byte(part(0)), byte(part(1)), byte(part(2)), byte(part(3))],
                };
                let o = ((y0 + y * dy) as usize * w as usize + (x0 + x * dx) as usize) * 4;
                out[o..o + 4].copy_from_slice(&c);
            }
            above = row;
        }
    }
    Some((w, h, out))
}

fn gif(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let le = |i: usize| Some(*b.get(i)? as usize | (*b.get(i + 1)? as usize) << 8);
    let (w, h, flags) = (le(6)?, le(8)?, *b.get(10)?);
    let mut i = 13;
    let table = |i: &mut usize, flags: u8| {
        if flags & 0x80 == 0 {
            return Some(Vec::new());
        }
        let n = 3 << ((flags & 7) + 1);
        *i += n;
        b.get(*i - n..*i).map(<[u8]>::to_vec)
    };
    let mut colors = table(&mut i, flags)?;
    let mut clear = None;
    loop {
        match *b.get(i)? {
            0x21 => {
                if *b.get(i + 1)? == 0xf9 && *b.get(i + 3)? & 1 == 1 {
                    clear = Some(*b.get(i + 6)?);
                }
                i += 2;
                while *b.get(i)? != 0 {
                    i += *b.get(i)? as usize + 1;
                }
                i += 1;
            }
            0x2c => break,
            _ => return None,
        }
    }
    let (x0, y0, fw, fh, flags) = (le(i + 1)?, le(i + 3)?, le(i + 5)?, le(i + 7)?, *b.get(i + 9)?);
    i += 10;
    let own = table(&mut i, flags)?;
    if !own.is_empty() {
        colors = own;
    }
    let small = *b.get(i)? as u32;
    i += 1;
    let mut data = Vec::new();
    while *b.get(i)? != 0 {
        let n = *b.get(i)? as usize;
        data.extend_from_slice(b.get(i + 1..i + 1 + n)?);
        i += n + 1;
    }
    // LZW, as appendix F of GIF89a says.
    let stop = (1usize << small) + 1;
    let fresh = || (0..stop + 1).map(|k| if k < stop - 1 { vec![k as u8] } else { Vec::new() }).collect::<Vec<_>>();
    let (mut list, mut size, mut old): (_, _, Option<usize>) = (fresh(), small + 1, None);
    let (mut bit, mut pixels) = (0usize, Vec::new());
    while pixels.len() < fw * fh {
        let mut code = 0;
        for k in 0..size as usize {
            code |= ((*data.get((bit + k) / 8)? >> ((bit + k) % 8) & 1) as usize) << k;
        }
        bit += size as usize;
        if code == stop - 1 {
            (list, size, old) = (fresh(), small + 1, None);
            continue;
        }
        if code == stop {
            break;
        }
        let next = match (list.get(code), old) {
            (Some(x), _) => x.clone(),
            (None, Some(o)) => {
                let mut x = list[o].clone();
                x.push(x[0]);
                x
            }
            _ => return None,
        };
        if let Some(o) = old {
            if list.len() < 4096 {
                let mut x = list[o].clone();
                x.push(*next.first()?);
                list.push(x);
                if list.len() == 1 << size && size < 12 {
                    size += 1;
                }
            }
        }
        pixels.extend_from_slice(&next);
        old = Some(code);
    }
    let mut out = vec![0u8; w * h * 4];
    for (k, p) in pixels.iter().enumerate().take(fw * fh) {
        let (x, y) = (x0 + k % fw, y0 + k / fw);
        if x < w && y < h && clear != Some(*p) {
            let c = colors.get(*p as usize * 3..*p as usize * 3 + 3)?;
            out[(y * w + x) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    Some((w as u32, h as u32, out))
}
