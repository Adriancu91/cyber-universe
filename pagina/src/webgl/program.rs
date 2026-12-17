//! Two shaders made into one program: what goes from one to the other, the attributes, the uniforms and where their values
//! are kept (WebGL 1.0, 5.14.9 and 5.14.10; WebGL 2.0, 3.7.7 to 3.7.16).

use super::glsl::{Base, Block, Global, Kind, Samp, Shader, Ty};
use super::run::{Dim, Machine, W};
use super::{ATTRIBS, BAD_ENUM, BAD_OPERATION, BAD_VALUE, BLOCKS, BUFFERS, CAPTURES, Gl, Op, UNIFORMS, UNITS, VARYINGS, list, n, num, raster, text};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_js::HostValue as V;

#[derive(Default)]
pub struct Program {
    /// vertex, fragment; 0 = none
    pub shaders: [u32; 2],
    pub asked: BTreeMap<String, u32>,
    pub capture: (Vec<String>, u32),
    pub linked: Option<Linked>,
    pub tried: bool,
    pub valid: bool,
    pub log: String,
    pub deleted: bool,
    serial: u32,
}

pub struct Uniform {
    /// With `[0]` at the end for an array.
    pub name: String,
    pub ty: Ty,
    pub count: u32,
    array: bool,
    /// Where it is in the registers of the two shaders.
    regs: [Option<u32>; 2],
    /// For the members of blocks: which block, where in it, steps between elements and columns, rows first.
    pub block: Option<(usize, u32, u32, u32, bool)>,
    /// For samplers: the units.
    pub units: Vec<u32>,
    first: u32,
}

pub struct Attribute {
    pub name: String,
    pub ty: Ty,
    pub location: u32,
    pub reg: u32,
}

pub struct Joined {
    pub name: String,
    pub size: u32,
    pub binding: u32,
    pub used: [bool; 2],
}

pub struct Linked {
    pub vertex: Rc<Shader>,
    pub fragment: Rc<Shader>,
    pub machines: [Machine; 2],
    pub uniforms: Vec<Uniform>,
    /// location → (uniform, element)
    places: Vec<(usize, u32)>,
    pub attributes: Vec<Attribute>,
    pub blocks: Vec<Joined>,
    /// What passes from corners to pixels: the register in the vertex shader, and how it arrives.
    pub from: Vec<u32>,
    pub passed: Vec<raster::Passed>,
    /// For transform feedback: name, type, count, register.
    pub captured: Vec<(String, Ty, u32, u32)>,
    pub capture_mode: u32,
    /// For each draw buffer: register, parts, kind.
    pub outs: Vec<Option<(u32, u32, Base)>>,
    serial: u32,
}

pub fn gl_type(t: &Ty) -> u32 {
    match t {
        Ty::Num(b, 1, r) => {
            let k = *r as u32;
            match (b, k) {
                (Base::F, 1) => 0x1406,
                (Base::F, _) => 0x8B50 + k - 2,
                (Base::I, 1) => 0x1404,
                (Base::I, _) => 0x8B53 + k - 2,
                (Base::B, 1) => 0x8B56,
                (Base::B, _) => 0x8B57 + k - 2,
                (Base::U, 1) => 0x1405,
                (Base::U, _) => 0x8DC6 + k - 2,
            }
        }
        Ty::Num(_, c, r) => match (c, r) {
            (2, 2) => 0x8B5A,
            (3, 3) => 0x8B5B,
            (4, 4) => 0x8B5C,
            (2, 3) => 0x8B65,
            (2, 4) => 0x8B66,
            (3, 2) => 0x8B67,
            (3, 4) => 0x8B68,
            (4, 2) => 0x8B69,
            _ => 0x8B6A,
        },
        Ty::Sampler(s) => match (s.dim, s.base, s.shadow) {
            (Dim::D2, Base::F, false) => 0x8B5E,
            (Dim::D3, Base::F, _) => 0x8B5F,
            (Dim::Cube, Base::F, false) => 0x8B60,
            (Dim::D2, Base::F, true) => 0x8B62,
            (Dim::Layers, Base::F, false) => 0x8DC1,
            (Dim::Layers, Base::F, true) => 0x8DC4,
            (Dim::Cube, Base::F, true) => 0x8DC5,
            (Dim::D2, Base::I, _) => 0x8DCA,
            (Dim::D3, Base::I, _) => 0x8DCB,
            (Dim::Cube, Base::I, _) => 0x8DCC,
            (Dim::Layers, Base::I, _) => 0x8DCF,
            (Dim::D2, _, _) => 0x8DD2,
            (Dim::D3, _, _) => 0x8DD3,
            (Dim::Cube, _, _) => 0x8DD4,
            (Dim::Layers, _, _) => 0x8DD7,
        },
        _ => 0,
    }
}

/// How a member lies in a block (std140): (alignment, size).
fn lies(t: &Ty, rows: bool) -> (u32, u32) {
    match t {
        Ty::Num(_, 1, r) => {
            let k = *r as u32;
            (if k == 3 { 16 } else { k * 4 }, k * 4)
        }
        Ty::Num(_, c, r) => (16, 16 * if rows { *r } else { *c } as u32),
        Ty::Array(t, k) => (16, stride(t, rows).saturating_mul(*k)),
        Ty::Struct(s) => {
            let end = s.members.iter().fold(0u32, |at, m| {
                let (a, size) = lies(&m.1, rows);
                at.next_multiple_of(a).saturating_add(size)
            });
            (16, end.next_multiple_of(16))
        }
        _ => (4, 4),
    }
}
fn stride(t: &Ty, rows: bool) -> u32 {
    lies(t, rows).1.next_multiple_of(16)
}

/// All the plain things in a uniform: (name, type, count, register, place in the block).
type Leaf = (String, Ty, u32, bool, u32, (u32, u32, u32));
fn leaves(name: &str, t: &Ty, reg: u32, at: u32, rows: bool, out: &mut Vec<Leaf>) {
    if out.len() > 8192 {
        return;
    }
    let columns = |t: &Ty| if matches!(t, Ty::Num(_, 2.., _)) { 16 } else { 0 };
    match t {
        Ty::Struct(s) => {
            let (mut reg, mut at) = (reg, at);
            for (m, t) in &s.members {
                let (a, size) = lies(t, rows);
                at = at.next_multiple_of(a);
                leaves(&format!("{name}.{m}"), t, reg, at, rows, out);
                reg += t.size();
                at += size;
            }
        }
        Ty::Array(e, k) => {
            let step = stride(e, rows);
            if matches!(**e, Ty::Struct(_)) {
                for i in 0..*k {
                    leaves(&format!("{name}[{i}]"), e, reg + i * e.size(), at + i * step, rows, out);
                }
            } else {
                out.push((format!("{name}[0]"), (**e).clone(), *k, true, reg, (at, step, columns(e))));
            }
        }
        t => out.push((name.to_string(), t.clone(), 1, false, reg, (at, 0, columns(t)))),
    }
}

impl Linked {
    pub fn captured_buffers(&self) -> usize {
        if self.captured.is_empty() { 0 } else if self.capture_mode == 0x8C8D { self.captured.len() } else { 1 }
    }
    /// Writes the numbers in the registers of both shaders.
    fn keep(&mut self, u: usize, element: u32, part: u32, bits: u32) {
        let Some(x) = self.uniforms.get(u) else { return };
        let size = x.ty.size();
        for (m, r) in self.machines.iter_mut().zip(x.regs) {
            if let Some(l) = r.and_then(|r| m.r.get_mut((r + element * size + part) as usize)) {
                *l = [bits; W];
            }
        }
    }
    fn kept(&self, u: usize, element: u32, part: u32) -> u32 {
        let Some(x) = self.uniforms.get(u) else { return 0 };
        let at = element * x.ty.size() + part;
        self.machines.iter().zip(x.regs).find_map(|(m, r)| m.r.get((r? + at) as usize).map(|l| l[0])).unwrap_or(0)
    }
    /// Reads a block from its buffer.
    pub fn fill_block(&mut self, b: usize, data: &[u8]) {
        for u in 0..self.uniforms.len() {
            let Some((of, at, step, column, rows)) = self.uniforms[u].block else { continue };
            if of != b {
                continue;
            }
            let Ty::Num(base, c, r) = self.uniforms[u].ty else { continue };
            for e in 0..self.uniforms[u].count {
                for k in 0..c as u32 * r as u32 {
                    let (i, j) = (k / r as u32, k % r as u32);
                    let o = (at + e * step + if rows { j * column + i * 4 } else { i * column + j * 4 }) as usize;
                    let v = data.get(o..o + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    self.keep(u, e, k, if base == Base::B { ((v != 0) as u32).wrapping_neg() } else { v });
                }
            }
        }
    }
    /// The samplers that are used: what they are and which units they look at.
    pub fn samplers(&self) -> impl Iterator<Item = (Samp, &[u32])> {
        self.uniforms.iter().filter_map(|u| match u.ty {
            Ty::Sampler(s) => Some((s, &u.units[..])),
            _ => None,
        })
    }
}

fn link(v: Rc<Shader>, f: Rc<Shader>, p: &Program, v2: bool, serial: u32) -> Result<Linked, String> {
    if v.version != f.version {
        return Err("The versions of the two shaders are not the same.".into());
    }
    let bank = |s: &Shader| {
        let mut m = Machine::default();
        m.r.resize(s.program.regs as usize, [0; W]);
        for (i, b) in s.consts.1.iter().enumerate() {
            if let Some(l) = m.r.get_mut(s.consts.0 as usize + i) {
                *l = [*b; W];
            }
        }
        m
    };
    let mut l = Linked {
        machines: [bank(&v), bank(&f)],
        uniforms: Vec::new(),
        places: Vec::new(),
        attributes: Vec::new(),
        blocks: Vec::new(),
        from: Vec::new(),
        passed: Vec::new(),
        captured: Vec::new(),
        capture_mode: p.capture.1,
        outs: alloc::vec![None; BUFFERS],
        serial,
        vertex: v.clone(),
        fragment: f.clone(),
    };
    // Uniforms.
    for (side, s) in [&v, &f].into_iter().enumerate() {
        let mut amount = 0;
        for g in s.globals.iter().filter(|g| g.kind == Kind::Uniform) {
            if let Some(o) = [&v, &f][1 - side].globals.iter().find(|o| o.name == g.name && o.kind == Kind::Uniform)
                && o.ty != g.ty
            {
                return Err(format!("Types of uniform '{}' differ between VERTEX and FRAGMENT shaders.", g.name));
            }
            if !g.used {
                continue;
            }
            let mut out = Vec::new();
            leaves(&g.name, &g.ty, g.reg, 0, false, &mut out);
            for (name, ty, count, array, reg, _) in out {
                amount += count * if matches!(ty, Ty::Sampler(_)) { 0 } else { (ty.size()).div_ceil(4).max(if let Ty::Num(_, c, _) = ty { c as u32 } else { 1 }) };
                match l.uniforms.iter_mut().find(|u| u.name == name) {
                    Some(u) => u.regs[side] = Some(reg),
                    None => {
                        let units = if matches!(ty, Ty::Sampler(_)) { alloc::vec![0; count as usize] } else { Vec::new() };
                        let mut regs = [None; 2];
                        regs[side] = Some(reg);
                        l.uniforms.push(Uniform { name, ty, count, array, regs, block: None, units, first: 0 });
                    }
                }
            }
        }
        if amount > UNIFORMS as u32 {
            return Err(format!("{} shader uniforms count exceeds MAX_{}_UNIFORM_VECTORS ({UNIFORMS})", ["VERTEX", "FRAGMENT"][side], ["VERTEX", "FRAGMENT"][side]));
        }
    }
    for i in 0..l.uniforms.len() {
        l.uniforms[i].first = l.places.len() as u32;
        for e in 0..l.uniforms[i].count {
            l.places.push((i, e));
        }
    }
    let units: usize = l.uniforms.iter().map(|u| u.units.len()).sum();
    if units > UNITS {
        return Err("Too many samplers.".into());
    }
    // Uniform blocks.
    let used_block = |b: &&Block| b.used || b.instance.is_some();
    for (side, s) in [&v, &f].into_iter().enumerate() {
        for b in s.blocks.iter().filter(used_block) {
            if let Some(o) = [&v, &f][1 - side].blocks.iter().find(|o| o.name == b.name)
                && (o.ty != b.ty || o.array != b.array || o.row_major != b.row_major)
            {
                return Err(format!("Interface blocks '{}' differ between VERTEX and FRAGMENT shaders.", b.name));
            }
            let Ty::Struct(st) = &b.ty else { continue };
            for k in 0..b.array.unwrap_or(1) {
                let name = if b.array.is_some() { format!("{}[{k}]", b.name) } else { b.name.to_string() };
                let mut out: Vec<(Leaf, bool)> = Vec::new();
                let (mut reg, mut at) = (b.reg + k * b.ty.size(), 0u32);
                for (i, (m, t)) in st.members.iter().enumerate() {
                    let rows = b.row_major.get(i).copied().unwrap_or(false);
                    let (a, size) = lies(t, rows);
                    at = at.next_multiple_of(a);
                    let full = if b.instance.is_some() { format!("{}.{m}", b.name) } else { m.to_string() };
                    let mut o = Vec::new();
                    leaves(&full, t, reg, at, rows, &mut o);
                    out.extend(o.into_iter().map(|x| (x, rows)));
                    reg += t.size();
                    at += size;
                }
                let which = match l.blocks.iter().position(|x| x.name == name) {
                    Some(i) => i,
                    None => {
                        l.blocks.push(Joined { name, size: at.next_multiple_of(16), binding: 0, used: [false; 2] });
                        l.blocks.len() - 1
                    }
                };
                l.blocks[which].used[side] = true;
                for ((name, ty, count, array, reg, (at, step, column)), rows) in out {
                    let there = l.uniforms.iter_mut().find(|u| u.block.is_some_and(|b| b.0 == which) && u.name == name);
                    if let Some(u) = there {
                        u.regs[side] = Some(reg);
                        continue;
                    }
                    let mut regs = [None; 2];
                    regs[side] = Some(reg);
                    let rows = rows && matches!(ty, Ty::Num(_, 2.., _));
                    l.uniforms.push(Uniform { name, ty, count, array, regs, block: Some((which, at, step, column, rows)), units: Vec::new(), first: 0 });
                }
            }
        }
    }
    if l.blocks.len() > BLOCKS {
        return Err("Too many uniform blocks.".into());
    }
    // Attributes: first those with a place of their own.
    let wide = |t: &Ty| if let Ty::Num(_, c, _) = t { *c as u32 } else { 1 };
    let mut taken = 0u32;
    let mut later = Vec::new();
    for g in v.globals.iter().filter(|g| g.kind == Kind::In && g.used) {
        match g.location.or_else(|| p.asked.get(&*g.name).copied()) {
            Some(at) => {
                let mask = ((1u32 << wide(&g.ty)) - 1) << at.min(31);
                if at + wide(&g.ty) > ATTRIBS as u32 {
                    return Err(format!("Attribute '{}' does not fit at location {at}.", g.name));
                }
                if taken & mask != 0 && v2 && v.version == 300 {
                    return Err(format!("Attribute '{}' aliases another attribute at location {at}.", g.name));
                }
                taken |= mask;
                l.attributes.push(Attribute { name: g.name.to_string(), ty: g.ty.clone(), location: at, reg: g.reg });
            }
            None => later.push(g),
        }
    }
    for g in later {
        let k = wide(&g.ty);
        let Some(at) = (0..=ATTRIBS as u32 - k).find(|a| taken & (((1 << k) - 1) << a) == 0) else { return Err("Too many attributes.".into()) };
        taken |= ((1 << k) - 1) << at;
        l.attributes.push(Attribute { name: g.name.to_string(), ty: g.ty.clone(), location: at, reg: g.reg });
    }
    // What the pixels need from the corners.
    let mut count = 0;
    for g in f.globals.iter().filter(|g| g.kind == Kind::In) {
        let Some(o) = v.globals.iter().find(|o| o.name == g.name && o.kind == Kind::Out) else {
            if !g.used {
                continue;
            }
            return Err(format!("FRAGMENT varying {} does not match any VERTEX varying", g.name));
        };
        if o.ty != g.ty || (o.flat != g.flat && v.version == 300) {
            return Err(format!("Types of varying '{}' differ between VERTEX and FRAGMENT shaders.", g.name));
        }
        if !g.used {
            continue;
        }
        count += rows_of(&g.ty);
        for i in 0..g.ty.size() {
            l.from.push(o.reg + i);
            l.passed.push(raster::Passed { to: g.reg + i, flat: g.flat });
        }
    }
    if count > VARYINGS as u32 || l.from.len() > 4 * VARYINGS as usize {
        return Err("Varyings over maximum register limit".into());
    }
    // Transform feedback.
    let mut parts = 0;
    for name in &p.capture.0 {
        let (base, element) = match name.split_once('[') {
            Some((b, e)) => (b, e.strip_suffix(']').and_then(|e| e.parse::<u32>().ok())),
            None => (&**name, None),
        };
        let g: Option<&Global> = v.globals.iter().find(|g| &*g.name == base && (g.kind == Kind::Out || base.starts_with("gl_Po")));
        let Some(g) = g else { return Err(format!("Transform feedback varying {name} does not exist in the vertex shader.")) };
        if l.captured.iter().any(|c| c.0 == *name) {
            return Err(format!("Transform feedback varying {name} is there twice."));
        }
        let (ty, count, reg) = match (&g.ty, element) {
            (Ty::Array(t, _), Some(e)) => ((**t).clone(), 1, g.reg + e * t.size()),
            (Ty::Array(t, n), None) => ((**t).clone(), *n, g.reg),
            (t, None) if !matches!(t, Ty::Struct(_)) => (t.clone(), 1, g.reg),
            _ => return Err(format!("Transform feedback varying {name} cannot be captured.")),
        };
        let size = ty.size() * count;
        parts += size;
        if p.capture.1 == 0x8C8D && size > 4 || parts > 128 {
            return Err("Transform feedback varyings exceed the limits.".into());
        }
        l.captured.push((name.clone(), ty, count, reg));
    }
    if p.capture.1 == 0x8C8D && l.captured.len() > CAPTURES {
        return Err("Too many transform feedback varyings.".into());
    }
    // Where the colours come out.
    if f.version == 300 {
        let mut outs: Vec<&Global> = f.globals.iter().filter(|g| g.kind == Kind::Out).collect();
        if outs.len() > 1 && outs.iter().any(|g| g.location.is_none()) {
            return Err("Every output of the fragment shader needs a location when there are several.".into());
        }
        outs.sort_by_key(|g| g.location);
        for g in outs {
            let (t, k) = if let Ty::Array(t, k) = &g.ty { ((**t).clone(), *k) } else { (g.ty.clone(), 1) };
            let Ty::Num(b, _, r) = t else { continue };
            for i in 0..k {
                let at = (g.location.unwrap_or(0) + i) as usize;
                match l.outs.get_mut(at) {
                    Some(o @ None) => *o = Some((g.reg + i * r as u32, r as u32, b)),
                    _ => return Err(format!("Output '{}' has a location that is taken or too large.", g.name)),
                }
            }
        }
    } else if f.uses_data {
        if f.uses_color {
            return Err("gl_FragColor and gl_FragData are both used.".into());
        }
        for (i, o) in l.outs.iter_mut().enumerate() {
            *o = Some((f.own.frag_data + 4 * i as u32, 4, Base::F));
        }
    } else {
        // gl_FragColor goes everywhere.
        l.outs.fill(Some((f.own.frag_color, 4, Base::F)));
    }
    Ok(l)
}

fn rows_of(t: &Ty) -> u32 {
    match t {
        Ty::Num(_, c, _) => *c as u32,
        Ty::Array(t, n) => rows_of(t) * n,
        Ty::Struct(s) => s.members.iter().map(|m| rows_of(&m.1)).sum(),
        _ => 1,
    }
}

impl Gl {
    pub(super) fn program_call(&mut self, op: Op, a: &[V]) -> Result<V, u32> {
        let u = |k: usize| num(a, k) as u32;
        let v2 = self.v2;
        if op == Op::uniform {
            return self.set_uniform(a);
        }
        if op == Op::useProgram {
            if u(0) != 0 && self.programs.get(&u(0)).ok_or(BAD_VALUE)?.linked.is_none() {
                return Err(BAD_OPERATION);
            }
            if self.feedbacks.get(&self.feedback).is_some_and(|f| f.active && !f.paused) {
                return Err(BAD_OPERATION);
            }
            let old = core::mem::replace(&mut self.program, u(0));
            self.forget_program(old);
            return Ok(V::Undefined);
        }
        if op == Op::linkProgram {
            if self.feedbacks.values().any(|f| f.active && f.program == u(0)) {
                return Err(BAD_OPERATION);
            }
            let p = self.programs.get(&u(0)).ok_or(BAD_VALUE)?;
            let get = |k: usize| self.shaders.get(&p.shaders[k]).and_then(|s| s.compiled.clone());
            let r = match (get(0), get(1)) {
                (Some(v), Some(f)) => link(v, f, p, v2, p.serial + 1),
                (None, _) => Err("No compiled vertex shader when at least one graphics shader is attached.".into()),
                _ => Err("No compiled fragment shader when at least one graphics shader is attached.".into()),
            };
            let p = self.programs.get_mut(&u(0)).ok_or(BAD_VALUE)?;
            p.serial += 1;
            p.tried = true;
            p.valid = false;
            (p.linked, p.log) = match r {
                Ok(l) => (Some(l), String::new()),
                Err(e) => (None, e),
            };
            return Ok(V::Undefined);
        }
        let p = self.programs.get_mut(&u(0)).ok_or(BAD_VALUE)?;
        match op {
            Op::validateProgram => p.valid = p.linked.is_some(),
            Op::getProgramInfoLog => return Ok(V::String(p.log.clone())),
            Op::getAttachedShaders => return Ok(list(p.shaders.into_iter().filter(|s| *s != 0))),
            Op::transformFeedbackVaryings => {
                if !matches!(u(1), 0x8C8C | 0x8C8D) {
                    return Err(BAD_ENUM);
                }
                if u(1) == 0x8C8D && a.len() - 2 > CAPTURES {
                    return Err(BAD_VALUE);
                }
                p.capture = ((2..a.len()).map(|i| text(a, i).to_string()).collect(), u(1));
            }
            Op::getProgramParameter => {
                let l = p.linked.as_ref();
                return Ok(match u(1) {
                    0x8B80 => V::Bool(p.deleted),
                    0x8B82 => V::Bool(l.is_some()),
                    0x8B83 => V::Bool(p.valid),
                    0x8B85 => n(p.shaders.iter().filter(|s| **s != 0).count() as u32),
                    0x8B89 => n(l.map_or(0, |l| l.attributes.len() + [l.vertex.own_used("gl_VertexID"), l.vertex.own_used("gl_InstanceID")].iter().filter(|x| **x).count()) as u32),
                    0x8B86 => n(l.map_or(0, |l| l.uniforms.len()) as u32),
                    0x8C83 if v2 => n(l.map_or(0, |l| l.captured.len()) as u32),
                    0x8C7F if v2 => n(p.capture.1.max(0x8C8C)),
                    0x8A36 if v2 => n(l.map_or(0, |l| l.blocks.len()) as u32),
                    _ => return Err(BAD_ENUM),
                });
            }
            _ => {
                let Some(l) = &mut p.linked else {
                    return match op {
                        Op::getActiveAttrib | Op::getActiveUniform | Op::getTransformFeedbackVarying => Err(BAD_VALUE),
                        _ => Err(BAD_OPERATION),
                    };
                };
                return l.question(op, a);
            }
        }
        Ok(V::Undefined)
    }

    /// (program, serial, location, kind: 0 float, 1 int, 2 uint, columns, rows, transpose, bits of the numbers)
    fn set_uniform(&mut self, a: &[V]) -> Result<V, u32> {
        let u = |k: usize| num(a, k) as u32;
        if u(0) != self.program {
            return Err(BAD_OPERATION);
        }
        let l = self.programs.get_mut(&u(0)).and_then(|p| p.linked.as_mut()).filter(|l| l.serial == u(1)).ok_or(BAD_OPERATION)?;
        let (at, element) = *l.places.get(u(2) as usize).ok_or(BAD_OPERATION)?;
        let (kind, c, r, transpose) = (u(3), u(4), u(5), num(a, 6) != 0.0);
        let Some(bytes) = super::data(a, 7) else { return Err(BAD_VALUE) };
        let size = (c * r) as usize;
        if bytes.is_empty() || bytes.len() / 4 % size != 0 {
            return Err(BAD_VALUE);
        }
        if transpose && !self.v2 {
            return Err(BAD_VALUE);
        }
        let count = bytes.len() / 4 / size;
        let x = &l.uniforms[at];
        if count > 1 && !x.array {
            return Err(BAD_OPERATION);
        }
        let fits = match &x.ty {
            Ty::Num(b, c1, r1) => {
                (*c1 as u32, *r1 as u32) == (c, r)
                    && match b {
                        Base::F => kind == 0,
                        Base::I => kind == 1,
                        Base::U => kind == 2,
                        Base::B => true,
                    }
            }
            Ty::Sampler(_) => kind == 1 && size == 1,
            _ => false,
        };
        if !fits {
            return Err(BAD_OPERATION);
        }
        let truth = matches!(x.ty, Ty::Num(Base::B, ..));
        let sampler = matches!(x.ty, Ty::Sampler(_));
        let most = (x.count - element) as usize;
        let value = |i: usize| bytes.get(4 * i..4 * i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if sampler && (0..count.min(most)).any(|i| value(i) as usize >= UNITS) {
            return Err(BAD_VALUE);
        }
        for e in 0..count.min(most) {
            for k in 0..size {
                let from = if transpose { (k % r as usize) * c as usize + k / r as usize } else { k };
                let v = value(e * size + from);
                let v = if truth { (if kind == 0 { f32::from_bits(v) != 0.0 } else { v != 0 } as u32).wrapping_neg() } else { v };
                l.keep(at, element + e as u32, k as u32, v);
                if sampler && let Some(s) = l.uniforms[at].units.get_mut(element as usize + e) {
                    *s = v;
                }
            }
        }
        Ok(V::Undefined)
    }
}

impl Shader {
    fn own_used(&self, name: &str) -> bool {
        self.globals.iter().any(|g| &*g.name == name && g.used)
    }
}

impl Linked {
    fn question(&mut self, op: Op, a: &[V]) -> Result<V, u32> {
        let u = |k: usize| num(a, k) as u32;
        let info = |name: &str, t: &Ty, count: u32| V::List(alloc::vec![V::String(name.into()), n(gl_type(t)), n(count)]);
        Ok(match op {
            Op::getActiveAttrib => {
                let i = u(1) as usize;
                if let Some(x) = self.attributes.get(i) {
                    return Ok(info(&x.name, &x.ty, 1));
                }
                let own: Vec<&str> = ["gl_VertexID", "gl_InstanceID"].into_iter().filter(|x| self.vertex.own_used(x)).collect();
                let name = own.get(i - self.attributes.len()).ok_or(BAD_VALUE)?;
                info(name, &Ty::Num(Base::I, 1, 1), 1)
            }
            Op::getActiveUniform => {
                let x = self.uniforms.get(u(1) as usize).ok_or(BAD_VALUE)?;
                info(&x.name, &x.ty, x.count)
            }
            Op::getTransformFeedbackVarying => {
                let x = self.captured.get(u(1) as usize).ok_or(BAD_VALUE)?;
                info(&x.0, &x.1, x.2)
            }
            Op::getAttribLocation => n(self.attributes.iter().find(|x| x.name == text(a, 1)).map_or(-1.0, |x| x.location as f64)),
            Op::getFragDataLocation => {
                let t = text(a, 1);
                let (base, k) = match t.split_once('[') {
                    Some((b, k)) => (b, k.trim_end_matches(']').parse::<u32>().unwrap_or(0)),
                    None => (t, 0),
                };
                n(self.fragment.globals.iter().find(|g| g.kind == Kind::Out && &*g.name == base).map_or(-1.0, |g| (g.location.unwrap_or(0) + k) as f64))
            }
            Op::getUniformLocation => {
                let t = text(a, 1);
                // "x", "x[0]" and "x[3]" are all the same array.
                let (base, k) = match t.strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
                    Some((b, k)) => (b, k.parse::<u32>().ok().filter(|_| !k.starts_with('+')).map(|k| (k, true))),
                    None => (t, Some((0, false))),
                };
                let Some((k, indexed)) = k else { return Ok(V::Null) };
                let x = self.uniforms.iter().find(|x| {
                    x.block.is_none() && if x.array { x.name.strip_suffix("[0]") == Some(base) && k < x.count } else { !indexed && x.name == t }
                });
                match x {
                    Some(x) => list([self.serial, x.first + k]),
                    None => V::Null,
                }
            }
            Op::getUniform => {
                // (program, serial, location)
                let (at, e) = *self.places.get(u(2) as usize).filter(|_| u(1) == self.serial).ok_or(BAD_OPERATION)?;
                let x = &self.uniforms[at];
                let mut out = alloc::vec![n(gl_type(&x.ty))];
                for k in 0..x.ty.size() {
                    let v = self.kept(at, e, k);
                    out.push(match x.ty {
                        Ty::Num(Base::F, ..) => n(f32::from_bits(v)),
                        Ty::Num(Base::B, ..) => V::Bool(v != 0),
                        Ty::Num(Base::U, ..) => n(v),
                        _ => n(v as i32),
                    });
                }
                V::List(out)
            }
            Op::getUniformIndices => list((1..a.len()).map(|i| {
                let t = text(a, i);
                self.uniforms.iter().position(|x| x.name == t || (x.array && x.name.strip_suffix("[0]") == Some(t))).map_or(u32::MAX, |i| i as u32)
            })),
            // (program, what, indices …)
            Op::getActiveUniforms => {
                let mut out = Vec::new();
                if (2..a.len()).any(|i| u(i) as usize >= self.uniforms.len()) {
                    return Err(BAD_VALUE);
                }
                for i in 2..a.len() {
                    let x = &self.uniforms[u(i) as usize];
                    let b = x.block;
                    out.push(match u(1) {
                        0x8A37 => n(gl_type(&x.ty)),
                        0x8A38 => n(x.count),
                        0x8A3A => n(b.map_or(-1.0, |b| b.0 as f64)),
                        0x8A3B => n(b.map_or(-1.0, |b| b.1 as f64)),
                        0x8A3C => n(b.map_or(-1.0, |b| b.2 as f64)),
                        0x8A3D => n(b.map_or(-1.0, |b| b.3 as f64)),
                        0x8A3E => V::Bool(b.is_some_and(|b| b.4)),
                        _ => return Err(BAD_ENUM),
                    });
                }
                V::List(out)
            }
            Op::getUniformBlockIndex => n(self.blocks.iter().position(|b| b.name == text(a, 1) || b.name.strip_suffix("[0]") == Some(text(a, 1))).map_or(u32::MAX, |i| i as u32)),
            Op::getActiveUniformBlockName => V::String(self.blocks.get(u(1) as usize).ok_or(BAD_VALUE)?.name.clone()),
            Op::getActiveUniformBlockParameter => {
                let k = u(1) as usize;
                let b = self.blocks.get(k).ok_or(BAD_VALUE)?;
                let members = || self.uniforms.iter().enumerate().filter(move |(_, x)| x.block.is_some_and(|b| b.0 == k)).map(|(i, _)| i as u32);
                match u(2) {
                    0x8A3F => n(b.binding),
                    0x8A40 => n(b.size),
                    0x8A42 => n(members().count() as u32),
                    0x8A43 => list(members()),
                    0x8A44 => V::Bool(b.used[0]),
                    0x8A46 => V::Bool(b.used[1]),
                    _ => return Err(BAD_ENUM),
                }
            }
            Op::uniformBlockBinding => {
                if u(2) as usize >= BLOCKS {
                    return Err(BAD_VALUE);
                }
                self.blocks.get_mut(u(1) as usize).ok_or(BAD_VALUE)?.binding = u(2);
                V::Undefined
            }
            _ => V::Undefined,
        })
    }
}
