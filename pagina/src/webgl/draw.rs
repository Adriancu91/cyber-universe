//! One draw call: the checks before it, the corners through the vertex shader, then the shapes to raster.rs
//! (OpenGL ES 3.0, 2.8 to 2.15; WebGL 1.0, 6).

use super::glsl::{Base, Ty};
use super::program::Linked;
use super::raster::{HEAD, Job, State};
use super::run::{ALL, Dim, Lane, TooLong, W, from_half};
use super::texture::{self, Bound, Image, Kind, Units};
use super::{Attrib, BAD_ENUM, BAD_FRAMEBUFFER, BAD_OPERATION, BAD_VALUE, COMPLETE, Gl, UNITS, attrib_size, packed};
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

/// The most instructions of one call, for all its corners and pixels (sixteen at a time).
const BUDGET: u64 = 600_000_000;
/// How many corners are worked on together.
const PART: usize = 3 * 4096;

fn fetch(t: &Attrib, data: &[u8], index: u32) -> [u32; 4] {
    let part = attrib_size(t.kind).unwrap_or(4) as usize;
    let size = if packed(t.kind) { 4 } else { t.size as usize * part };
    let at = t.offset as usize + index as usize * if t.stride == 0 { size } else { t.stride as usize };
    let one = if t.whole { 1 } else { 1.0f32.to_bits() };
    let mut o = [0, 0, 0, one];
    let Some(b) = data.get(at..at + size) else { return o };
    if packed(t.kind) {
        let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        for (k, (s, bits)) in [(0, 10), (10, 10), (20, 10), (30, 2)].into_iter().enumerate() {
            let raw = v >> s & ((1 << bits) - 1);
            let x = if t.kind == 0x8D9F {
                let signed = ((raw << (32 - bits)) as i32 >> (32 - bits)) as f32;
                if t.normalized { (signed / ((1 << (bits - 1)) - 1) as f32).max(-1.0) } else { signed }
            } else if t.normalized {
                raw as f32 / ((1 << bits) - 1) as f32
            } else {
                raw as f32
            };
            o[k] = x.to_bits();
        }
        return o;
    }
    for (k, o) in o.iter_mut().enumerate().take(t.size as usize) {
        let b = &b[k * part..(k + 1) * part];
        let (signed, unsigned, top) = match t.kind {
            texture::BYTE => (b[0] as i8 as i32, 0, 127.0),
            texture::UBYTE => (0, b[0] as u32, 255.0),
            texture::SHORT => (i16::from_le_bytes([b[0], b[1]]) as i32, 0, 32767.0),
            texture::USHORT => (0, u16::from_le_bytes([b[0], b[1]]) as u32, 65535.0),
            texture::HALF => {
                *o = from_half(u16::from_le_bytes([b[0], b[1]]) as u32).to_bits();
                continue;
            }
            texture::INT => (i32::from_le_bytes([b[0], b[1], b[2], b[3]]), 0, 2_147_483_647.0),
            texture::UINT => (0, u32::from_le_bytes([b[0], b[1], b[2], b[3]]), 4_294_967_295.0),
            _ => {
                *o = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                continue;
            }
        };
        let plus = matches!(t.kind, texture::UBYTE | texture::USHORT | texture::UINT);
        *o = if t.whole {
            if plus { unsigned } else { signed as u32 }
        } else {
            let v = if plus { unsigned as f64 } else { signed as f64 };
            (if t.normalized { (v / top).max(-1.0) } else { v } as f32).to_bits()
        };
    }
    o
}

/// For a float attribute fed by whole numbers or the other way round the standard asks for a mistake.
fn same_kind(base: Base, whole: bool, kind: u32) -> bool {
    match base {
        Base::F | Base::B => !whole,
        Base::I => whole && matches!(kind, texture::BYTE | texture::SHORT | texture::INT),
        Base::U => whole && matches!(kind, texture::UBYTE | texture::USHORT | texture::UINT),
    }
}

impl Gl {
    pub(super) fn draw(&mut self, mode: u32, first: f64, count: f64, kind: u32, instances: f64) -> Result<bool, u32> {
        if mode > 6 {
            return Err(BAD_ENUM);
        }
        if count < 0.0 || first < 0.0 || instances < 0.0 {
            return Err(BAD_VALUE);
        }
        let size = match kind {
            0 => 0,
            texture::UBYTE => 1,
            texture::USHORT => 2,
            texture::UINT if self.v2 || self.has("OES_element_index_uint") => 4,
            _ => return Err(BAD_ENUM),
        };
        if size > 0 && first as u64 % size != 0 {
            return Err(BAD_OPERATION);
        }
        let array = self.arrays.get(&self.array).ok_or(BAD_OPERATION)?;
        if size > 0 && !self.buffers.contains_key(&array.elements) {
            return Err(BAD_OPERATION);
        }
        let p = self.programs.get(&self.program).and_then(|p| p.linked.as_ref()).ok_or(BAD_OPERATION)?;
        if self.status(self.draw_to) != COMPLETE {
            return Err(BAD_FRAMEBUFFER);
        }
        let [f, b] = &self.state.stencil;
        if self.caps.contains(&0x0B90) && (f.reference.clamp(0, 255) != b.reference.clamp(0, 255) || f.mask & 255 != b.mask & 255 || f.write & 255 != b.write & 255) {
            return Err(BAD_OPERATION);
        }
        let feedback = self.feedbacks.get(&self.feedback).filter(|f| f.active && !f.paused).cloned();
        if let Some(f) = &feedback {
            let fits = match f.mode {
                0 => mode == 0,
                1 => matches!(mode, 1..=3),
                _ => matches!(mode, 4..=6),
            };
            if !fits || f.program != self.program {
                return Err(BAD_OPERATION);
            }
        }
        // The corners: their numbers, and the largest.
        let (count, first) = (count as usize, first as usize);
        let many = instances as usize;
        let mut order: Vec<u32> = Vec::new();
        let mut top = None;
        if size > 0 {
            let data = &self.buffers.get(&array.elements).ok_or(BAD_OPERATION)?.data;
            let part = data.get(first..first + count * size as usize).ok_or(BAD_OPERATION)?;
            let none = match size {
                1 => 0xff,
                2 => 0xffff,
                _ => u32::MAX,
            };
            order.reserve(count);
            for c in part.chunks_exact(size as usize) {
                let v = c.iter().rev().fold(0u32, |a, b| a << 8 | *b as u32);
                // (The largest number starts a new shape, in WebGL 2.)
                let v = if v == none && self.v2 { u32::MAX } else { v };
                if v != u32::MAX {
                    top = top.max(Some(v));
                }
                order.push(v);
            }
        } else if count > 0 {
            top = Some((first + count - 1).min(u32::MAX as usize) as u32);
        }
        let mut shared = false;
        for a in &p.attributes {
            let Ty::Num(base, c, _) = a.ty else { continue };
            for k in 0..c as usize {
                let t = &array.at[(a.location as usize + k).min(15)];
                if !t.on {
                    shared |= true;
                    if self.v2 && !(self.generic[(a.location as usize + k).min(15)].1 == base || base == Base::B) {
                        return Err(BAD_OPERATION);
                    }
                    continue;
                }
                let data = &self.buffers.get(&t.buffer).ok_or(BAD_OPERATION)?.data;
                if self.v2 && !same_kind(base, t.whole, t.kind) {
                    return Err(BAD_OPERATION);
                }
                let last = if t.divisor == 0 { top } else if many > 0 { Some((many as u32 - 1) / t.divisor) } else { None };
                shared |= t.divisor == 0;
                if let (Some(last), true, true) = (last, count > 0, many > 0) {
                    let size = if packed(t.kind) { 4 } else { t.size as u64 * attrib_size(t.kind).unwrap_or(4) as u64 };
                    let step = if t.stride == 0 { size } else { t.stride as u64 };
                    if t.offset as u64 + last as u64 * step + size > data.len() as u64 {
                        return Err(BAD_OPERATION);
                    }
                }
            }
        }
        // (An array that is on but has no buffer is a mistake even when the program does not use it.)
        if array.at.iter().any(|t| t.on && t.buffer == 0) {
            return Err(BAD_OPERATION);
        }
        // WebGL 1: at least one attribute must change from corner to corner.
        if !self.v2 && many > 0 && !shared && !p.attributes.is_empty() {
            return Err(BAD_OPERATION);
        }
        self.textures_fit(p)?;
        let blocks: Vec<(usize, u32, u32, u32, u32)> = p.blocks.iter().enumerate().map(|(i, b)| (i, b.size, self.blocks[b.binding as usize].0, self.blocks[b.binding as usize].1, self.blocks[b.binding as usize].2)).collect();
        for (_, need, id, at, len) in &blocks {
            let have = self.buffers.get(id).ok_or(BAD_OPERATION)?.data.len() as u64;
            if (*len as u64).min(have.saturating_sub(*at as u64)) < *need as u64 {
                return Err(BAD_OPERATION);
            }
        }
        if let Some(f) = &feedback {
            self.room_for_capture(p, f, mode, count, many)?;
        }
        if count == 0 || many == 0 {
            return Ok(true);
        }
        // From here on nothing can go wrong but time.
        let Some(mut l) = self.programs.get_mut(&self.program).and_then(|p| p.linked.take()) else { return Err(BAD_OPERATION) };
        for (i, _, id, at, _) in &blocks {
            if let Some(b) = self.buffers.get(id) {
                l.fill_block(*i, b.data.get(*at as usize..).unwrap_or(&[]));
            }
        }
        let mut s = self.state.clone();
        s.depth_test = self.caps.contains(&0x0B71);
        s.stencil_test = self.caps.contains(&0x0B90);
        s.blend = self.caps.contains(&0x0BE2);
        s.scissor = self.caps.contains(&0x0C11).then_some(self.scissor);
        s.cull = self.caps.contains(&0x0B44).then_some(self.cull);
        s.offset = self.caps.contains(&0x8037).then_some(self.offset);
        let nothing = self.caps.contains(&0x8C89);
        let targets = self.targets();
        let mut written = Captured::default();
        let (r, samples, work, targets) = self.paint(&mut l, s, targets, nothing, mode, first, count, &order, many, feedback.is_some(), &mut written);
        self.work += work;
        self.put_back(targets);
        if let Some(q) = self.queries.get_mut(&self.running[0]) {
            q.result += samples;
        }
        if feedback.is_some() {
            self.capture(&l, written);
        }
        if let Some(p) = self.programs.get_mut(&self.program) {
            p.linked = Some(l);
        }
        // (A program that does not end: the script's side makes the context lost, as the cards do.)
        Ok(r.is_ok())
    }

    /// Two kinds of samplers on one unit, or a texture that is also drawn on: mistakes.
    fn textures_fit(&self, l: &Linked) -> Result<(), u32> {
        let mut kinds: BTreeMap<u32, (Dim, Base, bool)> = BTreeMap::new();
        let target = self.framebuffers.get(&self.draw_to);
        for (s, units) in l.samplers() {
            for u in units {
                let me = (s.dim, s.base, s.shadow);
                if kinds.insert(*u, me).is_some_and(|o| o != me) {
                    return Err(BAD_OPERATION);
                }
                let k = [Dim::D2, Dim::Cube, Dim::D3, Dim::Layers].iter().position(|d| *d == s.dim).unwrap_or(0);
                let id = self.units[(*u as usize).min(UNITS - 1)][k];
                let Some(t) = self.textures.get(&id) else { continue };
                let drawn = target.is_some_and(|f| f.at.iter().enumerate().any(|(k, a)| {
                    a.kind == 2 && a.id == id && a.level >= t.base && a.level <= t.last && (a.level == t.base || matches!(t.look.min, 0x2700..=0x2703)) && (k >= super::DEPTH_AT || f.draw.get(k).is_some_and(|d| *d != 0))
                }));
                if drawn {
                    return Err(BAD_OPERATION);
                }
                if self.v2 && let Some(m) = t.faces.first().and_then(|f| f.get(t.base as usize)).filter(|m| m.w > 0) {
                    let base = match m.format.kind {
                        Kind::Int => Base::I,
                        Kind::Uint => Base::U,
                        _ => Base::F,
                    };
                    let look = self.samplers.get(&self.unit_samplers[(*u as usize).min(UNITS - 1)]).map_or(&t.look, |s| &s.look);
                    if base != s.base || (s.shadow && !(matches!(m.format.kind, Kind::Depth | Kind::DepthStencil) && look.compare)) {
                        return Err(BAD_OPERATION);
                    }
                }
            }
        }
        Ok(())
    }

    /// The texture on a unit, when it is whole.
    fn look_at(&self, unit: usize, dim: Dim) -> Option<Bound<'_>> {
        let k = [Dim::D2, Dim::Cube, Dim::D3, Dim::Layers].iter().position(|d| *d == dim)?;
        let t = self.textures.get(&self.units.get(unit)?[k])?;
        let look = self.samplers.get(&self.unit_samplers[unit]).map_or(&t.look, |s| &s.look);
        let mut base = t.base as usize;
        if let Some(n) = t.fixed {
            base = base.min(n as usize - 1);
        }
        let first = t.faces.first()?.get(base).filter(|m| m.w > 0 && m.h > 0)?;
        let levels = matches!(look.min, 0x2700..=0x2703);
        let smooth = look.mag != 0x2600 || !matches!(look.min, 0x2600 | 0x2700);
        let f = first.format;
        let can = match f.kind {
            Kind::Int | Kind::Uint => false,
            Kind::Depth | Kind::DepthStencil => !self.v2 || look.compare || false,
            _ => f.filter || if f.bits.contains(&16) { self.has("OES_texture_half_float_linear") } else { self.has("OES_texture_float_linear") },
        };
        let can = can && (self.v2 || f.kind != Kind::Float || if f.bits.contains(&16) { self.has("OES_texture_half_float_linear") } else { self.has("OES_texture_float_linear") });
        if smooth && !can {
            return None;
        }
        if !self.v2 && (!first.w.is_power_of_two() || !first.h.is_power_of_two()) && (levels || (dim != Dim::Cube && look.wrap[..2] != [0x812F; 2])) {
            return None;
        }
        let top = first.w.max(first.h).max(if dim == Dim::D3 { first.d } else { 1 }).ilog2() as usize;
        let mut last = (base + top).min(t.last.max(t.base) as usize);
        if let Some(n) = t.fixed {
            last = last.min(n as usize - 1);
        }
        let upto = if levels { last } else { base };
        for face in &t.faces {
            for l in base..=upto {
                let m: &Image = face.get(l)?;
                let s = |x: u32| (x >> (l - base)).max(1);
                if m.w != s(first.w) || m.h != s(first.h) || m.d != (if dim == Dim::D3 { s(first.d) } else { first.d }) || m.format.gl != f.gl {
                    return None;
                }
            }
        }
        if dim == Dim::Cube && first.w != first.h {
            return None;
        }
        Some(Bound { dim, faces: &t.faces, look, base, last })
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(&self, l: &mut Linked, state: State, t: super::Targets, nothing: bool, mode: u32, first: usize, count: usize, order: &[u32], many: usize, capture: bool, written: &mut Captured) -> (Result<(), TooLong>, u64, u64, super::Targets) {
        let mut units = Units { list: Vec::new(), srgb: &self.srgb };
        for (s, list) in l.samplers() {
            for u in list {
                while units.list.len() <= *u as usize {
                    units.list.push(None);
                }
                units.list[*u as usize] = self.look_at(*u as usize, s.dim);
            }
        }
        let super::Targets { from, at, colors, hidden, drawn, depth, stencil, together, size } = t;
        let (vertex, fragment) = (l.vertex.clone(), l.fragment.clone());
        for (m, s) in l.machines.iter_mut().zip([&vertex, &fragment]) {
            for (k, v) in [state.range[0], state.range[1], state.range[1] - state.range[0]].into_iter().enumerate() {
                if let Some(x) = m.r.get_mut(s.own.depth_range as usize + k) {
                    *x = [v.to_bits(); W];
                }
            }
        }
        let [vm, fm] = &mut l.machines;
        let mut left = BUDGET;
        let mut left_v = BUDGET;
        let mut job = Job {
            state: &state,
            shader: &fragment,
            machine: fm,
            units: &units,
            own: fragment.own,
            passed: &l.passed,
            outs: l.outs.clone(),
            colors,
            depth,
            stencil,
            together,
            size,
            left: &mut left,
            samples: 0,
            work: 0,
        };
        let array = self.arrays.get(&self.array).cloned().unwrap_or_default();
        // For each register of an attribute: where it comes from.
        let mut feeds: Vec<(u32, usize, usize)> = Vec::new();
        for a in &l.attributes {
            if let Ty::Num(_, c, r) = a.ty {
                for i in 0..c as usize {
                    feeds.push((a.reg + (i * r as usize) as u32, (a.location as usize + i).min(15), r as usize));
                }
            }
        }
        let caught: Vec<u32> = if capture { l.captured.iter().flat_map(|c| (0..c.1.size() * c.2).map(move |i| c.3 + i)).collect() } else { Vec::new() };
        let wide = HEAD + l.from.len() + caught.len();
        let shown = HEAD + l.from.len();
        let mut work = 0u64;
        // So many corners that the next part needs again.
        let (step, back) = match mode {
            0 => (PART, 0),
            1 => (PART, 0),
            2 | 3 => (PART, 1),
            4 => (PART, 0),
            _ => (PART, 2),
        };
        let mut out: Vec<f32> = Vec::new();
        let mut run = |index: &[u32], instance: u32, out: &mut Vec<f32>| -> Result<(), TooLong> {
            out.clear();
            out.resize(index.len() * wide, 0.0);
            for (b, chunk) in index.chunks(W).enumerate() {
                for (reg, at, parts) in &feeds {
                    let t = &array.at[*at];
                    let mut v: [Lane; 4] = [[0; W]; 4];
                    if t.on {
                        let data = self.buffers.get(&t.buffer).map_or(&[][..], |b| &b.data);
                        for (i, x) in chunk.iter().enumerate() {
                            let p = fetch(t, data, if t.divisor == 0 { *x } else { instance / t.divisor });
                            for k in 0..4 {
                                v[k][i] = p[k];
                            }
                        }
                    } else {
                        v = self.generic[*at].0.map(|x| [x; W]);
                    }
                    for (k, v) in v.iter().enumerate().take(*parts) {
                        if let Some(r) = vm.r.get_mut(*reg as usize + k) {
                            *r = *v;
                        }
                    }
                }
                if vertex.version == 300 {
                    let mut ids: Lane = [0; W];
                    ids[..chunk.len()].copy_from_slice(chunk);
                    if let Some(r) = vm.r.get_mut(vertex.own.vertex_id as usize) {
                        *r = ids;
                    }
                    if let Some(r) = vm.r.get_mut(vertex.own.instance_id as usize) {
                        *r = [instance; W];
                    }
                }
                work += vertex.program.code.len() as u64;
                let on = if chunk.len() == W { ALL } else { (1 << chunk.len()) - 1 };
                vm.run(&vertex.program, on, &units, &mut left_v)?;
                let own = &vertex.own;
                let regs = (0..4).map(|k| own.position + k).chain([own.point_size]).chain(l.from.iter().copied()).chain(caught.iter().copied());
                for (k, r) in regs.enumerate() {
                    let Some(v) = vm.r.get(r as usize) else { continue };
                    for i in 0..chunk.len() {
                        // (A program that does not say how large its points are: one pixel.)
                        out[(b * W + i) * wide + k] = if k == 4 && !vertex.uses_point_size { 1.0 } else { f32::from_bits(v[i]) };
                    }
                }
            }
            Ok(())
        };
        let mut r = Ok(());
        'all: for instance in 0..many as u32 {
            // The shapes between two restarts.
            let mut at = 0;
            while at < count {
                let end = if order.is_empty() { count } else { order[at..].iter().position(|x| *x == u32::MAX).map_or(count, |k| at + k) };
                let total = end - at;
                let mut from = 0;
                let mut loop_first: Vec<f32> = Vec::new();
                while from < total {
                    let upto = (from + step).min(total);
                    // Each corner goes through the shader once, even when several triangles have it.
                    let mut index: Vec<u32> = Vec::new();
                    let mut places: Vec<u32> = Vec::new();
                    if order.is_empty() {
                        index.extend((from..upto).map(|k| (first + at + k) as u32));
                    } else {
                        let part = &order[at + from..at + upto];
                        let (low, high) = part.iter().fold((u32::MAX, 0), |(a, b), x| (a.min(*x), b.max(*x)));
                        let spread = (high - low) as usize + 1;
                        places.reserve(part.len());
                        if spread <= 4 * part.len() + 1024 {
                            let mut seen = vec![u32::MAX; spread];
                            for x in part {
                                let s = &mut seen[(x - low) as usize];
                                if *s == u32::MAX {
                                    *s = index.len() as u32;
                                    index.push(*x);
                                }
                                places.push(*s);
                            }
                        } else {
                            let mut seen: BTreeMap<u32, u32> = BTreeMap::new();
                            for x in part {
                                let k = *seen.entry(*x).or_insert_with(|| {
                                    index.push(*x);
                                    index.len() as u32 - 1
                                });
                                places.push(k);
                            }
                        }
                    }
                    // A fan needs its first corner in every part.
                    let fan = mode == 6 && from > 0;
                    if fan {
                        index.push(if order.is_empty() { (first + at) as u32 } else { order[at] });
                    }
                    if let Err(e) = run(&index, instance, &mut out) {
                        r = Err(e);
                        break 'all;
                    }
                    let n = upto - from;
                    let place = |k: usize| if places.is_empty() { k } else { places[k] as usize };
                    let whole = |k: usize| &out[k * wide..(k + 1) * wide];
                    let c = |k: usize| whole(place(k));
                    let middle = if fan { whole(index.len() - 1) } else { c(0) };
                    let mut shape = |v: &[&[f32]]| -> Result<(), TooLong> {
                        if capture {
                            for x in v {
                                written.rows.extend_from_slice(&x[shown..]);
                            }
                            written.shapes += 1;
                        }
                        if nothing {
                            return Ok(());
                        }
                        match v {
                            [a] => job.point(&a[..shown]),
                            [a, b] => job.line(&a[..shown], &b[..shown]),
                            [a, b, c] => job.triangle(&a[..shown], &b[..shown], &c[..shown]),
                            _ => Ok(()),
                        }
                    };
                    let done = (|| {
                        match mode {
                            0 => (0..n).try_for_each(|k| shape(&[c(k)])),
                            1 => (0..n / 2).try_for_each(|k| shape(&[c(2 * k), c(2 * k + 1)])),
                            2 | 3 => {
                                if mode == 2 && from == 0 {
                                    loop_first = c(0).to_vec();
                                }
                                (1..n).try_for_each(|k| shape(&[c(k - 1), c(k)]))?;
                                if mode == 2 && upto == total && total > 1 {
                                    shape(&[c(n - 1), &loop_first])?;
                                }
                                Ok(())
                            }
                            4 => (0..n / 3).try_for_each(|k| shape(&[c(3 * k), c(3 * k + 1), c(3 * k + 2)])),
                            5 => (2..n).try_for_each(|k| if (from + k) % 2 == 0 { shape(&[c(k - 2), c(k - 1), c(k)]) } else { shape(&[c(k - 1), c(k - 2), c(k)]) }),
                            _ => ((if fan { 1 } else { 2 })..n).try_for_each(|k| shape(&[middle, c(k - 1), c(k)])),
                        }
                    })();
                    if done.is_err() {
                        r = done;
                        break 'all;
                    }
                    if upto == total {
                        break;
                    }
                    from = upto - back;
                }
                at = end + 1;
            }
        }
        let Job { colors, depth, stencil, samples, work: pixels, .. } = job;
        (r, samples, work + pixels, super::Targets { from, at, colors, hidden, drawn, depth, stencil, together, size })
    }

    /// Is there room in the buffers for what the call will write?
    fn room_for_capture(&self, l: &Linked, f: &super::Feedback, mode: u32, count: usize, many: usize) -> Result<(), u32> {
        let corners = match mode {
            0 => count,
            1 => count / 2 * 2,
            2 => if count < 2 { 0 } else { 2 * count },
            3 => 2 * count.saturating_sub(1),
            4 => count / 3 * 3,
            _ => 3 * count.saturating_sub(2),
        } * many;
        for (k, size) in capture_sizes(l).iter().enumerate() {
            let (id, at, len) = f.buffers[k];
            let have = (self.buffers.get(&id).ok_or(BAD_OPERATION)?.data.len() as u64).saturating_sub(at as u64).min(len as u64);
            if (f.written as u64 + corners as u64) * *size as u64 * 4 > have {
                return Err(BAD_OPERATION);
            }
        }
        Ok(())
    }
    fn capture(&mut self, l: &Linked, w: Captured) {
        let sizes = capture_sizes(l);
        let all: usize = sizes.iter().sum();
        let Some(f) = self.feedbacks.get_mut(&self.feedback) else { return };
        if all == 0 {
            return;
        }
        let corners = w.rows.len() / all;
        let mut skip = 0;
        for (k, size) in sizes.iter().enumerate() {
            let (id, at, _) = f.buffers[k];
            if let Some(b) = self.buffers.get_mut(&id) {
                for (i, row) in w.rows.chunks_exact(all).enumerate() {
                    let o = at as usize + (f.written as usize + i) * size * 4;
                    if let Some(to) = b.data.get_mut(o..o + size * 4) {
                        for (t, v) in to.chunks_exact_mut(4).zip(&row[skip..skip + size]) {
                            t.copy_from_slice(&v.to_bits().to_le_bytes());
                        }
                    }
                }
            }
            skip += size;
        }
        f.written += corners as u32;
        if let Some(q) = self.queries.get_mut(&self.running[1]) {
            q.result += w.shapes;
        }
    }
}

/// How many numbers go in each buffer for one corner.
fn capture_sizes(l: &Linked) -> Vec<usize> {
    let each = l.captured.iter().map(|c| (c.1.size() * c.2) as usize);
    if l.capture_mode == 0x8C8D { each.collect() } else { vec![each.sum()] }
}

#[derive(Default)]
pub struct Captured {
    rows: Vec<f32>,
    shapes: u64,
}
