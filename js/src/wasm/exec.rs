//! Runs the code made by `code`: one loop, our own frames, no recursion of the host between functions of modules.
//!
//! All values are 64 bits: numbers by their bits, references as below. While an instance runs, its data and its first
//! memory are taken out of their objects (`Run::enter`) and put back before anything else can look at them.

use super::code::{Code, Ins, Op};
use super::module::{Items, Module, Step, TableType, GlobalType};
use super::types::*;
use super::W;
use super::simd::{self, Kind as V};
use crate::math::FloatExt;
use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

// ---------------------------------------------------------------------- references as 64 bits

const TAG: u32 = 56;
/// Function `i` of instance `o`; an object; a value kept in `Store::values`; a number of 31 bits; undefined, false, true.
const FUNC: u64 = 1;
const OBJ: u64 = 2;
const VALUE: u64 = 3;
const I31: u64 = 4;
const SMALL: u64 = 5;
pub const UNDEFINED: u64 = SMALL << TAG;

pub fn func_ref(inst: ObjId, i: u32) -> u64 {
    FUNC << TAG | (inst.0 as u64) << 24 | i as u64
}

pub fn func_parts(r: u64) -> Option<(ObjId, u32)> {
    (r >> TAG == FUNC).then_some((ObjId((r >> 24) as u32), (r & 0xff_ffff) as u32))
}

pub fn i31_ref(v: u32) -> u64 {
    I31 << TAG | (v & 0x7fff_ffff) as u64
}

pub fn is_func(r: u64) -> bool {
    r >> TAG == FUNC
}

/// The object a reference leads to (for the garbage collector).
pub fn ref_object(r: u64) -> Option<ObjId> {
    match r >> TAG {
        FUNC => func_parts(r).map(|p| p.0),
        OBJ => Some(ObjId(r as u32)),
        _ => None,
    }
}

/// Any value of JavaScript as a reference; null is 0.
pub fn to_ref(vm: &mut Vm, v: &Value) -> u64 {
    match v {
        Value::Null => 0,
        Value::Undefined | Value::Empty => UNDEFINED,
        Value::Bool(b) => UNDEFINED + 1 + *b as u64,
        Value::Obj(o) => match super::func_of(vm, *o) {
            Some(f) => f,
            None => OBJ << TAG | o.0 as u64,
        },
        v => {
            vm.wasm.values.push(v.clone());
            VALUE << TAG | (vm.wasm.values.len() - 1) as u64
        }
    }
}

// ---------------------------------------------------------------------- what an instance has

/// An imported function: one of another instance, or a function of JavaScript.
pub enum Import {
    Func(u64),
    Host(Value),
}

pub struct Inst {
    pub module: Rc<Module>,
    pub imports: Vec<Import>,
    pub memories: Vec<ObjId>,
    pub tables: Vec<ObjId>,
    pub tags: Vec<ObjId>,
    /// Its globals: by value, or in an object when they are seen from outside.
    pub globals: Vec<u128>,
    pub open: Vec<ObjId>,
    pub elems: Vec<Vec<u64>>,
    pub datas: Vec<Rc<[u8]>>,
    /// The function objects already made for its functions.
    pub made: BTreeMap<u32, ObjId>,
}

pub struct Memory {
    /// The ArrayBuffer with the bytes.
    pub buf: ObjId,
    pub max: Option<u64>,
    pub is64: bool,
}

pub struct Table {
    pub items: Vec<u64>,
    pub ty: TableType,
}

pub struct Global {
    /// 64 bits, or the 128 of a vector.
    pub v: u128,
    pub ty: GlobalType,
}

/// What the engine keeps for all modules.
#[derive(Default)]
pub struct Store {
    pub types: Types,
    stack: Vec<u64>,
    /// How much of the stack is in use while a function of JavaScript is called.
    used: usize,
    depth: usize,
    values: Vec<Value>,
    /// The instances with a function at work.
    active: Vec<ObjId>,
}

impl Store {
    /// A reference to a value kept here.
    fn keep(&mut self, v: Value) -> u64 {
        self.values.push(v);
        VALUE << TAG | (self.values.len() - 1) as u64
    }

    /// What the functions at work hold: their instances, and every reference on the stack. (The slots do not say which
    /// of them are references: a number that looks like one only keeps an object a little longer.)
    pub fn roots(&self, out: &mut Vec<Value>) {
        out.extend(self.active.iter().copied().map(Value::Obj));
        out.extend(self.stack.iter().take(self.used).filter_map(|r| ref_object(*r)).map(Value::Obj));
    }

    pub fn value(&self, r: u64) -> Value {
        match r >> TAG {
            OBJ => Value::Obj(ObjId(r as u32)),
            VALUE => self.values.get((r & 0xffff_ffff) as usize).cloned().unwrap_or(Value::Undefined),
            I31 => Value::Num((((r as u32) << 1) as i32 >> 1) as f64),
            SMALL if r == UNDEFINED => Value::Undefined,
            SMALL => Value::Bool(r & 3 == 2),
            _ => Value::Null,
        }
    }
}

/// The longest a memory may be here, in pages, and a table, in elements.
pub fn most_pages(vm: &Vm) -> u64 {
    (vm.limits.max_memory_bytes / 2 / 65536) as u64
}
pub const MOST_ITEMS: u64 = 10_000_000;
const MOST_FRAMES: usize = 20_000;
const MOST_STACK: usize = 4 << 20;

pub fn memory_of(vm: &Vm, o: ObjId) -> Option<&Memory> {
    match &vm.obj(o).kind {
        Kind::Wasm(w) => match &**w {
            W::Memory(m) => Some(m),
            _ => None,
        },
        _ => None,
    }
}

pub fn table_of(vm: &Vm, o: ObjId) -> Option<&Table> {
    match &vm.obj(o).kind {
        Kind::Wasm(w) => match &**w {
            W::Table(t) => Some(t),
            _ => None,
        },
        _ => None,
    }
}

pub fn table_mut(vm: &mut Vm, o: ObjId) -> Option<&mut Table> {
    match &mut vm.obj_mut(o)?.kind {
        Kind::Wasm(w) => match &mut **w {
            W::Table(t) => Some(t),
            _ => None,
        },
        _ => None,
    }
}

pub fn global_of(vm: &Vm, o: ObjId) -> Option<&Global> {
    match &vm.obj(o).kind {
        Kind::Wasm(w) => match &**w {
            W::Global(t) => Some(t),
            _ => None,
        },
        _ => None,
    }
}

pub fn global_mut(vm: &mut Vm, o: ObjId) -> Option<&mut Global> {
    match &mut vm.obj_mut(o)?.kind {
        Kind::Wasm(w) => match &mut **w {
            W::Global(t) => Some(t),
            _ => None,
        },
        _ => None,
    }
}

pub fn inst_of(vm: &Vm, o: ObjId) -> Option<&Inst> {
    match &vm.obj(o).kind {
        Kind::Wasm(w) => match &**w {
            W::Instance(i) => i.as_deref(),
            _ => None,
        },
        _ => None,
    }
}

pub fn inst_mut(vm: &mut Vm, o: ObjId) -> Option<&mut Inst> {
    match &mut vm.obj_mut(o)?.kind {
        Kind::Wasm(w) => match &mut **w {
            W::Instance(i) => i.as_deref_mut(),
            _ => None,
        },
        _ => None,
    }
}

/// The number (`Types`) of the type of a function.
pub fn type_of(vm: &Vm, f: u64) -> Option<u32> {
    let (o, i) = func_parts(f)?;
    inst_of(vm, o)?.module.funcs.get(i as usize).copied()
}

/// The length of a memory in bytes.
fn bytes_len(vm: &Vm, o: ObjId) -> usize {
    memory_of(vm, o).and_then(|m| crate::typed::buf_ref(vm, m.buf)).map_or(0, |b| b.len())
}

pub fn pages(vm: &Vm, o: ObjId) -> u64 {
    bytes_len(vm, o) as u64 / 65536
}

/// memory.grow: the old size in pages, or nothing if it cannot grow so much.
pub fn grow_memory(vm: &mut Vm, o: ObjId, by: u64) -> Option<u64> {
    let m = memory_of(vm, o)?;
    let (buf, max) = (m.buf, m.max);
    let old = pages(vm, o);
    let new = old.checked_add(by)?;
    if new > max.unwrap_or(65536).min(most_pages(vm)) {
        return None;
    }
    let b = crate::typed::buf_mut(vm, buf)?;
    if b.max.is_some() {
        // A resizable buffer follows its memory.
        b.data.resize(new as usize * 65536, 0);
        return Some(old);
    }
    let mut data = core::mem::take(&mut b.data);
    b.detached = true;
    b.locked = false;
    data.resize(new as usize * 65536, 0);
    let buf = crate::typed::bytes_object(vm, data);
    lock(vm, buf);
    set_buffer(vm, o, buf);
    Some(old)
}

/// Marks a buffer as the bytes of a memory: scripts cannot take them away.
pub fn lock(vm: &mut Vm, buf: ObjId) {
    if let Some(b) = crate::typed::buf_mut(vm, buf) {
        b.locked = true;
    }
}

pub fn set_buffer(vm: &mut Vm, o: ObjId, buf: ObjId) {
    if let Some(Object { kind: Kind::Wasm(w), .. }) = vm.obj_mut(o) {
        if let W::Memory(m) = &mut **w {
            m.buf = buf;
        }
    }
}

pub fn trap<T>(vm: &mut Vm, msg: &str) -> Res<T> {
    vm.throw("RuntimeError", msg)
}

// ---------------------------------------------------------------------- numbers

fn quiet32(x: u32) -> u32 {
    x | 0x40_0000
}
fn quiet64(x: u64) -> u64 {
    x | 0x8_0000_0000_0000
}

pub fn nearest(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 4_503_599_627_370_496.0 {
        return x;
    }
    let t = x as i64;
    let d = (x - t as f64).abs();
    let t = if d > 0.5 || d == 0.5 && t & 1 == 1 { if x < 0.0 { t - 1 } else { t + 1 } } else { t };
    (t as f64).copysign(x)
}

/// Rounding without a change of the bits of a NaN (other than to a quiet one).
pub fn round64(b: u64, f: fn(f64) -> f64) -> u64 {
    let x = f64::from_bits(b);
    if x.is_nan() { quiet64(b) } else { f(x).copysign(x).to_bits() }
}
pub fn round32(b: u32, f: fn(f64) -> f64) -> u32 {
    let x = f32::from_bits(b);
    if x.is_nan() { quiet32(b) } else { (f(x as f64) as f32).copysign(x).to_bits() }
}

macro_rules! min_max {
    ($name:ident, $f:ty, $lt:tt, $bits:tt) => {
        pub fn $name(a: $f, b: $f) -> $f {
            if a.is_nan() || b.is_nan() {
                return a + b;
            }
            if a == b {
                return <$f>::from_bits(a.to_bits() $bits b.to_bits());
            }
            if a $lt b { a } else { b }
        }
    };
}
min_max!(min32, f32, <, |);
min_max!(max32, f32, >, &);
min_max!(min64, f64, <, |);
min_max!(max64, f64, >, &);

/// The whole part of `x`, if it lies between the bounds.
fn whole(x: f64, above: f64, below: f64) -> Result<f64, &'static str> {
    if x.is_nan() {
        return Err("invalid conversion to integer");
    }
    let t = FloatExt::trunc(x);
    if t > above && t < below { Ok(t) } else { Err("integer overflow") }
}

const P31: f64 = 2_147_483_648.0;
const P32: f64 = 4_294_967_296.0;
const P63: f64 = 9_223_372_036_854_775_808.0;
const P64: f64 = 18_446_744_073_709_551_616.0;
/// The first number under -2^63.
const UNDER: f64 = -9_223_372_036_854_777_856.0;

// ---------------------------------------------------------------------- running

struct Cur {
    id: ObjId,
    inst: Box<Inst>,
    /// The bytes of its first memory, and where they go back.
    mem: Vec<u8>,
    buf: Option<ObjId>,
}

struct Frame {
    inst: ObjId,
    code: Rc<Code>,
    pc: usize,
    fp: usize,
    /// Where its own results go.
    back: usize,
}

struct Run {
    stack: Vec<u64>,
    cur: Option<Cur>,
}

/// Why the inner loop stopped.
enum Next {
    Call(u32, u32),
    Ref(u32, u64, u32),
    TailCall(u32, u32),
    TailRef(u32, u64, u32),
    Return(u32, u32),
    Other(Ins),
    OnMemory(u32),
    Tired,
    /// An exception: the instruction.
    Throw(Ins),
    Trap(&'static str),
}

/// How many branches are taken between two looks at the limits of the engine.
const BREATH: u32 = 1 << 14;

impl Run {
    fn enter(&mut self, vm: &mut Vm, id: ObjId) -> bool {
        let inst = match vm.obj_mut(id).map(|o| &mut o.kind) {
            Some(Kind::Wasm(w)) => match &mut **w {
                W::Instance(i) => i.take(),
                _ => None,
            },
            _ => None,
        };
        let Some(inst) = inst else { return false };
        let buf = inst.memories.first().and_then(|m| memory_of(vm, *m)).map(|m| m.buf);
        let mem = buf.and_then(|b| crate::typed::buf_mut(vm, b)).map(|b| core::mem::take(&mut b.data)).unwrap_or_default();
        self.cur = Some(Cur { id, inst, mem, buf });
        true
    }

    fn leave(&mut self, vm: &mut Vm) {
        let Some(c) = self.cur.take() else { return };
        if let Some(b) = c.buf.and_then(|b| crate::typed::buf_mut(vm, b)) {
            b.data = c.mem;
        }
        if let Some(Object { kind: Kind::Wasm(w), .. }) = vm.obj_mut(c.id) {
            if let W::Instance(i) = &mut **w {
                *i = Some(c.inst);
            }
        }
    }

    fn room(&mut self, vm: &mut Vm, to: usize) -> Res<()> {
        if to > self.stack.len() {
            if to > MOST_STACK {
                return vm.throw("RangeError", "Maximum call stack size exceeded");
            }
            self.stack.resize((to * 2).clamp(1024, MOST_STACK), 0);
        }
        Ok(())
    }
}

/// Calls a function of a module with its arguments as bits; gives its results.
pub fn invoke(vm: &mut Vm, f: u64, args: &[u64]) -> Res<Vec<u64>> {
    let Some((id, i)) = func_parts(f) else { return trap(vm, "null function") };
    let Some(ft) = type_of(vm, f).and_then(|t| vm.wasm.types.func_type(t)).cloned() else { return trap(vm, "null function") };
    if vm.native_depth > 400 {
        return vm.throw("RangeError", "Maximum call stack size exceeded");
    }
    let mut run = Run { stack: core::mem::take(&mut vm.wasm.stack), cur: None };
    let active = vm.wasm.active.len();
    vm.wasm.active.push(id);
    let base = vm.wasm.used;
    let n = args.len().max(ft.results.len());
    let mut r = run.room(vm, base + n);
    if r.is_ok() {
        run.stack[base..base + args.len()].copy_from_slice(args);
        if run.enter(vm, id) {
            r = go(vm, &mut run, base, i);
            run.leave(vm);
        } else {
            r = trap(vm, "the instance is not ready");
        }
    }
    let out = run.stack.get(base..base + ft.results.len()).map(|s| s.to_vec()).unwrap_or_default();
    vm.wasm.stack = run.stack;
    vm.wasm.used = base;
    vm.wasm.active.truncate(active);
    r.map(|_| out)
}

/// Calls the imported function `f` of JavaScript, arguments and results from place `at` of the stack.
fn call_host(vm: &mut Vm, run: &mut Run, f: Value, t: u32, at: usize, top: usize) -> Res<()> {
    let Some(ft) = vm.wasm.types.func_type(t).cloned() else { return trap(vm, "null function") };
    if ft.params.iter().chain(&ft.results).any(|t| *t == VT::V128) {
        return vm.type_error("a vector cannot be given to or taken from JavaScript");
    }
    run.room(vm, at + ft.results.len())?;
    let back = run.cur.as_ref().map(|c| c.id);
    run.leave(vm);
    let mut args = Vec::with_capacity(ft.params.len());
    for (k, t) in ft.params.iter().enumerate() {
        args.push(super::to_js(vm, run.stack[at + k], *t));
    }
    let used = vm.wasm.used;
    vm.wasm.used = top.max(at + ft.results.len());
    vm.wasm.stack = core::mem::take(&mut run.stack);
    let r = vm.call(&f, Value::Undefined, &args).and_then(|v| super::alone(vm, |vm| results(vm, v, &ft.results)));
    run.stack = core::mem::take(&mut vm.wasm.stack);
    vm.wasm.used = used;
    if let Some(id) = back {
        run.enter(vm, id);
    }
    for (k, v) in r?.into_iter().enumerate() {
        run.stack[at + k] = v;
    }
    Ok(())
}

/// The results of a function of JavaScript, by their types.
fn results(vm: &mut Vm, v: Value, ts: &[VT]) -> Res<Vec<u64>> {
    match ts {
        [] => Ok(Vec::new()),
        [t] => Ok(alloc::vec![super::from_js(vm, &v, *t)?]),
        ts => {
            if !matches!(v, Value::Obj(_)) {
                return vm.type_error("multiple return values must be iterable");
            }
            let l = vm.iterate_to_vec(&v)?;
            if l.len() != ts.len() {
                return vm.type_error("multi-return length mismatch");
            }
            let mut out = Vec::with_capacity(l.len());
            for (v, t) in l.iter().zip(ts) {
                out.push(super::from_js(vm, v, *t)?);
            }
            Ok(out)
        }
    }
}

/// Runs function `i` of the instance at hand, its arguments at place `base` of the stack.
fn go(vm: &mut Vm, run: &mut Run, base: usize, i: u32) -> Res<()> {
    let depth = vm.wasm.depth;
    let r = run_frames(vm, run, base, i);
    vm.wasm.depth = depth;
    r
}

/// The code of a function of the instance at hand, or what it is if imported.
enum Found {
    Code(Rc<Code>),
    Func(u64),
    Host(Value, u32),
    None,
}

fn find(run: &Run, i: u32) -> Found {
    let Some(c) = &run.cur else { return Found::None };
    let m = &c.inst.module;
    let i = i as usize;
    if i >= m.imported_funcs {
        return m.code.get(i - m.imported_funcs).map_or(Found::None, |c| Found::Code(c.clone()));
    }
    match c.inst.imports.get(i) {
        Some(Import::Func(f)) => Found::Func(*f),
        Some(Import::Host(v)) => Found::Host(v.clone(), m.funcs[i]),
        None => Found::None,
    }
}

fn run_frames(vm: &mut Vm, run: &mut Run, base: usize, start: u32) -> Res<()> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut breath = BREATH;
    let (mut fp, mut pc, mut back) = (base, 0usize, base);
    // What to call next: (function of the instance at hand or a reference, place of the arguments).
    let mut code: Rc<Code>;
    let Some(first) = run.cur.as_ref().map(|c| c.id) else { return Ok(()) };
    let mut todo: Option<(Result<u32, u64>, usize)> = Some((Ok(start), base));
    code = Rc::new(Code { ins: Vec::new(), handlers: Vec::new(), params: 0, locals: 0, size: 0, high: 0 });
    // The instance whose frame comes back when a call ends.
    let mut here = first;
    let mut started = false;
    let mut tail = false;
    loop {
        // A call to make.
        if let Some((f, at)) = todo.take() {
            let mut f = f;
            let found = loop {
                match f {
                    Ok(i) => match find(run, i) {
                        Found::Func(r) => f = Err(r),
                        x => break x,
                    },
                    Err(r) => {
                        let Some((o, i)) = func_parts(r) else { return trap(vm, "null function") };
                        if run.cur.as_ref().map(|c| c.id) != Some(o) {
                            run.leave(vm);
                            if !run.enter(vm, o) {
                                return trap(vm, "the instance is not ready");
                            }
                            if !vm.wasm.active.contains(&o) {
                                vm.wasm.active.push(o);
                            }
                        }
                        f = Ok(i);
                    }
                }
            };
            match found {
                Found::Code(c) => {
                    // In a function with vectors the second halves lie after the slots: the new frame starts after them.
                    let (caller, n) = (code.high, c.params);
                    let highs = if caller > 0 && c.high > 0 { run.stack.get(at + caller..at + caller + n).map(|s| s.to_vec()) } else { None };
                    let tail = core::mem::take(&mut tail);
                    let new = if caller > 0 && started && !tail { fp + code.size } else { at };
                    if tail {
                        code = c;
                    } else if started {
                        if vm.wasm.depth >= MOST_FRAMES {
                            return vm.throw("RangeError", "Maximum call stack size exceeded");
                        }
                        vm.wasm.depth += 1;
                        frames.push(Frame { inst: here, code: core::mem::replace(&mut code, c), pc, fp, back });
                        back = at;
                    } else {
                        code = c;
                        started = true;
                    }
                    here = run.cur.as_ref().map_or(here, |c| c.id);
                    run.room(vm, new + code.size)?;
                    if new != at {
                        run.stack.copy_within(at..at + n, new);
                    }
                    run.stack[new + code.params..new + code.locals].fill(0);
                    if code.high > 0 {
                        let h = new + code.high;
                        run.stack[h..h + code.locals].fill(0);
                        if let Some(l) = highs {
                            run.stack[h..h + n].copy_from_slice(&l);
                        }
                    }
                    fp = new;
                    pc = 0;
                }
                Found::Host(v, t) => {
                    let r = call_host(vm, run, v, t, at, (fp + code.size).max(at));
                    if !started {
                        return r;
                    }
                    if let Err(e) = r {
                        if vm.fatal.is_some() {
                            return Err(e);
                        }
                        if core::mem::take(&mut tail) {
                            match frames.pop() {
                                Some(f) => {
                                    vm.wasm.depth -= 1;
                                    (here, code, pc, fp, back) = (f.inst, f.code, f.pc, f.fp, f.back);
                                }
                                None => return Err(e),
                            }
                        }
                        unwind(vm, run, &mut frames, (&mut here, &mut code, &mut pc, &mut fp, &mut back), e)?;
                        continue;
                    }
                    if core::mem::take(&mut tail) {
                        // As if the function had returned.
                        let n = vm.wasm.types.func_type(t).map_or(0, |t| t.results.len());
                        run.stack.copy_within(at..at + n, back);
                        let Some(f) = frames.pop() else { return Ok(()) };
                        vm.wasm.depth -= 1;
                        code = f.code;
                        pc = f.pc;
                        fp = f.fp;
                        back = f.back;
                        here = f.inst;
                    }
                    if run.cur.as_ref().map(|c| c.id) != Some(here) {
                        run.leave(vm);
                        run.enter(vm, here);
                    }
                }
                _ => return trap(vm, "null function"),
            }
        }
        let next = step(vm, run, &code, &mut pc, fp, &mut breath);
        match next {
            Next::Call(i, at) => todo = Some((Ok(i), fp + at as usize)),
            Next::Ref(at, r, t) => {
                if r == 0 {
                    return trap(vm, "uninitialized element");
                }
                if !is_type(vm, run, r, t) {
                    return trap(vm, "indirect call type mismatch");
                }
                todo = Some((Err(r), fp + at as usize));
            }
            Next::TailCall(..) | Next::TailRef(..) => {
                let (f, at, t) = match next {
                    Next::TailCall(i, at) => (Ok(i), at, run.cur.as_ref().and_then(|c| c.inst.module.funcs.get(i as usize).copied()).unwrap_or(0)),
                    Next::TailRef(at, r, t) => {
                        if r == 0 {
                            return trap(vm, "uninitialized element");
                        }
                        if !is_type(vm, run, r, t) {
                            return trap(vm, "indirect call type mismatch");
                        }
                        (Err(r), at, t)
                    }
                    _ => return Ok(()),
                };
                let n = vm.wasm.types.func_type(t).map_or(0, |t| t.params.len());
                let from = fp + at as usize;
                run.stack.copy_within(from..from + n, fp);
                if code.high > 0 {
                    run.stack.copy_within(from + code.high..from + code.high + n, fp + code.high);
                }
                vm.charge()?;
                // The frame of the caller is gone: the new function takes its place.
                tail = true;
                todo = Some((f, fp));
            }
            Next::Return(from, n) => {
                let (from, n) = (fp + from as usize, n as usize);
                let to = frames.last().map_or(0, |f| f.code.high);
                let highs = if code.high > 0 && to > 0 { run.stack.get(from + code.high..from + code.high + n).map(|s| s.to_vec()) } else { None };
                if n > 0 && from != back {
                    run.stack.copy_within(from..from + n, back);
                }
                if let Some(l) = highs {
                    run.stack[back + to..back + to + n].copy_from_slice(&l);
                }
                let Some(f) = frames.pop() else { return Ok(()) };
                vm.wasm.depth -= 1;
                back = f.back;
                code = f.code;
                pc = f.pc;
                fp = f.fp;
                if f.inst != here {
                    run.leave(vm);
                    run.enter(vm, f.inst);
                    here = f.inst;
                }
            }
            Next::Other(i) => other(vm, run, i, fp)?,
            Next::OnMemory(m) => {
                let first = pc;
                // (A vector instruction may have a number before it.)
                pc += code.ins.get(pc..).map_or(0, |l| l.iter().take_while(|i| i.op == Op::Number).count());
                let i = code.ins.get(pc).copied();
                let before = code.ins.get(first..pc).unwrap_or(&[]);
                pc += 1;
                let access = |i: &Ins, r: &mut [u64], mem: &mut [u8]| if i.op == Op::Simd { vector(i, before, r, code.high, mem) } else { access(i, r, mem) };
                let buf = run.cur.as_ref().and_then(|c| c.inst.memories.get(m as usize)).and_then(|o| memory_of(vm, *o)).map(|m| m.buf);
                let (Some(i), Some(buf)) = (i, buf) else { return trap(vm, "unreachable") };
                let r = &mut run.stack[fp..fp + code.size];
                // (The same memory imported twice: its bytes are with the instance.)
                let ok = if run.cur.as_ref().and_then(|c| c.buf) == Some(buf) {
                    run.cur.as_mut().is_some_and(|c| access(&i, r, &mut c.mem))
                } else {
                    crate::typed::buf_mut(vm, buf).is_some_and(|b| access(&i, r, &mut b.data))
                };
                if !ok {
                    return trap(vm, "memory access out of bounds");
                }
            }
            Next::Tired => {
                breath = BREATH;
                vm.charge_n(BREATH as u64 / 4)?;
            }
            Next::Throw(i) => {
                let e = thrown(vm, run, &code, i, fp)?;
                unwind(vm, run, &mut frames, (&mut here, &mut code, &mut pc, &mut fp, &mut back), e)?;
            }
            Next::Trap(m) => return trap(vm, m),
        }
    }
}

/// The value that the instruction `i` throws.
fn thrown(vm: &mut Vm, run: &Run, code: &Code, i: Ins, fp: usize) -> Res<Value> {
    let at = fp + i.a as usize;
    if i.op != Op::Throw {
        return match run.stack[at] {
            0 => trap(vm, "null exception reference"),
            r => Ok(vm.wasm.value(r)),
        };
    }
    let Some(tag) = run.cur.as_ref().and_then(|c| c.inst.tags.get(i.b as usize)).copied() else { return trap(vm, "unknown tag") };
    let n = super::tag_type(vm, tag).map_or(0, |t| t.params.len());
    if vm.intr.wasm[super::JSTAG] == Some(tag) {
        // The tag of JavaScript: the value itself is thrown.
        return Ok(vm.wasm.value(run.stack[at]));
    }
    let values = (0..n).map(|k| run.stack[at + k] as u128 | if code.high > 0 { (run.stack[at + k + code.high] as u128) << 64 } else { 0 }).collect();
    Ok(Value::Obj(super::new_exception(vm, tag, values)))
}

type Place<'a> = (&'a mut ObjId, &'a mut Rc<Code>, &'a mut usize, &'a mut usize, &'a mut usize);

/// Looks for what catches the exception `e`, in the frame at hand and in those before it; if nothing does, it goes on
/// to the caller of the module.
fn unwind(vm: &mut Vm, run: &mut Run, frames: &mut Vec<Frame>, (here, code, pc, fp, back): Place, e: Value) -> Res<()> {
    let exception = if let Value::Obj(o) = &e { super::exception_of(vm, *o) } else { None };
    let tag = exception.as_ref().map(|x| x.0).or(vm.intr.wasm[super::JSTAG]);
    loop {
        if run.cur.as_ref().map(|c| c.id) != Some(*here) {
            run.leave(vm);
            run.enter(vm, *here);
        }
        let at = (*pc as u32).saturating_sub(1);
        let mut limit = u32::MAX;
        let mut found = None;
        for h in &code.handlers {
            if at < h.from || at >= h.to || h.from > limit || limit == 0 {
                continue;
            }
            if let Some(p) = h.pass {
                limit = p;
                continue;
            }
            let tags = run.cur.as_ref().map(|c| &c.inst.tags);
            let fits = |c: &&super::code::Catch| c.tag.is_none_or(|t| tags.and_then(|l| l.get(t as usize)).copied() == tag);
            if let Some(c) = h.catches.iter().find(fits) {
                found = Some(*c);
                break;
            }
        }
        if let Some(c) = found {
            let mut to = *fp + c.slot as usize;
            let kept = match &e {
                // (Not to be taken for a null reference.)
                Value::Null => vm.wasm.keep(Value::Null),
                v => to_ref(vm, v),
            };
            if c.tag.is_some() {
                match &exception {
                    Some((_, values)) => {
                        for v in values {
                            run.stack[to] = *v as u64;
                            if code.high > 0 {
                                run.stack[to + code.high] = (*v >> 64) as u64;
                            }
                            to += 1;
                        }
                    }
                    None => {
                        run.stack[to] = to_ref(vm, &e);
                        to += 1;
                    }
                }
            }
            if c.keep {
                run.stack[to] = kept;
            }
            if let Some(h) = c.hidden {
                run.stack[*fp + h as usize] = kept;
            }
            *pc = c.to as usize;
            return Ok(());
        }
        match frames.pop() {
            Some(f) => {
                vm.wasm.depth -= 1;
                (*here, *code, *pc, *fp, *back) = (f.inst, f.code, f.pc, f.fp, f.back);
            }
            None => return Err(e),
        }
    }
}

/// Is the function `r` of type `t`?
fn is_type(vm: &Vm, run: &Run, r: u64, t: u32) -> bool {
    let Some((o, i)) = func_parts(r) else { return false };
    let have = match &run.cur {
        Some(c) if c.id == o => c.inst.module.funcs.get(i as usize).copied(),
        _ => type_of(vm, r),
    };
    have.is_some_and(|h| h == t || vm.wasm.types.sub_idx(h, t))
}

macro_rules! bytes {
    ($mem:expr, $r:expr, $i:expr, $n:literal) => {{
        let at = ($r[$i.a as usize] as u32) as usize + $i.b as usize;
        $mem.get_mut(at..at + $n)
    }};
}

/// One load or store in the bytes `mem`; false = out of bounds.
fn access(i: &Ins, r: &mut [u64], mem: &mut [u8]) -> bool {
    let at = (r[i.a as usize] as u32) as usize + i.b as usize;
    let n = match i.op {
        Op::I64Load | Op::Store64 => 8,
        Op::I32Load | Op::I64Load32S | Op::Store32 => 4,
        Op::I32Load16S | Op::I32Load16U | Op::I64Load16S | Op::Store16 => 2,
        _ => 1,
    };
    let Some(s) = mem.get_mut(at..at + n) else { return false };
    if matches!(i.op, Op::Store8 | Op::Store16 | Op::Store32 | Op::Store64) {
        s.copy_from_slice(&r[i.d as usize].to_le_bytes()[..n]);
        return true;
    }
    let mut b = [0u8; 8];
    b[..n].copy_from_slice(s);
    let v = u64::from_le_bytes(b);
    r[i.d as usize] = match i.op {
        Op::I32Load8S => v as i8 as i32 as u32 as u64,
        Op::I32Load16S => v as i16 as i32 as u32 as u64,
        Op::I64Load8S => v as i8 as i64 as u64,
        Op::I64Load16S => v as i16 as i64 as u64,
        Op::I64Load32S => v as i32 as i64 as u64,
        _ => v,
    };
    true
}

/// One vector instruction; `before` = the two in front of it (their numbers belong to it). False = out of bounds.
#[inline(never)]
fn vector(i: &Ins, before: &[Ins], r: &mut [u64], high: usize, mem: &mut [u8]) -> bool {
    let op = i.x as u32;
    let number = before.last().map_or((0, 0), |n| (n.a, n.b));
    let at = |r: &[u64], k: u32| r[k as usize] as u128 | (r[k as usize + high] as u128) << 64;
    let Some(kind) = simd::kind(op) else { return false };
    let place = |r: &[u64], n: usize| {
        let a = (r[i.a as usize] as u32) as usize + i.b as usize;
        a..a + n
    };
    let out = match kind {
        V::Two => simd::vectors(op, at(r, i.a), at(r, i.b), 0),
        V::One => simd::vectors(op, at(r, i.a), 0, 0),
        V::Three => simd::vectors(op, at(r, i.a), at(r, i.b), at(r, number.0)),
        V::Shift => simd::shift(op, at(r, i.a), r[i.b as usize] as u32),
        V::Test => {
            r[i.d as usize] = simd::test(op, at(r, i.a));
            return true;
        }
        V::Get(..) => {
            r[i.d as usize] = simd::get(op, at(r, i.a), i.b);
            return true;
        }
        V::Splat(_) => simd::splat(op, r[i.a as usize]),
        V::Put(..) => simd::put(at(r, i.a), r[i.b as usize], simd::put_size(op), number.0),
        V::Shuffle => {
            let first = before.first().map_or((0, 0), |n| (n.a, n.b));
            let lanes = first.0 as u128 | (first.1 as u128) << 32 | (number.0 as u128) << 64 | (number.1 as u128) << 96;
            simd::shuffle(at(r, i.a), at(r, i.b), lanes)
        }
        V::Load(size) | V::LoadLane(size) => {
            let n = 1usize << size;
            let Some(s) = mem.get(place(r, n)) else { return false };
            let mut b = [0u8; 16];
            b[..n].copy_from_slice(s);
            let v = u128::from_le_bytes(b);
            if matches!(kind, V::Load(_)) { simd::loaded(op, v) } else { simd::put(at(r, number.1), v as u64, n, number.0) }
        }
        V::Store(size) | V::StoreLane(size) => {
            let n = 1usize << size;
            let v = at(r, i.d) >> if matches!(kind, V::Store(_)) { 0 } else { number.0 * 8 * n as u32 };
            let Some(s) = mem.get_mut(place(r, n)) else { return false };
            s.copy_from_slice(&v.to_le_bytes()[..n]);
            return true;
        }
        V::Const => return true,
    };
    r[i.d as usize] = out as u64;
    r[i.d as usize + high] = (out >> 64) as u64;
    true
}

/// The inner loop: runs until something is needed that is not at hand.
fn step(vm: &mut Vm, run: &mut Run, code: &Code, pc: &mut usize, fp: usize, breath: &mut u32) -> Next {
    let Some(cur) = run.cur.as_mut() else { return Next::Trap("unreachable") };
    let ins: &[Ins] = &code.ins;
    let r: &mut [u64] = &mut run.stack[fp..fp + code.size];
    let mem: &mut [u8] = &mut cur.mem;
    let inst: &mut Inst = &mut cur.inst;
    let mut p = *pc;
    let mut left = *breath;
    macro_rules! out {
        ($e:expr) => {{
            *pc = p;
            *breath = left;
            return $e;
        }};
    }
    macro_rules! jump {
        ($i:expr) => {{
            p = $i.d as usize;
            left -= 1;
            if left == 0 {
                out!(Next::Tired);
            }
        }};
    }
    const OOB: &str = "memory access out of bounds";
    // The instructions that all look alike are written as lists: (names) (types) value.
    macro_rules! run {
        ($i:ident {
            bin32 { $(($b:ident $bi:ident $ba:ident $bb:ident $be:expr))* }
            bin64 { $(($c:ident $ci:ident $ca:ident $cb:ident $ce:expr))* }
            cmp32 { $(($d:ident $di:ident $br:ident $bri:ident $t:ty, $o:tt))* }
            cmp64 { $(($e:ident $et:ty, $eo:tt))* }
            plain32 { $(($f:ident $fa:ident $fb:ident $fe:expr))* }
            plain64 { $(($g:ident $ga:ident $gb:ident $ge:expr))* }
            float32 { $(($h:ident $ha:ident $hb:ident $he:expr))* }
            float64 { $(($j:ident $ja:ident $jb:ident $je:expr))* }
            fcmp { $(($k:ident $kt:ident $ku:ty, $ko:tt))* }
            un { $(($u:ident $ua:ident $ue:expr))* }
            load { $(($l:ident $ln:literal $lt:ty, $lu:ty, $lv:ty))* }
            store { $(($s:ident $sn:literal $st:ty))* }
            rest { $($rest:tt)* }
        }) => {
            match $i.op {
                $(Op::$b => { let ($ba, $bb) = (r[$i.a as usize] as u32, r[$i.b as usize] as u32); r[$i.d as usize] = ($be) as u32 as u64; }
                  Op::$bi => { let ($ba, $bb) = (r[$i.a as usize] as u32, $i.b); r[$i.d as usize] = ($be) as u32 as u64; })*
                $(Op::$c => { let ($ca, $cb) = (r[$i.a as usize], r[$i.b as usize]); r[$i.d as usize] = $ce; }
                  Op::$ci => { let ($ca, $cb) = (r[$i.a as usize], $i.b as i32 as i64 as u64); r[$i.d as usize] = $ce; })*
                $(Op::$d => r[$i.d as usize] = ((r[$i.a as usize] as $t) $o (r[$i.b as usize] as $t)) as u64,
                  Op::$di => r[$i.d as usize] = ((r[$i.a as usize] as $t) $o ($i.b as $t)) as u64,
                  Op::$br => if (r[$i.a as usize] as $t) $o (r[$i.b as usize] as $t) { jump!($i) },
                  Op::$bri => if (r[$i.a as usize] as $t) $o ($i.b as $t) { jump!($i) },)*
                $(Op::$e => r[$i.d as usize] = ((r[$i.a as usize] as $et) $eo (r[$i.b as usize] as $et)) as u64,)*
                $(Op::$f => { let ($fa, $fb) = (r[$i.a as usize] as u32, r[$i.b as usize] as u32); r[$i.d as usize] = ($fe) as u32 as u64; })*
                $(Op::$g => { let ($ga, $gb) = (r[$i.a as usize], r[$i.b as usize]); r[$i.d as usize] = ($ge) as u64; })*
                $(Op::$h => { let ($ha, $hb) = (f32::from_bits(r[$i.a as usize] as u32), f32::from_bits(r[$i.b as usize] as u32)); r[$i.d as usize] = ($he).to_bits() as u64; })*
                $(Op::$j => { let ($ja, $jb) = (f64::from_bits(r[$i.a as usize]), f64::from_bits(r[$i.b as usize])); r[$i.d as usize] = ($je).to_bits(); })*
                $(Op::$k => r[$i.d as usize] = ($kt::from_bits(r[$i.a as usize] as $ku) $ko $kt::from_bits(r[$i.b as usize] as $ku)) as u64,)*
                $(Op::$u => { let $ua = r[$i.a as usize]; r[$i.d as usize] = $ue; })*
                $(Op::$l => match bytes!(mem, r, $i, $ln) {
                    Some(s) => { let mut b = [0u8; $ln]; b.copy_from_slice(s); r[$i.d as usize] = <$lt>::from_le_bytes(b) as $lu as $lv as u64; }
                    None => out!(Next::Trap(OOB)),
                })*
                $(Op::$s => match bytes!(mem, r, $i, $sn) {
                    Some(s) => s.copy_from_slice(&(r[$i.d as usize] as $st).to_le_bytes()),
                    None => out!(Next::Trap(OOB)),
                })*
                $($rest)*
            }
        };
    }
    /// A conversion that may stop the program.
    macro_rules! whole {
        ($i:expr, $x:expr, $above:expr, $below:expr, $t:ty, $u:ty) => {
            match whole($x, $above, $below) {
                Ok(v) => r[$i.d as usize] = v as $t as $u as u64,
                Err(m) => out!(Next::Trap(m)),
            }
        };
    }
    macro_rules! f32_at {
        ($a:expr) => {
            f32::from_bits(r[$a as usize] as u32) as f64
        };
    }
    macro_rules! f64_at {
        ($a:expr) => {
            f64::from_bits(r[$a as usize])
        };
    }
    loop {
        let Some(&i) = ins.get(p) else { out!(Next::Trap("unreachable")) };
        p += 1;
        run!(i {
            bin32 {
                (I32Add I32AddI a b a.wrapping_add(b))
                (I32Mul I32MulI a b a.wrapping_mul(b))
                (I32And I32AndI a b a & b)
                (I32Or I32OrI a b a | b)
                (I32Xor I32XorI a b a ^ b)
                (I32Shl I32ShlI a b a.wrapping_shl(b))
                (I32ShrS I32ShrSI a b (a as i32).wrapping_shr(b))
                (I32ShrU I32ShrUI a b a.wrapping_shr(b))
            }
            bin64 {
                (I64Add I64AddI a b a.wrapping_add(b))
                (I64Mul I64MulI a b a.wrapping_mul(b))
                (I64And I64AndI a b a & b)
                (I64Or I64OrI a b a | b)
                (I64Xor I64XorI a b a ^ b)
                (I64Shl I64ShlI a b a.wrapping_shl(b as u32))
                (I64ShrS I64ShrSI a b (a as i64).wrapping_shr(b as u32) as u64)
                (I64ShrU I64ShrUI a b a.wrapping_shr(b as u32))
                (I64Eq I64EqI a b (a == b) as u64)
            }
            cmp32 {
                (I32Eq I32EqI BrEq BrEqI u32, ==)
                (I32Ne I32NeI BrNe BrNeI u32, !=)
                (I32LtS I32LtSI BrLtS BrLtSI i32, <)
                (I32LtU I32LtUI BrLtU BrLtUI u32, <)
                (I32GtS I32GtSI BrGtS BrGtSI i32, >)
                (I32GtU I32GtUI BrGtU BrGtUI u32, >)
                (I32LeS I32LeSI BrLeS BrLeSI i32, <=)
                (I32LeU I32LeUI BrLeU BrLeUI u32, <=)
                (I32GeS I32GeSI BrGeS BrGeSI i32, >=)
                (I32GeU I32GeUI BrGeU BrGeUI u32, >=)
            }
            cmp64 {
                (I64Ne u64, !=) (I64LtS i64, <) (I64LtU u64, <) (I64GtS i64, >) (I64GtU u64, >)
                (I64LeS i64, <=) (I64LeU u64, <=) (I64GeS i64, >=) (I64GeU u64, >=)
            }
            plain32 {
                (I32Sub a b a.wrapping_sub(b))
                (I32Rotl a b a.rotate_left(b & 31))
                (I32Rotr a b a.rotate_right(b & 31))
            }
            plain64 {
                (I64Sub a b a.wrapping_sub(b))
                (I64Rotl a b a.rotate_left((b & 63) as u32))
                (I64Rotr a b a.rotate_right((b & 63) as u32))
            }
            float32 {
                (F32Add a b a + b) (F32Sub a b a - b) (F32Mul a b a * b) (F32Div a b a / b)
                (F32Min a b min32(a, b)) (F32Max a b max32(a, b)) (F32Copysign a b a.copysign(b))
            }
            float64 {
                (F64Add a b a + b) (F64Sub a b a - b) (F64Mul a b a * b) (F64Div a b a / b)
                (F64Min a b min64(a, b)) (F64Max a b max64(a, b)) (F64Copysign a b a.copysign(b))
            }
            fcmp {
                (F32Eq f32 u32, ==) (F32Ne f32 u32, !=) (F32Lt f32 u32, <) (F32Gt f32 u32, >) (F32Le f32 u32, <=) (F32Ge f32 u32, >=)
                (F64Eq f64 u64, ==) (F64Ne f64 u64, !=) (F64Lt f64 u64, <) (F64Gt f64 u64, >) (F64Le f64 u64, <=) (F64Ge f64 u64, >=)
            }
            un {
                (Copy a a)
                (I32Eqz a (a as u32 == 0) as u64)
                (I64Eqz a (a == 0) as u64)
                (RefIsNull a (a == 0) as u64)
                (I32Clz a (a as u32).leading_zeros() as u64)
                (I32Ctz a (a as u32).trailing_zeros() as u64)
                (I32Popcnt a (a as u32).count_ones() as u64)
                (I64Clz a a.leading_zeros() as u64)
                (I64Ctz a a.trailing_zeros() as u64)
                (I64Popcnt a a.count_ones() as u64)
                (F32Abs a a & 0x7fff_ffff)
                (F32Neg a (a ^ 0x8000_0000) & 0xffff_ffff)
                (F32Ceil a round32(a as u32, crate::math::ceil) as u64)
                (F32Floor a round32(a as u32, crate::math::floor) as u64)
                (F32Trunc a round32(a as u32, FloatExt::trunc) as u64)
                (F32Nearest a round32(a as u32, nearest) as u64)
                (F32Sqrt a (crate::math::sqrt(f32::from_bits(a as u32) as f64) as f32).to_bits() as u64)
                (F64Abs a a & !(1 << 63))
                (F64Neg a a ^ 1 << 63)
                (F64Ceil a round64(a, crate::math::ceil))
                (F64Floor a round64(a, crate::math::floor))
                (F64Trunc a round64(a, FloatExt::trunc))
                (F64Nearest a round64(a, nearest))
                (F64Sqrt a crate::math::sqrt(f64::from_bits(a)).to_bits())
                (I64ExtendS a a as i32 as i64 as u64)
                (I64ExtendU a a & 0xffff_ffff)
                (I32Extend8 a a as i8 as i32 as u32 as u64)
                (I32Extend16 a a as i16 as i32 as u32 as u64)
                (I64Extend8 a a as i8 as i64 as u64)
                (I64Extend16 a a as i16 as i64 as u64)
                (F32FromI32S a (a as i32 as f32).to_bits() as u64)
                (F32FromI32U a (a as u32 as f32).to_bits() as u64)
                (F32FromI64S a (a as i64 as f32).to_bits() as u64)
                (F32FromI64U a (a as f32).to_bits() as u64)
                (F32Demote a (f64::from_bits(a) as f32).to_bits() as u64)
                (F64FromI32S a (a as i32 as f64).to_bits())
                (F64FromI32U a (a as u32 as f64).to_bits())
                (F64FromI64S a (a as i64 as f64).to_bits())
                (F64FromI64U a (a as f64).to_bits())
                (F64Promote a (f32::from_bits(a as u32) as f64).to_bits())
                (I32SatF32S a f32::from_bits(a as u32) as i32 as u32 as u64)
                (I32SatF32U a f32::from_bits(a as u32) as u32 as u64)
                (I32SatF64S a f64::from_bits(a) as i32 as u32 as u64)
                (I32SatF64U a f64::from_bits(a) as u32 as u64)
                (I64SatF32S a f32::from_bits(a as u32) as i64 as u64)
                (I64SatF32U a f32::from_bits(a as u32) as u64)
                (I64SatF64S a f64::from_bits(a) as i64 as u64)
                (I64SatF64U a f64::from_bits(a) as u64)
                (I31New a i31_ref(a as u32))
            }
            load {
                (I32Load 4 u32, u32, u32)
                (I64Load 8 u64, u64, u64)
                (I32Load8S 1 i8, i32, u32)
                (I32Load8U 1 u8, u32, u32)
                (I32Load16S 2 i16, i32, u32)
                (I32Load16U 2 u16, u32, u32)
                (I64Load8S 1 i8, i64, u64)
                (I64Load16S 2 i16, i64, u64)
                (I64Load32S 4 i32, i64, u64)
            }
            store { (Store8 1 u8) (Store16 2 u16) (Store32 4 u32) (Store64 8 u64) }
            rest {
                Op::Const => r[i.d as usize] = i.a as u64 | (i.b as u64) << 32,
                Op::Br => jump!(i),
                Op::BrIf => if r[i.a as usize] as u32 != 0 { jump!(i) },
                Op::BrIfZ => if r[i.a as usize] as u32 == 0 { jump!(i) },
                Op::BrNull => if r[i.a as usize] == 0 { jump!(i) },
                Op::BrNonNull => if r[i.a as usize] != 0 { jump!(i) },
                Op::BrTable => p += (r[i.a as usize] as u32).min(i.b) as usize,
                Op::CopyN => r.copy_within(i.a as usize..(i.a + i.b) as usize, i.d as usize),
                Op::Select => r[i.d as usize] = if r[i.x as usize] as u32 != 0 { r[i.a as usize] } else { r[i.b as usize] },
                Op::GlobalGet => r[i.d as usize] = inst.globals.get(i.a as usize).copied().unwrap_or(0) as u64,
                Op::GlobalSet => if let Some(g) = inst.globals.get_mut(i.b as usize) { *g = r[i.a as usize] as u128 },
                Op::OpenGet => r[i.d as usize] = inst.open.get(i.a as usize).and_then(|o| global_of(vm, *o)).map_or(0, |g| g.v) as u64,
                Op::OpenSet => {
                    let o = inst.open.get(i.b as usize).copied();
                    if let Some(g) = o.and_then(|o| global_mut(vm, o)) {
                        g.v = r[i.a as usize] as u128;
                    }
                }
                Op::GlobalGetV | Op::OpenGetV => {
                    let v = match i.op {
                        Op::GlobalGetV => inst.globals.get(i.a as usize).copied().unwrap_or(0),
                        _ => inst.open.get(i.a as usize).and_then(|o| global_of(vm, *o)).map_or(0, |g| g.v),
                    };
                    r[i.d as usize] = v as u64;
                    r[i.d as usize + code.high] = (v >> 64) as u64;
                }
                Op::GlobalSetV | Op::OpenSetV => {
                    let v = r[i.a as usize] as u128 | (r[i.a as usize + code.high] as u128) << 64;
                    let o = inst.open.get(i.b as usize).copied();
                    match i.op {
                        Op::GlobalSetV => if let Some(g) = inst.globals.get_mut(i.b as usize) { *g = v },
                        _ => if let Some(g) = o.and_then(|o| global_mut(vm, o)) { g.v = v },
                    }
                }
                Op::CopyV => {
                    r[i.d as usize] = r[i.a as usize];
                    r[i.d as usize + code.high] = r[i.a as usize + code.high];
                }
                Op::CopyNV => {
                    let h = code.high;
                    r.copy_within(i.a as usize..(i.a + i.b) as usize, i.d as usize);
                    r.copy_within(i.a as usize + h..(i.a + i.b) as usize + h, i.d as usize + h);
                }
                Op::SelectV => {
                    let from = if r[i.x as usize] as u32 != 0 { i.a } else { i.b } as usize;
                    r[i.d as usize] = r[from];
                    r[i.d as usize + code.high] = r[from + code.high];
                }
                Op::ConstHigh => r[i.d as usize + code.high] = i.a as u64 | (i.b as u64) << 32,
                Op::Throw | Op::ThrowRef | Op::Rethrow => out!(Next::Throw(i)),
                Op::Simd => if !vector(&i, &ins[p.saturating_sub(3)..p - 1], r, code.high, mem) { out!(Next::Trap(OOB)) },
                Op::Return => out!(Next::Return(i.a, i.b)),
                Op::Call => {
                    left = left.max(2) - 1;
                    out!(Next::Call(i.a, i.d))
                }
                Op::TailCall => out!(Next::TailCall(i.a, i.d)),
                Op::CallRef => match r[i.a as usize] {
                    0 => out!(Next::Trap("null function reference")),
                    f => out!(Next::Ref(i.d, f, i.b)),
                },
                Op::TailRef => match r[i.a as usize] {
                    0 => out!(Next::Trap("null function reference")),
                    f => out!(Next::TailRef(i.d, f, i.b)),
                },
                Op::CallIndirect | Op::TailIndirect => {
                    let t = inst.tables.get(i.x as usize).and_then(|t| table_of(vm, *t));
                    let Some(t) = t else { out!(Next::Trap("undefined element")) };
                    let at = if t.ty.limits.is64 { r[i.a as usize] } else { r[i.a as usize] as u32 as u64 };
                    match usize::try_from(at).ok().and_then(|a| t.items.get(a)) {
                        Some(f) => out!(if i.op == Op::CallIndirect { Next::Ref(i.d, *f, i.b) } else { Next::TailRef(i.d, *f, i.b) }),
                        None => out!(Next::Trap("undefined element")),
                    }
                }
                Op::I32DivS => {
                    let (a, b) = (r[i.a as usize] as i32, r[i.b as usize] as i32);
                    if b == 0 {
                        out!(Next::Trap("integer divide by zero"));
                    }
                    match a.checked_div(b) {
                        Some(v) => r[i.d as usize] = v as u32 as u64,
                        None => out!(Next::Trap("integer overflow")),
                    }
                }
                Op::I32DivU => match (r[i.a as usize] as u32).checked_div(r[i.b as usize] as u32) {
                    Some(v) => r[i.d as usize] = v as u64,
                    None => out!(Next::Trap("integer divide by zero")),
                },
                Op::I32RemS => {
                    let (a, b) = (r[i.a as usize] as i32, r[i.b as usize] as i32);
                    if b == 0 {
                        out!(Next::Trap("integer divide by zero"));
                    }
                    r[i.d as usize] = a.wrapping_rem(b) as u32 as u64;
                }
                Op::I32RemU => match (r[i.a as usize] as u32).checked_rem(r[i.b as usize] as u32) {
                    Some(v) => r[i.d as usize] = v as u64,
                    None => out!(Next::Trap("integer divide by zero")),
                },
                Op::I64DivS => {
                    let (a, b) = (r[i.a as usize] as i64, r[i.b as usize] as i64);
                    if b == 0 {
                        out!(Next::Trap("integer divide by zero"));
                    }
                    match a.checked_div(b) {
                        Some(v) => r[i.d as usize] = v as u64,
                        None => out!(Next::Trap("integer overflow")),
                    }
                }
                Op::I64DivU => match r[i.a as usize].checked_div(r[i.b as usize]) {
                    Some(v) => r[i.d as usize] = v,
                    None => out!(Next::Trap("integer divide by zero")),
                },
                Op::I64RemS => {
                    let (a, b) = (r[i.a as usize] as i64, r[i.b as usize] as i64);
                    if b == 0 {
                        out!(Next::Trap("integer divide by zero"));
                    }
                    r[i.d as usize] = a.wrapping_rem(b) as u64;
                }
                Op::I64RemU => match r[i.a as usize].checked_rem(r[i.b as usize]) {
                    Some(v) => r[i.d as usize] = v,
                    None => out!(Next::Trap("integer divide by zero")),
                },
                Op::I32TruncF32S => whole!(i, f32_at!(i.a), -P31 - 1.0, P31, i32, u32),
                Op::I32TruncF32U => whole!(i, f32_at!(i.a), -1.0, P32, u32, u32),
                Op::I32TruncF64S => whole!(i, f64_at!(i.a), -P31 - 1.0, P31, i32, u32),
                Op::I32TruncF64U => whole!(i, f64_at!(i.a), -1.0, P32, u32, u32),
                Op::I64TruncF32S => whole!(i, f32_at!(i.a), UNDER, P63, i64, u64),
                Op::I64TruncF32U => whole!(i, f32_at!(i.a), -1.0, P64, u64, u64),
                Op::I64TruncF64S => whole!(i, f64_at!(i.a), UNDER, P63, i64, u64),
                Op::I64TruncF64U => whole!(i, f64_at!(i.a), -1.0, P64, u64, u64),
                Op::Addr64 => {
                    let offset = ins.get(p).map_or(0, |n| n.a as u64 | (n.b as u64) << 32);
                    p += 1;
                    match r[i.a as usize].checked_add(offset) {
                        Some(v) if v <= u32::MAX as u64 => r[i.d as usize] = v,
                        _ => out!(Next::Trap(OOB)),
                    }
                }
                Op::OnMemory => out!(Next::OnMemory(i.a)),
                Op::RefNonNull => if r[i.a as usize] == 0 { out!(Next::Trap("null reference")) },
                Op::I31GetS | Op::I31GetU => {
                    let v = r[i.a as usize];
                    if v == 0 {
                        out!(Next::Trap("null i31 reference"));
                    }
                    r[i.d as usize] = if i.op == Op::I31GetU { v & 0x7fff_ffff } else { (((v as u32) << 1) as i32 >> 1) as u32 as u64 };
                }
                Op::Unreachable => out!(Next::Trap("unreachable")),
                Op::Number | Op::Same => {}
                Op::MemSize | Op::MemGrow | Op::MemCopy | Op::MemFill | Op::MemInit | Op::DataDrop | Op::TableGet | Op::TableSet | Op::TableSize
                | Op::TableGrow | Op::TableCopy | Op::TableFill | Op::TableInit | Op::ElemDrop | Op::RefFunc => out!(Next::Other(i)),
            }
        });
    }
}

/// The part `at .. at + n` of something `len` long, if it fits.
fn part(at: u64, n: u64, len: usize) -> Option<core::ops::Range<usize>> {
    let end = at.checked_add(n)?;
    (end <= len as u64).then_some(at as usize..end as usize)
}

/// Copies table parts (also within the same table).
pub fn table_copy(vm: &mut Vm, to: ObjId, at: u64, items: &[u64]) -> bool {
    let Some(t) = table_mut(vm, to) else { return false };
    let Some(p) = part(at, items.len() as u64, t.items.len()) else { return false };
    t.items[p].copy_from_slice(items);
    true
}

pub fn grow_table(vm: &mut Vm, o: ObjId, by: u64, v: u64) -> Option<u64> {
    let t = table_mut(vm, o)?;
    let old = t.items.len() as u64;
    let new = old.checked_add(by)?;
    if new > t.ty.limits.max.unwrap_or(MOST_ITEMS).min(MOST_ITEMS) {
        return None;
    }
    t.items.resize(new as usize, v);
    Some(old)
}

/// The instructions for whole memories, tables and segments.
fn other(vm: &mut Vm, run: &mut Run, i: Ins, fp: usize) -> Res<()> {
    let Some(cur) = run.cur.as_mut() else { return Ok(()) };
    let at = |k: usize| fp + i.a as usize + k;
    let d = fp + i.d as usize;
    let table = |c: &Cur, t: u32| c.inst.tables.get(t as usize).copied().unwrap_or(ObjId(0));
    let is64 = |vm: &Vm, t: ObjId| table_of(vm, t).is_some_and(|t| t.ty.limits.is64);
    let num = |v: u64, is64: bool| if is64 { v } else { v as u32 as u64 };
    const T: &str = "table index is out of bounds";
    match i.op {
        Op::RefFunc => {
            let r = match cur.inst.imports.get(i.a as usize) {
                Some(Import::Func(f)) => *f,
                _ => func_ref(cur.id, i.a),
            };
            run.stack[d] = r;
        }
        Op::DataDrop => {
            if let Some(x) = cur.inst.datas.get_mut(i.a as usize) {
                *x = Rc::new([]);
            }
        }
        Op::ElemDrop => {
            if let Some(x) = cur.inst.elems.get_mut(i.a as usize) {
                *x = Vec::new();
            }
        }
        Op::TableSize => run.stack[d] = table_of(vm, table(cur, i.a)).map_or(0, |t| t.items.len() as u64),
        Op::TableGet => {
            let t = table(cur, i.b);
            let k = num(run.stack[at(0)], is64(vm, t));
            match table_of(vm, t).and_then(|t| t.items.get(usize::try_from(k).ok()?)) {
                Some(v) => run.stack[d] = *v,
                None => return trap(vm, T),
            }
        }
        Op::TableSet => {
            let t = table(cur, i.b);
            let k = num(run.stack[at(0)], is64(vm, t));
            let v = run.stack[d];
            if !table_copy(vm, t, k, &[v]) {
                return trap(vm, T);
            }
        }
        Op::TableGrow => {
            let t = table(cur, i.b);
            let w = is64(vm, t);
            let (v, by) = (run.stack[at(0)], num(run.stack[at(1)], w));
            vm.charge_n(by.min(MOST_ITEMS) / 256)?;
            run.stack[d] = grow_table(vm, t, by, v).unwrap_or(if w { u64::MAX } else { u32::MAX as u64 });
        }
        Op::TableFill => {
            let t = table(cur, i.b);
            let w = is64(vm, t);
            let (k, v, n) = (num(run.stack[at(0)], w), run.stack[at(1)], num(run.stack[at(2)], w));
            vm.charge_n(n.min(MOST_ITEMS) / 256)?;
            let p = table_of(vm, t).and_then(|t| part(k, n, t.items.len()));
            match (p, table_mut(vm, t)) {
                (Some(p), Some(t)) => t.items[p].fill(v),
                _ => return trap(vm, T),
            }
        }
        Op::TableCopy => {
            let (to, from) = (table(cur, i.b), table(cur, i.d));
            let (a, b) = (is64(vm, to), is64(vm, from));
            let (x, y, n) = (num(run.stack[at(0)], a), num(run.stack[at(1)], b), num(run.stack[at(2)], a && b));
            vm.charge_n(n.min(MOST_ITEMS) / 256)?;
            let items = table_of(vm, from).and_then(|t| Some(t.items[part(y, n, t.items.len())?].to_vec()));
            match items {
                Some(l) if table_copy(vm, to, x, &l) => {}
                _ => return trap(vm, T),
            }
        }
        Op::TableInit => {
            let t = table(cur, i.b);
            let (x, y, n) = (num(run.stack[at(0)], is64(vm, t)), run.stack[at(1)] as u32 as u64, run.stack[at(2)] as u32 as u64);
            let items = cur.inst.elems.get(i.d as usize).and_then(|e| Some(e[part(y, n, e.len())?].to_vec()));
            match items {
                Some(l) if table_copy(vm, t, x, &l) => {}
                _ => return trap(vm, T),
            }
        }
        Op::MemSize | Op::MemGrow | Op::MemCopy | Op::MemFill | Op::MemInit => {
            // The bytes are needed in their objects: all memories are then alike.
            let id = cur.id;
            let mems = cur.inst.memories.clone();
            let data = if i.op == Op::MemInit { cur.inst.datas.get(i.d as usize).cloned() } else { None };
            run.leave(vm);
            let r = whole_memory(vm, &mut run.stack, i, fp, &mems, data);
            run.enter(vm, id);
            r?;
        }
        _ => {}
    }
    Ok(())
}

fn whole_memory(vm: &mut Vm, stack: &mut [u64], i: Ins, fp: usize, mems: &[ObjId], data: Option<Rc<[u8]>>) -> Res<()> {
    const M: &str = "memory access out of bounds";
    let which = if i.op == Op::MemSize { i.a } else { i.b };
    let Some(&m) = mems.get(which as usize) else { return trap(vm, M) };
    let Some((buf, w)) = memory_of(vm, m).map(|m| (m.buf, m.is64)) else { return trap(vm, M) };
    let num = |v: u64, is64: bool| if is64 { v } else { v as u32 as u64 };
    let at = fp + i.a as usize;
    let len = bytes_len(vm, m);
    match i.op {
        Op::MemSize => stack[fp + i.d as usize] = len as u64 / 65536,
        Op::MemGrow => {
            let by = num(stack[at], w);
            if by > 0 {
                vm.charge_n(len as u64 / 4096)?;
            }
            stack[fp + i.d as usize] = grow_memory(vm, m, by).unwrap_or(if w { u64::MAX } else { u32::MAX as u64 });
        }
        Op::MemFill => {
            let (d, v, n) = (num(stack[at], w), stack[at + 1] as u8, num(stack[at + 2], w));
            let Some(p) = part(d, n, len) else { return trap(vm, M) };
            vm.charge_n(n / 4096)?;
            if let Some(b) = crate::typed::buf_mut(vm, buf) {
                b.data[p].fill(v);
            }
        }
        Op::MemInit => {
            let (d, s, n) = (num(stack[at], w), stack[at + 1] as u32 as u64, stack[at + 2] as u32 as u64);
            let data = data.unwrap_or_default();
            let (Some(p), Some(q)) = (part(d, n, len), part(s, n, data.len())) else { return trap(vm, M) };
            if let Some(b) = crate::typed::buf_mut(vm, buf) {
                b.data[p].copy_from_slice(&data[q]);
            }
        }
        _ => {
            let Some(&from) = mems.get(i.d as usize) else { return trap(vm, M) };
            let Some((fbuf, fw)) = memory_of(vm, from).map(|m| (m.buf, m.is64)) else { return trap(vm, M) };
            let (d, s, n) = (num(stack[at], w), num(stack[at + 1], fw), num(stack[at + 2], w && fw));
            let (Some(p), Some(q)) = (part(d, n, len), part(s, n, bytes_len(vm, from))) else { return trap(vm, M) };
            vm.charge_n(n / 4096)?;
            if fbuf == buf {
                if let Some(b) = crate::typed::buf_mut(vm, buf) {
                    b.data.copy_within(q, p.start);
                }
            } else {
                let l = crate::typed::buf_ref(vm, fbuf).map(|b| b.data[q].to_vec()).unwrap_or_default();
                if let Some(b) = crate::typed::buf_mut(vm, buf) {
                    b.data[p].copy_from_slice(&l);
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------- constant expressions and segments

pub fn value_of(vm: &Vm, id: ObjId, e: &[Step]) -> u128 {
    let mut st: Vec<u128> = Vec::new();
    let Some(inst) = inst_of(vm, id) else { return 0 };
    for s in e {
        let v = match *s {
            Step::Put(v) => v,
            Step::Global(i) => {
                let i = i as usize;
                if inst.module.global_open.get(i) == Some(&true) {
                    inst.open.get(i).and_then(|o| global_of(vm, *o)).map_or(0, |g| g.v)
                } else {
                    inst.globals.get(i).copied().unwrap_or(0)
                }
            }
            Step::Func(i) => own_func(inst, id, i) as u128,
            Step::I31 => i31_ref(st.pop().unwrap_or(0) as u32) as u128,
            Step::Math(op) => {
                let (b, a) = (st.pop().unwrap_or(0) as u64, st.pop().unwrap_or(0) as u64);
                let v = match op {
                    0x6a | 0x7c => a.wrapping_add(b),
                    0x6b | 0x7d => a.wrapping_sub(b),
                    _ => a.wrapping_mul(b),
                };
                if op < 0x70 { v as u32 as u128 } else { v as u128 }
            }
        };
        st.push(v);
    }
    st.pop().unwrap_or(0)
}

/// A reference to function `i` of an instance (an imported one: to where it comes from).
pub fn own_func(inst: &Inst, id: ObjId, i: u32) -> u64 {
    match inst.imports.get(i as usize) {
        Some(Import::Func(f)) => *f,
        _ => func_ref(id, i),
    }
}

pub fn segment(vm: &Vm, id: ObjId, items: &Items) -> Vec<u64> {
    match items {
        Items::Funcs(l) => inst_of(vm, id).map(|i| l.iter().map(|f| own_func(i, id, *f)).collect()).unwrap_or_default(),
        Items::Exprs(l) => l.iter().map(|e| value_of(vm, id, e) as u64).collect(),
    }
}
