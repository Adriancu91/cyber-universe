//! TrueType fonts for the test runner (the OpenType specification: cmap 4 and 12, glyf, hmtx): enough to see that the
//! letters on a `<canvas>` are where they should be. No hinting, no kerning. The browser has its own.

use cyber_pagina::TextShape;
use std::sync::Mutex;

struct Font {
    number: u32,
    family: String,
    bytes: Vec<u8>,
}

static FONTS: Mutex<Vec<Font>> = Mutex::new(Vec::new());

pub fn add(number: u32, family: &str, bytes: &[u8]) -> bool {
    let f = Font { number, family: family.into(), bytes: bytes.to_vec() };
    let good = f.table(b"glyf").is_some() && f.table(b"cmap").is_some() && f.table(b"head").is_some();
    let mut l = FONTS.lock().unwrap();
    l.retain(|f| f.number != number);
    if good {
        l.push(f);
    }
    good || matches!(bytes.get(..4), Some(b"OTTO" | b"wOFF" | b"wOF2"))
}

pub fn drop(number: u32) {
    FONTS.lock().unwrap().retain(|f| f.number != number);
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]))
}
fn i16_at(b: &[u8], i: usize) -> Option<f64> {
    Some(u16_at(b, i)? as i16 as f64)
}
fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some((u16_at(b, i)? as usize) << 16 | u16_at(b, i + 2)? as usize)
}

impl Font {
    fn table(&self, name: &[u8; 4]) -> Option<&[u8]> {
        let b = &self.bytes;
        (0..u16_at(b, 4)? as usize).map(|i| 12 + i * 16).find(|&i| b.get(i..i + 4) == Some(name)).and_then(|i| b.get(u32_at(b, i + 8)?..u32_at(b, i + 8)? + u32_at(b, i + 12)?))
    }
    fn glyph(&self, c: u32) -> usize {
        let find = || -> Option<usize> {
            let t = self.table(b"cmap")?;
            let mut best = None;
            for i in 0..u16_at(t, 2)? as usize {
                let s = t.get(u32_at(t, 4 + i * 8 + 4)?..)?;
                match u16_at(s, 0)? {
                    12 => {
                        for k in 0..u32_at(s, 12)? {
                            let g = 16 + k * 12;
                            let (a, b) = (u32_at(s, g)?, u32_at(s, g + 4)?);
                            if (a..=b).contains(&(c as usize)) {
                                return Some(u32_at(s, g + 8)? + c as usize - a);
                            }
                        }
                    }
                    4 if c < 0x10000 => {
                        let n = u16_at(s, 6)? as usize;
                        for k in (0..n).step_by(2) {
                            if u16_at(s, 14 + k)? as u32 >= c {
                                let from = u16_at(s, 16 + n + k)? as u32;
                                if from > c {
                                    break;
                                }
                                let (delta, at) = (u16_at(s, 16 + 2 * n + k)?, 16 + 3 * n + k);
                                let off = u16_at(s, at)? as usize;
                                let g = if off == 0 { c as u16 } else { u16_at(s, at + off + (c - from) as usize * 2)? };
                                best = Some(if g == 0 { 0 } else { g.wrapping_add(delta) as usize });
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
            best
        };
        find().unwrap_or(0)
    }
    fn advance(&self, g: usize) -> Option<f64> {
        let n = u16_at(self.table(b"hhea")?, 34)? as usize;
        Some(u16_at(self.table(b"hmtx")?, g.min(n.checked_sub(1)?) * 4)? as f64)
    }
    /// The outline in the units of the font, up is positive; `m` takes it to its place.
    fn outline(&self, g: usize, m: [f64; 6], out: &mut Vec<f32>, deep: u32) -> Option<()> {
        let (loca, long) = (self.table(b"loca")?, u16_at(self.table(b"head")?, 50)? == 1);
        let at = |g: usize| if long { u32_at(loca, g * 4) } else { Some(u16_at(loca, g * 2)? as usize * 2) };
        let b = self.table(b"glyf")?.get(at(g)?..at(g + 1)?)?;
        let count = i16_at(b, 0)?;
        let place = |x: f64, y: f64| [(m[0] * x + m[2] * y + m[4]) as f32, (m[1] * x + m[3] * y + m[5]) as f32];
        if count < 0.0 {
            let mut i = 10;
            while deep < 6 {
                let (flags, part) = (u16_at(b, i)?, u16_at(b, i + 2)? as usize);
                i += 4;
                let (x, y);
                if flags & 1 != 0 {
                    (x, y) = (i16_at(b, i)?, i16_at(b, i + 2)?);
                    i += 4;
                } else {
                    (x, y) = (*b.get(i)? as i8 as f64, *b.get(i + 1)? as i8 as f64);
                    i += 2;
                }
                let mut k = [1.0, 0.0, 0.0, 1.0];
                let f = |i: usize| Some(i16_at(b, i)? / 16384.0);
                if flags & 8 != 0 {
                    k = [f(i)?, 0.0, 0.0, f(i)?];
                    i += 2;
                } else if flags & 0x40 != 0 {
                    k = [f(i)?, 0.0, 0.0, f(i + 2)?];
                    i += 4;
                } else if flags & 0x80 != 0 {
                    k = [f(i)?, f(i + 2)?, f(i + 4)?, f(i + 6)?];
                    i += 8;
                }
                let n = [m[0] * k[0] + m[2] * k[1], m[1] * k[0] + m[3] * k[1], m[0] * k[2] + m[2] * k[3], m[1] * k[2] + m[3] * k[3], m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
                self.outline(part, n, out, deep + 1);
                if flags & 0x20 == 0 {
                    break;
                }
            }
            return Some(());
        }
        let count = count as usize;
        let ends: Vec<usize> = (0..count).map(|k| Some(u16_at(b, 10 + k * 2)? as usize)).collect::<Option<_>>()?;
        let n = ends.last()? + 1;
        let mut i = 10 + count * 2;
        i += 2 + u16_at(b, i)? as usize;
        let mut flags = Vec::new();
        while flags.len() < n {
            let f = *b.get(i)?;
            i += 1;
            flags.push(f);
            if f & 8 != 0 {
                flags.extend(std::iter::repeat_n(f, *b.get(i)? as usize));
                i += 1;
            }
        }
        let mut read = |short: u8, same: u8| -> Option<Vec<f64>> {
            let mut v = 0.0;
            flags.iter().take(n).map(|f| {
                if f & short != 0 {
                    v += *b.get(i)? as f64 * if f & same != 0 { 1.0 } else { -1.0 };
                    i += 1;
                } else if f & same == 0 {
                    v += i16_at(b, i)?;
                    i += 2;
                }
                Some(v)
            }).collect()
        };
        let (x, y) = (read(2, 16)?, read(4, 32)?);
        let mut from = 0;
        for end in ends {
            let p: Vec<(bool, f64, f64)> = (from..=end).map(|k| (flags[k] & 1 != 0, x[k], y[k])).collect();
            from = end + 1;
            if p.len() < 2 {
                continue;
            }
            // Between two handles there is a point in the middle.
            let mid = |a: (bool, f64, f64), b: (bool, f64, f64)| (true, (a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0);
            let first = if p[0].0 { p[0] } else if p[p.len() - 1].0 { p[p.len() - 1] } else { mid(p[0], p[p.len() - 1]) };
            out.push(0.0);
            out.extend(place(first.1, first.2));
            let mut handle = None;
            for q in p.iter().skip(p[0].0 as usize).copied().chain([first]) {
                match (handle, q.0) {
                    (None, true) => {
                        out.push(1.0);
                        out.extend(place(q.1, q.2));
                    }
                    (None, false) => handle = Some(q),
                    (Some(h), on) => {
                        let h: (bool, f64, f64) = h;
                        let e = if on { q } else { mid(h, q) };
                        out.push(2.0);
                        out.extend(place(h.1, h.2));
                        out.extend(place(e.1, e.2));
                        handle = if on { None } else { Some(q) };
                    }
                }
            }
            out.push(4.0);
        }
        Some(())
    }
}

/// `None` = none of the families is here.
pub fn shape(font: &str, text: &str, letter: f64, word: f64) -> Option<TextShape> {
    let (size, families) = font.split_once("px ")?;
    let size: f64 = size.rsplit(' ').next()?.parse().ok()?;
    let list = FONTS.lock().unwrap();
    let f = families.split(',').map(|n| n.trim().trim_matches(['"', '\'']).to_lowercase()).find_map(|n| list.iter().rfind(|f| f.family == n))?;
    let k = size / u16_at(f.table(b"head")?, 18)? as f64;
    let (hhea, os2) = (f.table(b"hhea")?, f.table(b"OS/2").filter(|t| u16_at(t, 62).is_some_and(|s| s & 0x80 != 0)));
    // (A font may ask for its other measures.)
    let side = |a: usize, b: usize| os2.and_then(|t| i16_at(t, a)).or_else(|| i16_at(hhea, b));
    let (mut x, mut outline) = (0.0, Vec::new());
    for c in text.chars().filter(|c| *c >= ' ') {
        let g = f.glyph(c as u32);
        f.outline(g, [k, 0.0, 0.0, -k, x, 0.0], &mut outline, 0);
        x += f.advance(g)? * k + letter + if c == ' ' { word } else { 0.0 };
    }
    Some(TextShape { width: x, ascent: side(68, 4)? * k, descent: -side(70, 6)? * k, outline })
}
