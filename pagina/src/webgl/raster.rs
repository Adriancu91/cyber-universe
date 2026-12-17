//! From corners to pixels: clipping, which pixels a triangle covers, what its shader gives for them, the depth and
//! stencil tests, blending (OpenGL ES 3.0, chapters 2.17, 3.5, 3.6 and 4.1). Pixels go in squares of 4 × 4.

use super::glsl::{Base, Own, Shader};
use super::run::{ALL, Lane, Machine, TooLong, W};
use super::texture::{Image, Kind, Store, Units, compare, from_srgb, root, to_bytes, to_srgb};
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct Side {
    pub func: u32,
    pub reference: i32,
    pub mask: u32,
    pub write: u32,
    /// What to do: the stencil test fails, the depth test fails, both pass.
    pub ops: [u32; 3],
}

#[derive(Clone)]
pub struct State {
    pub viewport: [i32; 4],
    pub scissor: Option<[i32; 4]>,
    pub range: [f32; 2],
    pub depth_test: bool,
    pub depth_write: bool,
    pub depth_func: u32,
    pub stencil_test: bool,
    /// front, back
    pub stencil: [Side; 2],
    pub blend: bool,
    /// source colour, target colour, source alpha, target alpha
    pub factors: [u32; 4],
    pub equations: [u32; 2],
    pub constant: [f32; 4],
    pub color_mask: [bool; 4],
    pub cull: Option<u32>,
    pub clockwise: bool,
    pub offset: Option<[f32; 2]>,
    pub line_width: f32,
}

/// A picture that is drawn on, and which of its layers.
pub struct Target {
    pub image: Image,
    pub layer: u32,
}

/// How one varying number gets from the corners to the pixels.
#[derive(Clone, Copy)]
pub struct Passed {
    /// Its register in the fragment shader.
    pub to: u32,
    pub flat: bool,
}

pub struct Job<'a> {
    pub state: &'a State,
    pub shader: &'a Shader,
    pub machine: &'a mut Machine,
    pub units: &'a Units<'a>,
    pub own: Own,
    pub passed: &'a [Passed],
    /// For each colour target, the register of its first part, how many parts, and what they are.
    pub outs: Vec<Option<(u32, u32, Base)>>,
    pub colors: Vec<Option<Target>>,
    pub depth: Option<Target>,
    pub stencil: Option<Target>,
    /// Depth and stencil are one picture: the one in `depth`.
    pub together: bool,
    /// The size that all the targets have.
    pub size: [i32; 2],
    pub left: &'a mut u64,
    /// Pixels that passed.
    pub samples: u64,
    /// Work for the caller to pay.
    pub work: u64,
}

/// A corner: where it is in clip space, then its varyings; `SIZE` = the place of the point size.
pub const HEAD: usize = 5;

#[derive(Clone, Copy)]
struct Corner<'a> {
    x: f32,
    y: f32,
    z: f32,
    /// 1 / w
    q: f32,
    v: &'a [f32],
}

const GUARD: f32 = 32.0;

fn out_of(p: &[f32]) -> u32 {
    let (x, y, z, w) = (p[0], p[1], p[2], p[3]);
    // (Not a number = outside.)
    let g = w * GUARD;
    !(w > 1.0e-7) as u32 | (!(z >= -w) as u32) << 1 | (!(z <= w) as u32) << 2 | (!(x >= -g) as u32) << 3 | (!(x <= g) as u32) << 4 | (!(y >= -g) as u32) << 5 | (!(y <= g) as u32) << 6
}
fn distance(p: &[f32], plane: u32) -> f32 {
    let (x, y, z, w) = (p[0], p[1], p[2], p[3]);
    match plane {
        0 => w - 1.0e-6,
        1 => z + w,
        2 => w - z,
        3 => x + w * GUARD,
        4 => w * GUARD - x,
        5 => y + w * GUARD,
        _ => w * GUARD - y,
    }
}
fn between(a: &[f32], b: &[f32], t: f32) -> Vec<f32> {
    a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
}

impl Job<'_> {
    fn corner<'b>(&self, p: &'b [f32]) -> Corner<'b> {
        let v = self.state.viewport;
        let q = 1.0 / p[3];
        let [near, far] = self.state.range;
        Corner {
            x: (p[0] * q * 0.5 + 0.5) * v[2] as f32 + v[0] as f32,
            y: (p[1] * q * 0.5 + 0.5) * v[3] as f32 + v[1] as f32,
            z: (p[2] * q * 0.5 + 0.5) * (far - near) + near,
            q,
            v: &p[HEAD..],
        }
    }

    /// `a`, `b`, `c` in the order they were given; the flat varyings are those of `c`.
    pub fn triangle(&mut self, a: &[f32], b: &[f32], c: &[f32]) -> Result<(), TooLong> {
        let (oa, ob, oc) = (out_of(a), out_of(b), out_of(c));
        if oa & ob & oc != 0 {
            return Ok(());
        }
        let last = &c[HEAD..];
        if oa | ob | oc == 0 {
            return self.seen(self.corner(a), self.corner(b), self.corner(c), last);
        }
        let mut poly: Vec<Vec<f32>> = alloc::vec![a.to_vec(), b.to_vec(), c.to_vec()];
        for plane in 0..7 {
            if (oa | ob | oc) >> plane & 1 == 0 {
                continue;
            }
            let mut next = Vec::with_capacity(poly.len() + 1);
            for i in 0..poly.len() {
                let (p, q) = (&poly[i], &poly[(i + 1) % poly.len()]);
                let (dp, dq) = (distance(p, plane), distance(q, plane));
                if !dp.is_finite() || !dq.is_finite() {
                    return Ok(());
                }
                if dp >= 0.0 {
                    next.push(p.clone());
                }
                if (dp >= 0.0) != (dq >= 0.0) {
                    next.push(between(p, q, dp / (dp - dq)));
                }
            }
            poly = next;
            if poly.len() < 3 {
                return Ok(());
            }
        }
        for i in 1..poly.len() - 1 {
            self.seen(self.corner(&poly[0]), self.corner(&poly[i]), self.corner(&poly[i + 1]), last)?;
        }
        Ok(())
    }

    fn seen(&mut self, a: Corner, b: Corner, c: Corner, last: &[f32]) -> Result<(), TooLong> {
        let area = (b.x - a.x) as f64 * (c.y - a.y) as f64 - (c.x - a.x) as f64 * (b.y - a.y) as f64;
        let front = (area > 0.0) != self.state.clockwise;
        match self.state.cull {
            Some(0x0404) if front => return Ok(()),
            Some(0x0405) if !front => return Ok(()),
            Some(0x0408) => return Ok(()),
            _ => {}
        }
        self.fill([a, b, c], last, front, true)
    }

    pub fn line(&mut self, a: &[f32], b: &[f32]) -> Result<(), TooLong> {
        let (oa, ob) = (out_of(a), out_of(b));
        if oa & ob != 0 {
            return Ok(());
        }
        let last = &b[HEAD..];
        let (mut p, mut q) = (a.to_vec(), b.to_vec());
        for plane in 0..7 {
            if (oa | ob) >> plane & 1 == 0 {
                continue;
            }
            let (dp, dq) = (distance(&p, plane), distance(&q, plane));
            if !dp.is_finite() || !dq.is_finite() || (dp < 0.0 && dq < 0.0) {
                return Ok(());
            }
            if dp < 0.0 {
                p = between(&p, &q, dp / (dp - dq));
            } else if dq < 0.0 {
                q = between(&p, &q, dp / (dp - dq));
            }
        }
        let (a, b) = (self.corner(&p), self.corner(&q));
        let half = root(self.state.line_width.clamp(1.0, 1.0)) * 0.5;
        // A line is a thin slanted rectangle, one pixel high (or wide, when it goes more up than sideways).
        let (dx, dy) = if (b.x - a.x).abs() >= (b.y - a.y).abs() { (0.0, half) } else { (half, 0.0) };
        let shift = |c: Corner<'_>, k: f32| (c.x + k * dx, c.y + k * dy);
        let four = [shift(a, 1.0), shift(a, -1.0), shift(b, -1.0), shift(b, 1.0)];
        let at = |c: Corner, (x, y): (f32, f32)| (x, y, c.z, c.q);
        let (a0, a1, b1, b0) = (at(a, four[0]), at(a, four[1]), at(b, four[2]), at(b, four[3]));
        let make = |(x, y, z, q): (f32, f32, f32, f32), v| Corner { x, y, z, q, v };
        self.fill([make(a0, a.v), make(a1, a.v), make(b1, b.v)], last, true, false)?;
        self.fill([make(a0, a.v), make(b1, b.v), make(b0, b.v)], last, true, false)
    }

    /// The limits of what may be drawn: left, bottom, right, top.
    fn limits(&self) -> [i32; 4] {
        let mut r = [0, 0, self.size[0], self.size[1]];
        if let Some(s) = self.state.scissor {
            r = [r[0].max(s[0]), r[1].max(s[1]), r[2].min(s[0].saturating_add(s[2])), r[3].min(s[1].saturating_add(s[3]))];
        }
        r
    }

    pub fn point(&mut self, a: &[f32]) -> Result<(), TooLong> {
        let (w, size) = (a[3], a[4]);
        if out_of(a) & 7 != 0 || !(a[0].abs() <= w) || !(a[1].abs() <= w) || !(size > 0.0) {
            return Ok(());
        }
        let c = self.corner(a);
        let size = size.clamp(1.0, super::POINT_MAX);
        let half = size * 0.5;
        let (x0, y0) = (c.x - half, c.y - half);
        let lim = self.limits();
        // The pixels whose middle is inside.
        let first = |v: f32| super::run::flo(v + 0.5) as i32;
        let (l, b, r, t) = (first(x0).max(lim[0]), first(y0).max(lim[1]), first(x0 + size).min(lim[2]), first(y0 + size).min(lim[3]));
        if l >= r || b >= t {
            return Ok(());
        }
        for by in (b & !3..t).step_by(4) {
            for bx in (l & !3..r).step_by(4) {
                let mut on = 0;
                for i in 0..W as i32 {
                    let (x, y) = (bx + (i & 3), by + (i >> 2));
                    on |= ((x >= l && x < r && y >= b && y < t) as u32) << i;
                }
                if on == 0 {
                    continue;
                }
                let mut s: Lane = [0; W];
                let mut u: Lane = [0; W];
                for i in 0..W {
                    s[i] = (((bx + (i as i32 & 3)) as f32 + 0.5 - x0) / size).to_bits();
                    u[i] = (1.0 - ((by + (i as i32 >> 2)) as f32 + 0.5 - y0) / size).to_bits();
                }
                let m = &mut self.machine.r;
                set(m, self.own.point_coord, s);
                set(m, self.own.point_coord + 1, u);
                for (p, v) in self.passed.iter().zip(&a[HEAD..]) {
                    set(m, p.to, [v.to_bits(); W]);
                }
                self.square(bx, by, on, [c.z.clamp(0.0, 1.0); W], [c.q; W], true)?;
            }
        }
        Ok(())
    }

    fn fill(&mut self, mut t: [Corner; 3], last: &[f32], front: bool, real: bool) -> Result<(), TooLong> {
        let fixed = |v: f32| (v * 256.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i64;
        let mut p = t.map(|c| [fixed(c.x), fixed(c.y)]);
        let mut area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area == 0 {
            return Ok(());
        }
        if area < 0 {
            t.swap(1, 2);
            p.swap(1, 2);
            area = -area;
        }
        let lim = self.limits();
        let low = |k: usize| p[0][k].min(p[1][k]).min(p[2][k]);
        let high = |k: usize| p[0][k].max(p[1][k]).max(p[2][k]);
        let (l, b) = (((low(0) - 128 + 255) >> 8).max(lim[0] as i64) as i32, ((low(1) - 128 + 255) >> 8).max(lim[1] as i64) as i32);
        let (r, top) = ((((high(0) - 128) >> 8) + 1).min(lim[2] as i64) as i32, (((high(1) - 128) >> 8) + 1).min(lim[3] as i64) as i32);
        if l >= r || b >= top {
            return Ok(());
        }
        // For each side: how much is gained by a pixel to the right, a pixel up; and the value at the middle of pixel 0, 0.
        let mut sides = [[0i64; 3]; 3];
        for (i, s) in sides.iter_mut().enumerate() {
            let (u, v) = (p[(i + 1) % 3], p[(i + 2) % 3]);
            let (dx, dy) = (v[0] - u[0], v[1] - u[1]);
            // A pixel right on a side belongs to the triangle only on its left sides and its flat top.
            let mine = dy < 0 || (dy == 0 && dx < 0);
            *s = [-dy * 256, dx * 256, dx * (128 - u[1]) - dy * (128 - u[0]) - !mine as i64];
        }
        // The numbers change evenly over the triangle: the value at corner 0, and how much per pixel.
        let k = 1.0 / area as f64 * 256.0;
        let d = |c: usize, i: usize| (p[c][i] - p[0][i]) as f64;
        let (x1, y1, x2, y2) = (d(1, 0), d(1, 1), d(2, 0), d(2, 1));
        let (gx1, gx2, gy1, gy2) = ((y2 * k) as f32, (-y1 * k) as f32, (-x2 * k) as f32, (x1 * k) as f32);
        let slope = |a: f32, b: f32, c: f32| [(b - a) * gx1 + (c - a) * gx2, (b - a) * gy1 + (c - a) * gy2];
        let (ox, oy) = (p[0][0] as f32 / 256.0, p[0][1] as f32 / 256.0);
        let mut sz = slope(t[0].z, t[1].z, t[2].z);
        let mut z0 = t[0].z;
        if let (Some([factor, units]), true) = (self.state.offset, real) {
            z0 += factor * sz[0].abs().max(sz[1].abs()) + units / 16_777_216.0;
        }
        if t[0].z == t[1].z && t[0].z == t[2].z {
            sz = [0.0; 2];
        }
        let sq = slope(t[0].q, t[1].q, t[2].q);
        let even = t[0].q == t[1].q && t[0].q == t[2].q;
        let n = self.passed.len().min(last.len());
        // (How many varyings a program may have is limited: 4 × 32.)
        let mut planes = [[0.0f32; 3]; 128];
        for (i, f) in self.passed.iter().enumerate().take(n.min(128)) {
            planes[i] = if f.flat {
                [last[i], 0.0, 0.0]
            } else {
                let v = [0, 1, 2].map(|c: usize| t[c].v.get(i).copied().unwrap_or(0.0) * if even { 1.0 } else { t[c].q });
                let s = slope(v[0], v[1], v[2]);
                [v[0], s[0], s[1]]
            };
        }
        let reach = sides.map(|s| (3 * (s[0].max(0) + s[1].max(0)), 3 * (s[0].min(0) + s[1].min(0))));
        for by in (b & !3..top).step_by(4) {
            let mut e = sides.map(|s| s[2] + s[0] * (l & !3) as i64 + s[1] * by as i64);
            let rows_whole = by >= b && by + 4 <= top;
            let mut was = false;
            for bx in (l & !3..r).step_by(4) {
                let now = e;
                for i in 0..3 {
                    e[i] += 4 * sides[i][0];
                }
                if (0..3).any(|i| now[i] + reach[i].0 < 0) {
                    if was {
                        break;
                    }
                    continue;
                }
                was = true;
                let mut on = ALL;
                if (0..3).any(|i| now[i] + reach[i].1 < 0) {
                    on = 0;
                    for i in 0..W as i64 {
                        let (x, y) = (i & 3, i >> 2);
                        on |= ((0..3).all(|k| now[k] + sides[k][0] * x + sides[k][1] * y >= 0) as u32) << i;
                    }
                }
                if !rows_whole || bx < l || bx + 4 > r {
                    for i in 0..W as i32 {
                        let (x, y) = (bx + (i & 3), by + (i >> 2));
                        if x < l || x >= r || y < b || y >= top {
                            on &= !(1 << i);
                        }
                    }
                }
                if on == 0 {
                    continue;
                }
                let (mut dx, mut dy) = ([0.0f32; W], [0.0f32; W]);
                for i in 0..W {
                    dx[i] = (bx + (i as i32 & 3)) as f32 + 0.5 - ox;
                    dy[i] = (by + (i as i32 >> 2)) as f32 + 0.5 - oy;
                }
                let (mut z, mut q) = ([0.0f32; W], [0.0f32; W]);
                for i in 0..W {
                    z[i] = (z0 + sz[0] * dx[i] + sz[1] * dy[i]).clamp(0.0, 1.0);
                    q[i] = t[0].q + sq[0] * dx[i] + sq[1] * dy[i];
                }
                // Those that the tests would throw away anyway need no colour.
                let early = !self.shader.discards && !self.shader.uses_depth;
                let on = if early { self.tests(bx, by, on, &z, front) } else { on };
                if on == 0 {
                    continue;
                }
                let mut w = [1.0f32; W];
                if !even {
                    for i in 0..W {
                        w[i] = 1.0 / q[i];
                    }
                }
                let m = &mut self.machine.r;
                for (f, s) in self.passed.iter().zip(&planes).take(n) {
                    let mut o: Lane = [0; W];
                    if f.flat {
                        o = [s[0].to_bits(); W];
                    } else {
                        for i in 0..W {
                            o[i] = ((s[0] + s[1] * dx[i] + s[2] * dy[i]) * w[i]).to_bits();
                        }
                    }
                    set(m, f.to, o);
                }
                let on = self.shade(bx, by, on, &mut z, &q, front)?;
                let on = if early { on } else { self.tests(bx, by, on, &z, front) };
                self.write(bx, by, on);
            }
        }
        Ok(())
    }

    /// For points: everything after the varyings.
    fn square(&mut self, bx: i32, by: i32, on: u32, mut z: [f32; W], q: [f32; W], front: bool) -> Result<(), TooLong> {
        let on = self.shade(bx, by, on, &mut z, &q, front)?;
        let on = self.tests(bx, by, on, &z, front);
        self.write(bx, by, on);
        Ok(())
    }

    fn shade(&mut self, bx: i32, by: i32, on: u32, z: &mut [f32; W], q: &[f32; W], front: bool) -> Result<u32, TooLong> {
        let m = &mut self.machine.r;
        let (mut x, mut y): (Lane, Lane) = ([0; W], [0; W]);
        for i in 0..W {
            x[i] = ((bx + (i as i32 & 3)) as f32 + 0.5).to_bits();
            y[i] = ((by + (i as i32 >> 2)) as f32 + 0.5).to_bits();
        }
        let c = self.own.frag_coord;
        set(m, c, x);
        set(m, c + 1, y);
        set(m, c + 2, z.map(f32::to_bits));
        set(m, c + 3, q.map(f32::to_bits));
        set(m, self.own.front, [(front as u32).wrapping_neg(); W]);
        // The neighbours of a pixel run too, when it looks at how things change.
        let mut four = 0;
        for k in [0, 2, 8, 10] {
            if on >> k & 0x33 != 0 {
                four |= 0x33 << k;
            }
        }
        self.work += self.shader.program.code.len() as u64;
        let alive = self.machine.run(&self.shader.program, four, self.units, self.left)?;
        if self.shader.uses_depth
            && let Some(d) = self.machine.r.get(self.own.frag_depth as usize)
        {
            for i in 0..W {
                z[i] = f32::from_bits(d[i]).clamp(0.0, 1.0);
            }
        }
        Ok(on & alive)
    }

    /// The stencil and depth tests, with what they write; gives back the pixels that pass.
    fn tests(&mut self, bx: i32, by: i32, mut on: u32, z: &[f32; W], front: bool) -> u32 {
        let s = self.state;
        let stencil = s.stencil_test && (self.stencil.is_some() || (self.together && self.depth.as_ref().is_some_and(|d| !d.image.stencil.is_empty())));
        let deep = s.depth_test && self.depth.as_ref().is_some_and(|d| matches!(d.image.store, Store::Depth(ref v) if !v.is_empty()));
        if on == 0 || (!stencil && !deep) {
            return on;
        }
        let side = &s.stencil[!front as usize];
        let mut failed = 0;
        let place = |t: &Target, i: usize| t.image.place(bx as u32 + (i as u32 & 3), by as u32 + (i as u32 >> 2), t.layer);
        let asked = on;
        if stencil {
            let t = if self.together { self.depth.as_ref() } else { self.stencil.as_ref() };
            if let Some(t) = t {
                for i in 0..W {
                    if on >> i & 1 != 0 {
                        let v = t.image.stencil.get(place(t, i)).copied().unwrap_or(0) as u32;
                        let r = side.reference.clamp(0, 255) as u32;
                        if !compare(side.func, (r & side.mask) as f32, (v & side.mask) as f32) {
                            failed |= 1 << i;
                        }
                    }
                }
            }
            on &= !failed;
        }
        let mut deep_failed = 0;
        if deep && let Some(t) = &mut self.depth {
            let first = place(t, 0);
            let wide = t.image.w as usize;
            let bits = t.image.format.bits[0];
            if let Store::Depth(v) = &mut t.image.store {
                for i in 0..W {
                    if on >> i & 1 == 0 {
                        continue;
                    }
                    if let Some(d) = v.get_mut(first + (i >> 2) * wide + (i & 3)) {
                        let z = if bits == 16 { super::run::flo(z[i] * 65535.0 + 0.5) / 65535.0 } else { z[i] };
                        if compare(s.depth_func, z, *d) {
                            if s.depth_write {
                                *d = z;
                            }
                        } else {
                            deep_failed |= 1 << i;
                        }
                    }
                }
            }
            on &= !deep_failed;
        }
        if stencil && side.write != 0 {
            let t = if self.together { self.depth.as_mut() } else { self.stencil.as_mut() };
            if let Some(t) = t {
                for i in 0..W {
                    if asked >> i & 1 == 0 {
                        continue;
                    }
                    let op = side.ops[if failed >> i & 1 != 0 { 0 } else if deep_failed >> i & 1 != 0 { 1 } else { 2 }];
                    let at = place(t, i);
                    if op != 0x1E00
                        && let Some(v) = t.image.stencil.get_mut(at)
                    {
                        let n = match op {
                            0 => 0,
                            0x1E01 => side.reference.clamp(0, 255) as u8,
                            0x1E02 => v.saturating_add(1),
                            0x1E03 => v.saturating_sub(1),
                            0x8507 => v.wrapping_add(1),
                            0x8508 => v.wrapping_sub(1),
                            _ => !*v,
                        };
                        let m = side.write as u8;
                        *v = *v & !m | n & m;
                    }
                }
            }
        }
        on
    }

    fn write(&mut self, bx: i32, by: i32, on: u32) {
        self.samples += on.count_ones() as u64;
        if on == 0 {
            return;
        }
        let s = self.state;
        for (t, out) in self.colors.iter_mut().zip(&self.outs) {
            let (Some(t), Some((reg, parts, base))) = (t, out) else { continue };
            let mut c: [Lane; 4] = [[0; W], [0; W], [0; W], [if *base == Base::F { 1.0f32.to_bits() } else { 1 }; W]];
            for (k, c) in c.iter_mut().enumerate().take(*parts as usize) {
                if let Some(r) = self.machine.r.get(*reg as usize + k) {
                    *c = *r;
                }
            }
            let image = &mut t.image;
            let first = image.place(bx as u32, by as u32, t.layer);
            let wide = image.w as usize;
            let whole = matches!(image.format.kind, Kind::Int | Kind::Uint);
            if whole != (*base != Base::F) {
                continue;
            }
            let blend = s.blend && !whole;
            let every = s.color_mask == [true; 4];
            let plain = image.format.gl == 0x8058;
            if let Store::Bytes(v) = &mut image.store
                && plain
                && every
            {
                let mut p = c.map(|l| l.map(|x| inside(f32::from_bits(x))));
                if blend {
                    let mut to = [[0.0f32; W]; 4];
                    for i in 0..W {
                        if on >> i & 1 != 0
                            && let Some(b) = v.get(first + (i >> 2) * wide + (i & 3))
                        {
                            for k in 0..4 {
                                to[k][i] = b[k] as f32 * (1.0 / 255.0);
                            }
                        }
                    }
                    p = mix_all(s, &p, &to).map(|l| l.map(inside));
                }
                // All sixteen at once: the rounding is done by a number so large that only whole ones stand after it.
                let mut o = [0u32; W];
                for i in 0..W {
                    let b = |x: f32| (x * 255.0 + 8_388_608.0).to_bits() & 255;
                    o[i] = b(p[0][i]) | b(p[1][i]) << 8 | b(p[2][i]) << 16 | b(p[3][i]) << 24;
                }
                for row in 0..4 {
                    let at = first + row * wide;
                    let bits = on >> (4 * row) & 15;
                    if bits == 15
                        && let Some(to) = v.get_mut(at..at + 4)
                    {
                        for k in 0..4 {
                            to[k] = o[4 * row + k].to_le_bytes();
                        }
                        continue;
                    }
                    for k in 0..4 {
                        if bits >> k & 1 != 0
                            && let Some(to) = v.get_mut(at + k)
                        {
                            *to = o[4 * row + k].to_le_bytes();
                        }
                    }
                }
                continue;
            }
            for i in 0..W {
                if on >> i & 1 == 0 {
                    continue;
                }
                let at = first + (i >> 2) * wide + (i & 3);
                let mut p = [0, 1, 2, 3].map(|k: usize| f32::from_bits(c[k][i]));
                let srgb = image.format.srgb;
                if blend {
                    let mut to = image.get(at);
                    if srgb {
                        for v in &mut to[..3] {
                            *v = from_srgb(*v);
                        }
                    }
                    p = mix(s, p, to, image.format.kind == Kind::Unorm);
                }
                if srgb {
                    for v in &mut p[..3] {
                        *v = to_srgb(v.clamp(0.0, 1.0));
                    }
                }
                if !every {
                    let old = image.get(at);
                    for k in 0..4 {
                        if !s.color_mask[k] {
                            p[k] = old[k];
                        }
                    }
                }
                image.put(at, p);
            }
        }
    }
}

fn set(r: &mut [Lane], i: u32, v: Lane) {
    if let Some(x) = r.get_mut(i as usize) {
        *x = v;
    }
}

/// Between 0 and 1; what is not a number is 0.
#[inline(always)]
fn inside(x: f32) -> f32 {
    let x = if x > 0.0 { x } else { 0.0 };
    if x < 1.0 { x } else { 1.0 }
}

/// `mix` for sixteen pixels.
fn mix_all(s: &State, src: &[[f32; W]; 4], dst: &[[f32; W]; 4]) -> [[f32; W]; 4] {
    let factor = |f: u32, k: usize| -> [f32; W] {
        let other = |l: &[f32; W]| l.map(|x| 1.0 - x);
        match f {
            0 => [0.0; W],
            1 => [1.0; W],
            0x0300 => src[k],
            0x0301 => other(&src[k]),
            0x0302 => src[3],
            0x0303 => other(&src[3]),
            0x0304 => dst[3],
            0x0305 => other(&dst[3]),
            0x0306 => dst[k],
            0x0307 => other(&dst[k]),
            0x0308 => core::array::from_fn(|i| if k == 3 { 1.0 } else { src[3][i].min(1.0 - dst[3][i]) }),
            0x8001 => [s.constant[k]; W],
            0x8002 => [1.0 - s.constant[k]; W],
            0x8003 => [s.constant[3]; W],
            _ => [1.0 - s.constant[3]; W],
        }
    };
    let mut o = [[0.0; W]; 4];
    for k in 0..4 {
        let a = (k == 3) as usize;
        let (x, y) = (factor(s.factors[2 * a], k), factor(s.factors[2 * a + 1], k));
        let (p, q) = (&src[k], &dst[k]);
        for i in 0..W {
            let (u, v) = (p[i] * x[i], q[i] * y[i]);
            o[k][i] = match s.equations[a] {
                0x8006 => u + v,
                0x800A => u - v,
                0x800B => v - u,
                0x8007 => p[i].min(q[i]),
                _ => p[i].max(q[i]),
            };
        }
    }
    o
}

fn mix(s: &State, src: [f32; 4], dst: [f32; 4], fixed: bool) -> [f32; 4] {
    let src = if fixed { src.map(|v| v.max(0.0).min(1.0)) } else { src };
    let factor = |f: u32, k: usize| -> f32 {
        match f {
            0 => 0.0,
            1 => 1.0,
            0x0300 => src[k],
            0x0301 => 1.0 - src[k],
            0x0302 => src[3],
            0x0303 => 1.0 - src[3],
            0x0304 => dst[3],
            0x0305 => 1.0 - dst[3],
            0x0306 => dst[k],
            0x0307 => 1.0 - dst[k],
            0x0308 => {
                if k == 3 {
                    1.0
                } else {
                    src[3].min(1.0 - dst[3])
                }
            }
            0x8001 => s.constant[k],
            0x8002 => 1.0 - s.constant[k],
            0x8003 => s.constant[3],
            _ => 1.0 - s.constant[3],
        }
    };
    core::array::from_fn(|k| {
        let a = (k == 3) as usize;
        let eq = s.equations[a];
        if eq == 0x8007 {
            return src[k].min(dst[k]);
        }
        if eq == 0x8008 {
            return src[k].max(dst[k]);
        }
        let (x, y) = (src[k] * factor(s.factors[2 * a], k), dst[k] * factor(s.factors[2 * a + 1], k));
        match eq {
            0x800A => x - y,
            0x800B => y - x,
            _ => x + y,
        }
    })
}

/// For `clear`: one colour in a format that keeps bytes.
pub fn as_bytes(t: &Image, p: [f32; 4]) -> [u8; 4] {
    to_bytes(t.format, p)
}
