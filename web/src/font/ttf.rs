//! A TrueType font file reader (the `glyf` flavour of OpenType): the tables a renderer needs —
//! `head`, `hhea`, `maxp`, `cmap` (formats 4 and 12), `loca`, `glyf` (simple and composite glyphs),
//! `hmtx`, `OS/2` and the old `kern` table (format 0). Written from the OpenType specification.

use alloc::vec::Vec;

/// A point of an outline, in font units; `on` is false for the control point of a quadratic curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
    pub on: bool,
}

/// One piece of an outline, in font units, y going up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(f32, f32, f32, f32),
    /// From (x0, y0) through the control point (cx, cy) to (x1, y1).
    Quad(f32, f32, f32, f32, f32, f32),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    NotTrueType,
    MissingTable(&'static str),
    BadTable(&'static str),
}

fn u16_at(d: &[u8], o: usize) -> Result<u16, Error> {
    d.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or(Error::Truncated)
}
fn i16_at(d: &[u8], o: usize) -> Result<i16, Error> {
    u16_at(d, o).map(|v| v as i16)
}
fn u32_at(d: &[u8], o: usize) -> Result<u32, Error> {
    d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or(Error::Truncated)
}

/// A parsed font. It borrows the file's bytes.
pub struct Font<'a> {
    data: &'a [u8],
    pub units_per_em: u16,
    pub num_glyphs: u16,
    /// From `hhea` (or `OS/2` typo metrics when the font asks for them), font units, descent negative.
    pub ascent: i16,
    pub descent: i16,
    pub line_gap: i16,
    pub x_height: Option<i16>,
    pub cap_height: Option<i16>,
    long_loca: bool,
    loca: (usize, usize),
    glyf: (usize, usize),
    hmtx: (usize, usize),
    num_h_metrics: u16,
    cmap: Cmap,
    /// The pairs of the `kern` table (format 0), sorted by (left << 16 | right).
    kern: Option<(usize, u16)>,
}

#[derive(Clone, Copy)]
enum Cmap {
    /// Offset of a format 4 subtable.
    F4(usize),
    /// Offset of a format 12 subtable.
    F12(usize),
}

impl<'a> Font<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Font<'a>, Error> {
        let version = u32_at(data, 0)?;
        if version != 0x0001_0000 && version != 0x7472_7565 {
            return Err(Error::NotTrueType);
        }
        let n = u16_at(data, 4)? as usize;
        let table = |tag: &[u8; 4]| -> Result<Option<(usize, usize)>, Error> {
            for i in 0..n {
                let r = 12 + 16 * i;
                if data.get(r..r + 4).ok_or(Error::Truncated)? == tag {
                    let off = u32_at(data, r + 8)? as usize;
                    let len = u32_at(data, r + 12)? as usize;
                    if off.checked_add(len).is_none_or(|e| e > data.len()) {
                        return Err(Error::Truncated);
                    }
                    return Ok(Some((off, len)));
                }
            }
            Ok(None)
        };
        let need = |tag: &'static str| -> Result<(usize, usize), Error> {
            let t: &[u8; 4] = tag.as_bytes().try_into().unwrap();
            table(t)?.ok_or(Error::MissingTable(tag))
        };
        let head = need("head")?.0;
        let units_per_em = u16_at(data, head + 18)?;
        if units_per_em == 0 {
            return Err(Error::BadTable("head"));
        }
        let long_loca = i16_at(data, head + 50)? == 1;
        let maxp = need("maxp")?.0;
        let num_glyphs = u16_at(data, maxp + 4)?;
        let hhea = need("hhea")?.0;
        let mut ascent = i16_at(data, hhea + 4)?;
        let mut descent = i16_at(data, hhea + 6)?;
        let mut line_gap = i16_at(data, hhea + 8)?;
        let num_h_metrics = u16_at(data, hhea + 34)?;
        let (mut x_height, mut cap_height) = (None, None);
        if let Some((os2, len)) = table(b"OS/2")? {
            let ver = u16_at(data, os2)?;
            // fsSelection bit 7: USE_TYPO_METRICS.
            if u16_at(data, os2 + 62)? & 0x80 != 0 {
                ascent = i16_at(data, os2 + 68)?;
                descent = i16_at(data, os2 + 70)?;
                line_gap = i16_at(data, os2 + 72)?;
            }
            if ver >= 2 && len >= 90 {
                x_height = Some(i16_at(data, os2 + 86)?).filter(|&v| v > 0);
                cap_height = Some(i16_at(data, os2 + 88)?).filter(|&v| v > 0);
            }
        }
        let loca = need("loca")?;
        let glyf = need("glyf")?;
        let hmtx = need("hmtx")?;
        if num_h_metrics == 0 || hmtx.1 < num_h_metrics as usize * 4 {
            return Err(Error::BadTable("hmtx"));
        }
        let cmap = Self::pick_cmap(data, need("cmap")?.0)?;
        let mut kern = None;
        if let Some((k, _)) = table(b"kern")? {
            // Version 0 header; the first subtable, when it is format 0 and horizontal.
            if u16_at(data, k)? == 0 && u16_at(data, k + 2)? > 0 {
                let st = k + 4;
                let coverage = u16_at(data, st + 4)?;
                if coverage >> 8 == 0 && coverage & 1 == 1 {
                    let pairs = u16_at(data, st + 6)?;
                    if data.len() >= st + 14 + pairs as usize * 6 {
                        kern = Some((st + 14, pairs));
                    }
                }
            }
        }
        Ok(Font {
            data,
            units_per_em,
            num_glyphs,
            ascent,
            descent,
            line_gap,
            x_height,
            cap_height,
            long_loca,
            loca,
            glyf,
            hmtx,
            num_h_metrics,
            cmap,
            kern,
        })
    }

    fn pick_cmap(d: &[u8], cmap: usize) -> Result<Cmap, Error> {
        let n = u16_at(d, cmap + 2)? as usize;
        let (mut f4, mut f12) = (None, None);
        for i in 0..n {
            let r = cmap + 4 + 8 * i;
            let (pid, eid) = (u16_at(d, r)?, u16_at(d, r + 2)?);
            let off = cmap + u32_at(d, r + 4)? as usize;
            let unicode = pid == 0 || (pid == 3 && (eid == 1 || eid == 10));
            if !unicode {
                continue;
            }
            match u16_at(d, off)? {
                4 => f4 = f4.or(Some(off)),
                12 => f12 = f12.or(Some(off)),
                _ => {}
            }
        }
        f12.map(Cmap::F12).or(f4.map(Cmap::F4)).ok_or(Error::BadTable("cmap"))
    }

    /// The glyph for a character (0, the "missing" glyph, when the font has none).
    pub fn glyph_index(&self, c: char) -> u16 {
        self.lookup(c as u32).unwrap_or(0)
    }

    fn lookup(&self, cp: u32) -> Option<u16> {
        let d = self.data;
        match self.cmap {
            Cmap::F12(t) => {
                let groups = u32_at(d, t + 12).ok()? as usize;
                let (mut lo, mut hi) = (0, groups);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let g = t + 16 + mid * 12;
                    let (start, end) = (u32_at(d, g).ok()?, u32_at(d, g + 4).ok()?);
                    if cp < start {
                        hi = mid;
                    } else if cp > end {
                        lo = mid + 1;
                    } else {
                        let gid = u32_at(d, g + 8).ok()? + (cp - start);
                        return u16::try_from(gid).ok().filter(|&g| g != 0);
                    }
                }
                None
            }
            Cmap::F4(t) => {
                if cp > 0xFFFF {
                    return None;
                }
                let cp = cp as u16;
                let segs = (u16_at(d, t + 6).ok()? / 2) as usize;
                let ends = t + 14;
                let starts = ends + segs * 2 + 2;
                let deltas = starts + segs * 2;
                let ranges = deltas + segs * 2;
                // The first segment whose end is >= cp.
                let (mut lo, mut hi) = (0, segs);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if u16_at(d, ends + mid * 2).ok()? < cp {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo == segs {
                    return None;
                }
                let i = lo;
                let start = u16_at(d, starts + i * 2).ok()?;
                if cp < start {
                    return None;
                }
                let delta = u16_at(d, deltas + i * 2).ok()?;
                let ro = u16_at(d, ranges + i * 2).ok()? as usize;
                let g = if ro == 0 {
                    cp.wrapping_add(delta)
                } else {
                    let at = ranges + i * 2 + ro + (cp - start) as usize * 2;
                    let g = u16_at(d, at).ok()?;
                    if g == 0 {
                        return None;
                    }
                    g.wrapping_add(delta)
                };
                Some(g).filter(|&g| g != 0 && g < self.num_glyphs)
            }
        }
    }

    pub fn has_char(&self, c: char) -> bool {
        self.lookup(c as u32).is_some()
    }

    /// The advance width of a glyph and its left side bearing, in font units.
    pub fn h_metrics(&self, g: u16) -> (u16, i16) {
        let d = self.data;
        let base = self.hmtx.0;
        let n = self.num_h_metrics as usize;
        let g = g as usize;
        if g < n {
            (u16_at(d, base + g * 4).unwrap_or(0), i16_at(d, base + g * 4 + 2).unwrap_or(0))
        } else {
            let adv = u16_at(d, base + (n - 1) * 4).unwrap_or(0);
            let lsb = i16_at(d, base + n * 4 + (g - n) * 2).unwrap_or(0);
            (adv, lsb)
        }
    }

    pub fn advance(&self, g: u16) -> u16 {
        self.h_metrics(g).0
    }

    /// The kerning between two glyphs, in font units (0 when the font has no `kern` table or no pair).
    pub fn kerning(&self, left: u16, right: u16) -> i16 {
        let Some((pairs, n)) = self.kern else { return 0 };
        let key = (left as u32) << 16 | right as u32;
        let (mut lo, mut hi) = (0usize, n as usize);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let k = u32_at(self.data, pairs + mid * 6).unwrap_or(0);
            if k < key {
                lo = mid + 1;
            } else if k > key {
                hi = mid;
            } else {
                return i16_at(self.data, pairs + mid * 6 + 4).unwrap_or(0);
            }
        }
        0
    }

    fn glyph_range(&self, g: u16) -> Option<(usize, usize)> {
        if g >= self.num_glyphs {
            return None;
        }
        let (loca, _) = self.loca;
        let g = g as usize;
        let (a, b) = if self.long_loca {
            (u32_at(self.data, loca + g * 4).ok()? as usize, u32_at(self.data, loca + g * 4 + 4).ok()? as usize)
        } else {
            (u16_at(self.data, loca + g * 2).ok()? as usize * 2, u16_at(self.data, loca + g * 2 + 2).ok()? as usize * 2)
        };
        if b <= a || b > self.glyf.1 {
            return None;
        }
        Some((self.glyf.0 + a, self.glyf.0 + b))
    }

    /// The glyph's bounding box (xmin, ymin, xmax, ymax) from its header, in font units.
    pub fn bbox(&self, g: u16) -> Option<(i16, i16, i16, i16)> {
        let (s, _) = self.glyph_range(g)?;
        let d = self.data;
        Some((i16_at(d, s + 2).ok()?, i16_at(d, s + 4).ok()?, i16_at(d, s + 6).ok()?, i16_at(d, s + 8).ok()?))
    }

    /// The glyph's contours, each a closed list of points, in font units.
    pub fn contours(&self, g: u16) -> Vec<Vec<Pt>> {
        let mut out = Vec::new();
        self.add_contours(g, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut out);
        out
    }

    /// The glyph's outline as lines and quadratic curves, in font units.
    pub fn outline(&self, g: u16) -> Vec<Seg> {
        let mut segs = Vec::new();
        for c in self.contours(g) {
            contour_segments(&c, &mut segs);
        }
        segs
    }

    fn add_contours(&self, g: u16, m: [f32; 6], depth: u32, out: &mut Vec<Vec<Pt>>) {
        if depth > 8 {
            return;
        }
        let Some((s, e)) = self.glyph_range(g) else { return };
        let d = &self.data[..e];
        let Ok(nc) = i16_at(d, s) else { return };
        let tf = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        if nc >= 0 {
            if let Some(cs) = simple_glyph(d, s, nc as usize) {
                for c in cs {
                    out.push(
                        c.into_iter()
                            .map(|p| {
                                let (x, y) = tf(p.x, p.y);
                                Pt { x, y, on: p.on }
                            })
                            .collect(),
                    );
                }
            }
            return;
        }
        // A composite glyph: components, each with an offset (or matching points) and an optional transform.
        let mut o = s + 10;
        loop {
            let Ok(flags) = u16_at(d, o) else { return };
            let Ok(child) = u16_at(d, o + 2) else { return };
            o += 4;
            let words = flags & 1 != 0;
            let (a1, a2) = if words {
                let (Ok(a), Ok(b)) = (i16_at(d, o), i16_at(d, o + 2)) else { return };
                o += 4;
                (a as i32, b as i32)
            } else {
                let (Some(&a), Some(&b)) = (d.get(o), d.get(o + 1)) else { return };
                o += 2;
                if flags & 2 != 0 { (a as i8 as i32, b as i8 as i32) } else { (a as i32, b as i32) }
            };
            let f2 = |o: usize| i16_at(d, o).map(|v| v as f32 / 16384.0);
            let (mut a, mut b, mut c, mut dd) = (1.0, 0.0, 0.0, 1.0);
            if flags & 0x08 != 0 {
                let Ok(sc) = f2(o) else { return };
                a = sc;
                dd = sc;
                o += 2;
            } else if flags & 0x40 != 0 {
                let (Ok(x), Ok(y)) = (f2(o), f2(o + 2)) else { return };
                a = x;
                dd = y;
                o += 4;
            } else if flags & 0x80 != 0 {
                let (Ok(p), Ok(q), Ok(r), Ok(t)) = (f2(o), f2(o + 2), f2(o + 4), f2(o + 6)) else { return };
                a = p;
                b = q;
                c = r;
                dd = t;
                o += 8;
            }
            let mut child_contours = Vec::new();
            self.add_contours(child, [a, b, c, dd, 0.0, 0.0], depth + 1, &mut child_contours);
            let (dx, dy) = if flags & 2 != 0 {
                (a1 as f32, a2 as f32)
            } else {
                // Point matching: move the child so its point a2 lands on our point a1.
                let ours: Vec<Pt> = out.iter().flatten().copied().collect();
                let theirs: Vec<Pt> = child_contours.iter().flatten().copied().collect();
                match (ours.get(a1 as usize), theirs.get(a2 as usize)) {
                    (Some(p), Some(q)) => (p.x - q.x, p.y - q.y),
                    _ => (0.0, 0.0),
                }
            };
            for cont in child_contours {
                out.push(
                    cont.into_iter()
                        .map(|p| {
                            let (x, y) = tf(p.x + dx, p.y + dy);
                            Pt { x, y, on: p.on }
                        })
                        .collect(),
                );
            }
            if flags & 0x20 == 0 {
                return;
            }
        }
    }
}

fn simple_glyph(d: &[u8], s: usize, nc: usize) -> Option<Vec<Vec<Pt>>> {
    let mut ends = Vec::with_capacity(nc);
    for i in 0..nc {
        ends.push(u16_at(d, s + 10 + i * 2).ok()? as usize);
    }
    let npts = ends.last().map_or(0, |&e| e + 1);
    let ins_len = u16_at(d, s + 10 + nc * 2).ok()? as usize;
    let mut o = s + 12 + nc * 2 + ins_len;
    let mut flags = Vec::with_capacity(npts);
    while flags.len() < npts {
        let f = *d.get(o)?;
        o += 1;
        flags.push(f);
        if f & 8 != 0 {
            let r = *d.get(o)?;
            o += 1;
            for _ in 0..r {
                flags.push(f);
            }
        }
    }
    flags.truncate(npts);
    let mut read = |short: u8, same: u8| -> Option<Vec<i32>> {
        let mut v = Vec::with_capacity(npts);
        let mut cur = 0i32;
        for &f in &flags {
            if f & short != 0 {
                let b = *d.get(o)? as i32;
                o += 1;
                cur += if f & same != 0 { b } else { -b };
            } else if f & same == 0 {
                cur += i16_at(d, o).ok()? as i32;
                o += 2;
            }
            v.push(cur);
        }
        Some(v)
    };
    let xs = read(0x02, 0x10)?;
    let ys = read(0x04, 0x20)?;
    let mut out = Vec::with_capacity(nc);
    let mut start = 0;
    for &e in &ends {
        if e < start || e >= npts {
            return None;
        }
        out.push((start..=e).map(|i| Pt { x: xs[i] as f32, y: ys[i] as f32, on: flags[i] & 1 != 0 }).collect());
        start = e + 1;
    }
    Some(out)
}

/// Turns one closed contour of on / off points into segments (two off points in a row have an implied on point
/// halfway between them).
pub fn contour_segments(c: &[Pt], out: &mut Vec<Seg>) {
    let n = c.len();
    if n < 2 {
        return;
    }
    // Start from an on point; with none, from the implied point between the last and the first.
    let (sx, sy, from, count) = match c.iter().position(|p| p.on) {
        Some(i) => (c[i].x, c[i].y, i + 1, n - 1),
        None => ((c[n - 1].x + c[0].x) / 2.0, (c[n - 1].y + c[0].y) / 2.0, 0, n),
    };
    let (mut cx, mut cy) = (sx, sy);
    let mut ctrl: Option<(f32, f32)> = None;
    for k in 0..count {
        let p = c[(from + k) % n];
        match (p.on, ctrl) {
            (true, None) => {
                out.push(Seg::Line(cx, cy, p.x, p.y));
                (cx, cy) = (p.x, p.y);
            }
            (true, Some((qx, qy))) => {
                out.push(Seg::Quad(cx, cy, qx, qy, p.x, p.y));
                (cx, cy) = (p.x, p.y);
                ctrl = None;
            }
            (false, None) => ctrl = Some((p.x, p.y)),
            (false, Some((qx, qy))) => {
                let (mx, my) = ((qx + p.x) / 2.0, (qy + p.y) / 2.0);
                out.push(Seg::Quad(cx, cy, qx, qy, mx, my));
                (cx, cy) = (mx, my);
                ctrl = Some((p.x, p.y));
            }
        }
    }
    // Close the contour.
    match ctrl {
        Some((qx, qy)) => out.push(Seg::Quad(cx, cy, qx, qy, sx, sy)),
        None if (cx, cy) != (sx, sy) => out.push(Seg::Line(cx, cy, sx, sy)),
        None => {}
    }
}
