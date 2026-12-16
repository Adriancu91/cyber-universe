//! WebAssembly: the objects scripts see (the WebAssembly JavaScript Interface). Reading and checking a module is in
//! `module` and `code`, running it in `exec`.

pub mod code;
pub mod exec;
pub mod module;
pub mod simd;
pub mod types;

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use exec::{Global, Import, Inst, Memory, Table, func_parts, global_of, grow_memory, grow_table, inst_mut, inst_of, invoke, memory_of, table_of, trap, type_of};
use module::{GlobalType, Limits, Mode, Module, Out, TableType, What};
use types::*;

/// The data of an object of WebAssembly.
pub enum W {
    Module(Rc<Module>),
    /// Taken out while it runs.
    Instance(Option<Box<Inst>>),
    /// The object scripts see as an instance: the data and the object with the exports.
    Shown { inst: ObjId, exports: ObjId },
    Memory(Memory),
    Table(Table),
    Global(Global),
    Tag(u32),
    /// A thrown exception: its tag and its values.
    Exception { tag: ObjId, values: Vec<u128> },
    /// The function (`exec::func_ref`) behind a function object.
    Func(u64),
}

impl W {
    /// Visits the objects it needs (for the garbage collector).
    pub fn trace(&self, out: &mut Vec<Value>) {
        let mut add = |r: u64| out.extend(exec::ref_object(r).map(Value::Obj));
        match self {
            W::Module(_) | W::Instance(None) | W::Tag(_) => {}
            W::Func(r) => add(*r),
            W::Exception { tag, values } => {
                // (The types say which values are references; a number that looks like one only keeps an object longer.)
                values.iter().for_each(|v| add(*v as u64));
                out.push(Value::Obj(*tag));
            }
            W::Global(g) if matches!(g.ty.ty, VT::Ref { .. }) => add(g.v as u64),
            W::Global(_) => {}
            W::Table(t) => t.items.iter().for_each(|r| add(*r)),
            W::Memory(m) => out.push(Value::Obj(m.buf)),
            W::Shown { inst, exports } => out.extend([Value::Obj(*inst), Value::Obj(*exports)]),
            W::Instance(Some(i)) => {
                for (v, t) in i.globals.iter().zip(&i.module.globals) {
                    if matches!(t.ty, VT::Ref { .. }) {
                        add(*v as u64);
                    }
                }
                i.elems.iter().flatten().for_each(|r| add(*r));
                for f in &i.imports {
                    match f {
                        Import::Func(r) => add(*r),
                        Import::Host(_) => {}
                    }
                }
                out.extend(i.imports.iter().filter_map(|f| if let Import::Host(v) = f { Some(v.clone()) } else { None }));
                out.extend(i.memories.iter().chain(&i.tables).chain(&i.tags).chain(&i.open).chain(i.made.values()).copied().map(Value::Obj));
            }
        }
    }
}

/// The places of the prototypes in `Intrinsics::wasm`.
const MODULE: usize = 0;
const INSTANCE: usize = 1;
const MEMORY: usize = 2;
const TABLE: usize = 3;
const GLOBAL: usize = 4;
const TAG: usize = 5;
const EXCEPTION: usize = 6;
/// The tag of the values thrown by JavaScript (`WebAssembly.JSTag`).
pub const JSTAG: usize = 7;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn make(vm: &mut Vm, proto: usize, w: W) -> ObjId {
    let p = vm.intr.wasm[proto];
    vm.alloc(Object::new(p, Kind::Wasm(Box::new(w))))
}

fn w_of(vm: &Vm, o: ObjId) -> Option<&W> {
    match &vm.obj(o).kind {
        Kind::Wasm(w) => Some(w),
        _ => None,
    }
}

// ---------------------------------------------------------------------- functions

/// The function of a module behind a function object, if it is one.
pub fn func_of(vm: &Vm, o: ObjId) -> Option<u64> {
    match &vm.obj(o).kind {
        Kind::Native { data: Value::Obj(r), .. } => match w_of(vm, *r) {
            Some(W::Func(f)) => Some(*f),
            _ => None,
        },
        _ => None,
    }
}

/// The function object of a function: always the same one.
fn func_object(vm: &mut Vm, f: u64) -> Value {
    let Some((id, i)) = func_parts(f) else { return Value::Null };
    if let Some(o) = inst_of(vm, id).and_then(|x| x.made.get(&i)) {
        return Value::Obj(*o);
    }
    let n = type_of(vm, f).and_then(|t| vm.wasm.types.func_type(t)).map_or(0, |t| t.params.len());
    let rec = vm.alloc(Object::new(None, Kind::Wasm(Box::new(W::Func(f)))));
    let o = vm.make_native(&alloc::format!("{i}"), n as u32, call_export, false);
    if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(o) {
        *data = Value::Obj(rec);
    }
    if let Some(x) = inst_mut(vm, id) {
        x.made.insert(i, o);
    }
    Value::Obj(o)
}

/// Does something that holds values the garbage collector does not see: it does not work meanwhile.
pub fn alone<T>(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> Res<T>) -> Res<T> {
    let base = core::mem::take(&mut vm.gc_base);
    let r = f(vm);
    vm.gc_base = base;
    r
}

/// [[Call]] of an exported function. The garbage collector may work while it runs (`vm::sees_through`): what it holds
/// is in `Store::roots`, and while values are converted the collector is kept away (`alone`).
pub fn call_export(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = vm.current_native.and_then(|o| func_of(vm, o)).unwrap_or(0);
    let Some(ft) = type_of(vm, f).and_then(|t| vm.wasm.types.func_type(t)).cloned() else { return trap(vm, "null function") };
    let bits = alone(vm, |vm| {
        let mut bits = Vec::with_capacity(ft.params.len());
        for (i, t) in ft.params.iter().enumerate() {
            bits.push(from_js(vm, args.get(i).unwrap_or(&Value::Undefined), *t)?);
        }
        Ok(bits)
    })?;
    if ft.results.contains(&VT::V128) {
        return vm.type_error("a vector cannot be given to or taken from JavaScript");
    }
    let out = invoke(vm, f, &bits)?;
    match (&ft.results[..], &out[..]) {
        ([t], [v]) => Ok(to_js(vm, *v, *t)),
        ([], _) => Ok(Value::Undefined),
        (ts, vs) => {
            let l: Vec<Value> = ts.iter().zip(vs).map(|(t, v)| to_js(vm, *v, *t)).collect();
            Ok(Value::Obj(vm.new_array(l)))
        }
    }
}

// ---------------------------------------------------------------------- values

/// ToJSValue.
pub fn to_js(vm: &mut Vm, v: u64, t: VT) -> Value {
    match t {
        VT::I32 => Value::Num(v as u32 as i32 as f64),
        VT::I64 => Value::BigInt(Rc::new(crate::bigint::BigInt::from_i64(v as i64))),
        VT::F32 => Value::Num(f32::from_bits(v as u32) as f64),
        VT::F64 => Value::Num(f64::from_bits(v)),
        _ if exec::is_func(v) => func_object(vm, v),
        _ => vm.wasm.value(v),
    }
}

fn to_u64(vm: &mut Vm, v: &Value) -> Res<u64> {
    let b = crate::builtins::to_bigint(vm, v)?;
    Ok(b.as_uint_n(64, 1 << 20).map_or(0, |b| b.to_u64_sat()))
}

/// ToWebAssemblyValue.
pub fn from_js(vm: &mut Vm, v: &Value, t: VT) -> Res<u64> {
    Ok(match t {
        VT::I32 => to_int32(vm.to_number(v)?) as u32 as u64,
        VT::I64 => to_u64(vm, v)?,
        VT::F32 => (vm.to_number(v)? as f32).to_bits() as u64,
        VT::F64 => vm.to_number(v)?.to_bits(),
        VT::Bot => 0,
        VT::V128 => return vm.type_error("a vector cannot be given to or taken from JavaScript"),
        VT::Ref { null, heap } => {
            if matches!(v, Value::Null) {
                return if null { Ok(0) } else { vm.type_error("null is not allowed here") };
            }
            let top = match heap {
                Heap::Idx(i) if vm.wasm.types.func_type(i).is_some() => Heap::Func,
                h => h,
            };
            match top {
                Heap::Extern => exec::to_ref(vm, v),
                Heap::Func => {
                    let f = if let Value::Obj(o) = v { func_of(vm, *o) } else { None };
                    match f {
                        Some(f) => match heap {
                            Heap::Idx(i) if !type_of(vm, f).is_some_and(|t| vm.wasm.types.sub_idx(t, i)) => return vm.type_error("the function has another type"),
                            _ => f,
                        },
                        None => return vm.type_error("not a WebAssembly function"),
                    }
                }
                Heap::Any | Heap::Eq | Heap::I31 => match v {
                    Value::Num(n) if *n as i32 as f64 == *n && !(*n == 0.0 && n.is_sign_negative()) && (-(1 << 30)..1 << 30).contains(&(*n as i32)) => exec::i31_ref(*n as i32 as u32),
                    v if heap == Heap::Any => exec::to_ref(vm, v),
                    _ => return vm.type_error("the value does not fit the reference type"),
                },
                _ => return vm.type_error("the value does not fit the reference type"),
            }
        }
    })
}

/// The value a global or a table starts with, if none is given.
fn default_of(t: VT) -> u64 {
    if t == EXTERNREF { exec::UNDEFINED } else { 0 }
}

/// An `unsigned long` that must be in range ([EnforceRange]).
fn enforce_u32(vm: &mut Vm, v: &Value) -> Res<u64> {
    let n = vm.to_number(v)?;
    let t = crate::math::FloatExt::trunc(n);
    if !n.is_finite() || !(0.0..=4_294_967_295.0).contains(&t) {
        return vm.type_error("value is out of range");
    }
    Ok(t as u64)
}

/// AddressValueToU64.
fn address(vm: &mut Vm, v: &Value, is64: bool) -> Res<u64> {
    if !is64 {
        return enforce_u32(vm, v);
    }
    let b = crate::builtins::to_bigint(vm, v)?;
    if b.bit_len() > 64 || b.cmp(&crate::bigint::BigInt::zero()) == core::cmp::Ordering::Less {
        return vm.type_error("value is out of range");
    }
    Ok(b.to_u64_sat())
}

fn address_out(v: u64, is64: bool) -> Value {
    if is64 { Value::BigInt(Rc::new(crate::bigint::BigInt::from_u64(v))) } else { Value::Num(v as f64) }
}

/// The bytes of an ArrayBuffer, a SharedArrayBuffer or a view of one.
fn bytes_of(vm: &mut Vm, v: &Value) -> Res<Vec<u8>> {
    let Value::Obj(o) = v else { return vm.type_error("the argument must be an ArrayBuffer or a view of one") };
    let (buf, at, len) = match &vm.obj(*o).kind {
        Kind::ArrayBuffer(b) => (*o, 0, Some(b.len())),
        Kind::TypedArray(v) => (v.buf, v.offset, v.len.map(|n| n * v.ty.size())),
        Kind::DataView(v) => (v.buf, v.offset, v.len),
        _ => return vm.type_error("the argument must be an ArrayBuffer or a view of one"),
    };
    let Some(b) = crate::typed::buf_ref(vm, buf) else { return Ok(Vec::new()) };
    let len = len.unwrap_or(b.len().saturating_sub(at));
    Ok(b.bytes(at, len).unwrap_or_default())
}

/// Reads a module; `who` goes before the message of an error (`WebAssembly.Module(): …`).
fn compile(vm: &mut Vm, bytes: &[u8], who: &str) -> Res<Rc<Module>> {
    vm.may_compile_wasm()?;
    vm.charge_n(bytes.len() as u64 / 16)?;
    match Module::read(bytes, &mut vm.wasm.types) {
        Ok(m) => Ok(Rc::new(m)),
        Err(e) => vm.throw("CompileError", &alloc::format!("{who}: {e}")),
    }
}

/// A tool of the prelude: the copy of a module for the running realm (structured clone), null for anything else.
pub fn copy_module(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(match module_of(vm, &arg(args, 0)) {
        Some(m) => Value::Obj(make(vm, MODULE, W::Module(m))),
        None => Value::Null,
    })
}

fn module_of(vm: &Vm, v: &Value) -> Option<Rc<Module>> {
    match v {
        Value::Obj(o) => match w_of(vm, *o) {
            Some(W::Module(m)) => Some(m.clone()),
            _ => None,
        },
        _ => None,
    }
}

// ---------------------------------------------------------------------- Module

/// The prototype for a new object, from the constructor used.
fn place(vm: &mut Vm, nt: Option<ObjId>, which: usize, name: &str) -> Res<Option<ObjId>> {
    let Some(nt) = nt else {
        let m = alloc::format!("Constructor WebAssembly.{name} requires 'new'");
        return vm.type_error(&m);
    };
    let d = vm.intr.wasm[which];
    vm.proto_from_ctor(nt, d)
}

fn new_module(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, MODULE, "Module")?;
    let b = bytes_of(vm, &arg(args, 0))?;
    let m = compile(vm, &b, "WebAssembly.Module()")?;
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Wasm(Box::new(W::Module(m)))))))
}

fn descriptor(vm: &mut Vm, l: &[(&str, &str)]) -> Value {
    let p = vm.intr.object_proto;
    let o = vm.new_object(p);
    if let Some(x) = vm.obj_mut(o) {
        for (k, v) in l {
            x.props.insert(PropKey::from_str(k), Prop::data(Value::str(v), true, true, true));
        }
    }
    Value::Obj(o)
}

fn module_exports(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(m) = module_of(vm, &arg(args, 0)) else { return vm.type_error("WebAssembly.Module.exports(): the argument must be a WebAssembly.Module") };
    let l = m.exports.iter().map(|(n, k, _)| descriptor(vm, &[("name", n), ("kind", k.name())])).collect();
    Ok(Value::Obj(vm.new_array(l)))
}

fn module_imports(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(m) = module_of(vm, &arg(args, 0)) else { return vm.type_error("WebAssembly.Module.imports(): the argument must be a WebAssembly.Module") };
    let kind = |w: &What| match w {
        What::Func(_) => Out::Func,
        What::Table(_) => Out::Table,
        What::Memory(_) => Out::Memory,
        What::Global(_) => Out::Global,
        What::Tag(_) => Out::Tag,
    };
    let l = m.imports.iter().map(|i| descriptor(vm, &[("module", &i.module), ("name", &i.name), ("kind", kind(&i.what).name())])).collect();
    Ok(Value::Obj(vm.new_array(l)))
}

fn custom_sections(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(m) = module_of(vm, &arg(args, 0)) else { return vm.type_error("WebAssembly.Module.customSections(): the argument must be a WebAssembly.Module") };
    if args.len() < 2 {
        return vm.type_error("WebAssembly.Module.customSections(): 2 arguments required");
    }
    let name = vm.to_string(&arg(args, 1))?;
    let l = m.custom.iter().filter(|c| name.eq_str(&c.0)).map(|c| Value::Obj(crate::typed::bytes_object(vm, c.1.clone()))).collect();
    Ok(Value::Obj(vm.new_array(l)))
}

// ---------------------------------------------------------------------- Instance

fn link<T>(vm: &mut Vm, i: &module::Import, what: &str) -> Res<T> {
    let m = alloc::format!("WebAssembly.Instance(): Import \"{}\" \"{}\": {what}", i.module, i.name);
    vm.throw("LinkError", &m)
}

/// Do the sizes of an imported memory or table fit what the module asks for?
fn fits(have: u64, most: Option<u64>, is64: bool, want: &Limits) -> bool {
    is64 == want.is64 && have >= want.min && want.max.is_none_or(|w| most.is_some_and(|m| m <= w))
}

/// Reads the imports, links, makes the instance and runs its start function. Gives the object scripts see.
fn instantiate(vm: &mut Vm, m: &Rc<Module>, imports: &Value, proto: Option<ObjId>) -> Res<ObjId> {
    let from = match imports {
        Value::Undefined if m.imports.is_empty() => None,
        Value::Obj(o) => Some(*o),
        _ => return vm.type_error("WebAssembly.Instance(): Argument 1 must be an object"),
    };
    let mut x = Inst {
        module: m.clone(),
        imports: Vec::new(),
        memories: Vec::new(),
        tables: Vec::new(),
        tags: Vec::new(),
        globals: Vec::new(),
        open: Vec::new(),
        elems: Vec::new(),
        datas: Vec::new(),
        made: BTreeMap::new(),
    };
    for i in &m.imports {
        let Some(from) = from else { break };
        let o = vm.get(from, &PropKey::from_str(&i.module))?;
        let Value::Obj(o) = o else {
            let m = alloc::format!("WebAssembly.Instance(): Import \"{}\": module is not an object", i.module);
            return vm.type_error(&m);
        };
        let v = vm.get(o, &PropKey::from_str(&i.name))?;
        let id = if let Value::Obj(o) = &v { Some(*o) } else { None };
        match i.what {
            What::Func(t) => {
                if !vm.is_callable(&v) {
                    return link(vm, i, "function import requires a callable");
                }
                match id.and_then(|o| func_of(vm, o)) {
                    Some(f) => {
                        if !type_of(vm, f).is_some_and(|h| vm.wasm.types.sub_idx(h, t)) {
                            return link(vm, i, "imported function does not match the expected type");
                        }
                        x.imports.push(Import::Func(f));
                    }
                    None => x.imports.push(Import::Host(v)),
                }
            }
            What::Global(g) => {
                let given = id.and_then(|o| Some((o, global_of(vm, o)?.ty)));
                let o = match given {
                    Some((o, t)) => {
                        let ok = t.mutable == g.mutable && if g.mutable { t.ty == g.ty } else { vm.wasm.types.sub(t.ty, g.ty) };
                        if !ok {
                            return link(vm, i, "imported global does not match the expected type");
                        }
                        o
                    }
                    None => {
                        let ok = match g.ty {
                            VT::I64 => matches!(v, Value::BigInt(_)),
                            VT::I32 | VT::F32 | VT::F64 => matches!(v, Value::Num(_)),
                            _ => true,
                        };
                        if g.mutable || !ok {
                            return link(vm, i, "global import must be a number, valid reference or WebAssembly.Global object");
                        }
                        let bits = match from_js(vm, &v, g.ty) {
                            Ok(b) => b,
                            Err(e) if vm.fatal.is_some() => return Err(e),
                            Err(_) => return link(vm, i, "the value does not fit the type of the global"),
                        };
                        make(vm, GLOBAL, W::Global(Global { v: bits as u128, ty: g }))
                    }
                };
                x.globals.push(0);
                x.open.push(o);
            }
            What::Memory(l) => {
                let ok = id.filter(|o| memory_of(vm, *o).is_some_and(|h| fits(exec::pages(vm, *o), h.max, h.is64, &l)));
                match ok {
                    Some(o) => x.memories.push(o),
                    None if id.is_some_and(|o| memory_of(vm, o).is_some()) => return link(vm, i, "memory import has an incompatible size"),
                    None => return link(vm, i, "memory import must be a WebAssembly.Memory object"),
                }
            }
            What::Table(t) => {
                let ok = id.filter(|o| table_of(vm, *o).is_some_and(|h| h.ty.elem == t.elem && fits(h.items.len() as u64, h.ty.limits.max, h.ty.limits.is64, &t.limits)));
                match ok {
                    Some(o) => x.tables.push(o),
                    None if id.is_some_and(|o| table_of(vm, o).is_some()) => return link(vm, i, "table import has an incompatible type"),
                    None => return link(vm, i, "table import requires a WebAssembly.Table"),
                }
            }
            What::Tag(t) => match id.filter(|o| matches!(w_of(vm, *o), Some(W::Tag(h)) if *h == t)) {
                Some(o) => x.tags.push(o),
                None => return link(vm, i, "tag import requires a WebAssembly.Tag"),
            },
        }
    }
    for t in &m.tags[x.tags.len()..] {
        let o = make(vm, TAG, W::Tag(*t));
        x.tags.push(o);
    }
    for l in &m.memories[x.memories.len()..] {
        let o = new_memory_object(vm, *l, None)?;
        x.memories.push(o);
    }
    x.datas = m.datas.iter().map(|d| d.bytes.clone()).collect();
    let imported_tables = x.tables.len();
    let id = vm.alloc(Object::new(None, Kind::Wasm(Box::new(W::Instance(Some(Box::new(x)))))));
    // The globals, each able to read those before it.
    let first = m.globals.len() - m.global_init.len();
    for (k, e) in m.global_init.iter().enumerate() {
        let v = exec::value_of(vm, id, e);
        let o = if m.global_open[first + k] { make(vm, GLOBAL, W::Global(Global { v, ty: m.globals[first + k] })) } else { ObjId(u32::MAX) };
        if let Some(x) = inst_mut(vm, id) {
            x.globals.push(v);
            x.open.push(o);
        }
    }
    for k in imported_tables..m.tables.len() {
        let v = m.table_init[k].as_ref().map_or(0, |e| exec::value_of(vm, id, e) as u64);
        let o = new_table_object(vm, m.tables[k], v, None)?;
        if let Some(x) = inst_mut(vm, id) {
            x.tables.push(o);
        }
    }
    let exports = make_exports(vm, id, m);
    let elems: Vec<Vec<u64>> = m.elems.iter().map(|e| exec::segment(vm, id, &e.items)).collect();
    if let Some(x) = inst_mut(vm, id) {
        x.elems = elems;
    }
    for (k, e) in m.elems.iter().enumerate() {
        if let Mode::Active(t, at) = &e.mode {
            let at = exec::value_of(vm, id, at) as u64;
            let t = inst_of(vm, id).and_then(|x| x.tables.get(*t as usize)).copied().unwrap_or(ObjId(0));
            let is64 = table_of(vm, t).is_some_and(|t| t.ty.limits.is64);
            let items = inst_mut(vm, id).map(|x| core::mem::take(&mut x.elems[k])).unwrap_or_default();
            if !exec::table_copy(vm, t, if is64 { at } else { at as u32 as u64 }, &items) {
                return trap(vm, "WebAssembly.Instance(): table initializer is out of bounds");
            }
        } else if matches!(e.mode, Mode::Declared) {
            if let Some(x) = inst_mut(vm, id) {
                x.elems[k] = Vec::new();
            }
        }
    }
    for (k, d) in m.datas.iter().enumerate() {
        if let Mode::Active(mem, at) = &d.mode {
            let at = exec::value_of(vm, id, at) as u64;
            let mem = inst_of(vm, id).and_then(|x| x.memories.get(*mem as usize)).and_then(|o| memory_of(vm, *o)).map(|m| (m.buf, m.is64));
            let Some((buf, is64)) = mem else { continue };
            let at = if is64 { at } else { at as u32 as u64 };
            let n = d.bytes.len() as u64;
            let ok = match crate::typed::buf_mut(vm, buf) {
                Some(b) if at.checked_add(n).is_some_and(|e| e <= b.data.len() as u64) => {
                    b.data[at as usize..(at + n) as usize].copy_from_slice(&d.bytes);
                    true
                }
                _ => false,
            };
            if !ok {
                return trap(vm, "WebAssembly.Instance(): data segment is out of bounds");
            }
            if let Some(x) = inst_mut(vm, id) {
                x.datas[k] = Rc::new([]);
            }
        }
    }
    if let Some(f) = m.start {
        let f = inst_of(vm, id).map_or(0, |x| exec::own_func(x, id, f));
        match func_parts(f).and_then(|(o, i)| Some((o, i, inst_of(vm, o)?.imports.get(i as usize).is_some()))) {
            Some(_) => invoke(vm, f, &[])?,
            None => return trap(vm, "null function"),
        };
    }
    Ok(vm.alloc(Object::new(proto, Kind::Wasm(Box::new(W::Shown { inst: id, exports })))))
}

/// The object with what the instance exports.
fn make_exports(vm: &mut Vm, id: ObjId, m: &Module) -> ObjId {
    let o = vm.new_object(None);
    for (name, k, i) in &m.exports {
        let n = *i as usize;
        let v = match k {
            Out::Func => {
                let f = inst_of(vm, id).map_or(0, |x| exec::own_func(x, id, *i));
                func_object(vm, f)
            }
            Out::Table => inst_of(vm, id).and_then(|x| x.tables.get(n).copied()).map_or(Value::Undefined, Value::Obj),
            Out::Memory => inst_of(vm, id).and_then(|x| x.memories.get(n).copied()).map_or(Value::Undefined, Value::Obj),
            Out::Global => inst_of(vm, id).and_then(|x| x.open.get(n).copied()).map_or(Value::Undefined, Value::Obj),
            Out::Tag => inst_of(vm, id).and_then(|x| x.tags.get(n).copied()).map_or(Value::Undefined, Value::Obj),
        };
        if let Some(x) = vm.obj_mut(o) {
            x.props.insert(PropKey::from_str(name), Prop::data(v, false, true, false));
        }
    }
    if let Some(x) = vm.obj_mut(o) {
        x.extensible = false;
    }
    o
}

fn new_instance(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, INSTANCE, "Instance")?;
    let Some(m) = module_of(vm, &arg(args, 0)) else { return vm.type_error("WebAssembly.Instance(): Argument 0 must be a WebAssembly.Module") };
    let imports = arg(args, 1);
    if !matches!(imports, Value::Undefined | Value::Obj(_)) {
        return vm.type_error("WebAssembly.Instance(): Argument 1 must be an object");
    }
    Ok(Value::Obj(instantiate(vm, &m, &imports, p)?))
}

fn instance_exports(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(o) = t {
        if let Some(W::Shown { exports, .. }) = w_of(vm, o) {
            return Ok(Value::Obj(*exports));
        }
    }
    vm.type_error("WebAssembly.Instance.exports: Receiver is not a WebAssembly.Instance")
}

// ---------------------------------------------------------------------- Memory

fn new_memory_object(vm: &mut Vm, l: Limits, proto: Option<ObjId>) -> Res<ObjId> {
    if l.min > exec::most_pages(vm) {
        return vm.throw("RangeError", "WebAssembly.Memory(): could not allocate memory");
    }
    let buf = crate::typed::new_buffer(vm, l.min as f64 * 65536.0)?;
    exec::lock(vm, buf);
    let o = make(vm, MEMORY, W::Memory(Memory { buf, max: l.max, is64: l.is64 }));
    if let (Some(p), Some(x)) = (proto, vm.obj_mut(o)) {
        x.proto = Some(p);
    }
    Ok(o)
}

fn option(vm: &mut Vm, d: &Value, name: &'static str, who: &str) -> Res<Value> {
    match d {
        Value::Obj(o) => vm.get(*o, &vm.key(name)),
        _ => {
            let m = alloc::format!("{who}: Argument 0 must be a descriptor");
            vm.type_error(&m)
        }
    }
}

/// `initial` (or `minimum`), `maximum` and `address` of a descriptor; `shared` for a memory.
fn size_options(vm: &mut Vm, d: &Value, who: &str) -> Res<(Limits, bool)> {
    let a = option(vm, d, "address", who)?;
    let is64 = if a.is_undefined() {
        false
    } else {
        let s = vm.to_string(&a)?;
        if !s.eq_str("i32") && !s.eq_str("i64") {
            return vm.type_error("address must be \"i32\" or \"i64\"");
        }
        s.eq_str("i64")
    };
    let read = |vm: &mut Vm, name: &'static str| -> Res<Option<u64>> {
        let v = option(vm, d, name, who)?;
        if v.is_undefined() { Ok(None) } else { address(vm, &v, is64).map(Some) }
    };
    let initial = read(vm, "initial")?;
    let max = read(vm, "maximum")?;
    let minimum = read(vm, "minimum")?;
    let shared = option(vm, d, "shared", who)?;
    let shared = vm.to_boolean(&shared);
    let min = match (initial, minimum) {
        (Some(_), Some(_)) => return vm.type_error("only one of 'initial' and 'minimum' may be given"),
        (Some(v), None) | (None, Some(v)) => v,
        _ => {
            let m = alloc::format!("{who}: Property 'initial' is required");
            return vm.type_error(&m);
        }
    };
    if max.is_some_and(|m| m < min) {
        return vm.throw("RangeError", "the maximum is smaller than the initial size");
    }
    Ok((Limits { min, max, is64 }, shared))
}

fn new_memory(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, MEMORY, "Memory")?;
    let (l, shared) = size_options(vm, &arg(args, 0), "WebAssembly.Memory()")?;
    if l.min.max(l.max.unwrap_or(0)) > if l.is64 { 1 << 48 } else { 65536 } {
        return vm.throw("RangeError", "WebAssembly.Memory(): the size is above the upper bound");
    }
    if shared {
        if l.max.is_none() {
            return vm.type_error("WebAssembly.Memory(): a shared memory must have a maximum");
        }
        return vm.throw("RangeError", "WebAssembly.Memory(): shared memory is not supported yet");
    }
    Ok(Value::Obj(new_memory_object(vm, l, p)?))
}

fn this_memory(vm: &mut Vm, t: &Value) -> Res<ObjId> {
    match t {
        Value::Obj(o) if memory_of(vm, *o).is_some() => Ok(*o),
        _ => vm.type_error("Receiver is not a WebAssembly.Memory"),
    }
}

fn memory_grow(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_memory(vm, &t)?;
    let is64 = memory_of(vm, o).is_some_and(|m| m.is64);
    let by = address(vm, &arg(args, 0), is64)?;
    vm.charge_n(exec::pages(vm, o) * 16)?;
    match grow_memory(vm, o, by) {
        Some(old) => Ok(address_out(old, is64)),
        None => vm.throw("RangeError", "WebAssembly.Memory.grow(): Maximum memory size exceeded"),
    }
}

fn memory_buffer(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_memory(vm, &t)?;
    Ok(memory_of(vm, o).map_or(Value::Undefined, |m| Value::Obj(m.buf)))
}

/// The buffer of a memory, made anew as one of a fixed length or one that follows the memory.
fn other_buffer(vm: &mut Vm, t: Value, resizable: bool) -> Res<Value> {
    let o = this_memory(vm, &t)?;
    let Some((buf, max)) = memory_of(vm, o).map(|m| (m.buf, m.max)) else { return Ok(Value::Undefined) };
    let Some(b) = crate::typed::buf_mut(vm, buf) else { return Ok(Value::Undefined) };
    if b.max.is_some() == resizable {
        return Ok(Value::Obj(buf));
    }
    if resizable && max.is_none() {
        return vm.type_error("the memory must have a maximum size");
    }
    let data = core::mem::take(&mut b.data);
    b.detached = true;
    b.locked = false;
    b.max = None;
    let new = crate::typed::bytes_object(vm, data);
    exec::lock(vm, new);
    if let (true, Some(b)) = (resizable, crate::typed::buf_mut(vm, new)) {
        b.max = max.map(|m| m.min(65536) as usize * 65536);
    }
    exec::set_buffer(vm, o, new);
    Ok(Value::Obj(new))
}

fn fixed_buffer(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    other_buffer(vm, t, false)
}

fn resizable_buffer(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    other_buffer(vm, t, true)
}

// ---------------------------------------------------------------------- Table

fn new_table_object(vm: &mut Vm, ty: TableType, v: u64, proto: Option<ObjId>) -> Res<ObjId> {
    if ty.limits.min > exec::MOST_ITEMS {
        return vm.throw("RangeError", "WebAssembly.Table(): could not allocate the table");
    }
    vm.charge_n(ty.limits.min / 256)?;
    let o = make(vm, TABLE, W::Table(Table { items: alloc::vec![v; ty.limits.min as usize], ty }));
    if let (Some(p), Some(x)) = (proto, vm.obj_mut(o)) {
        x.proto = Some(p);
    }
    Ok(o)
}

fn new_table(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, TABLE, "Table")?;
    let d = arg(args, 0);
    let who = "WebAssembly.Table()";
    let e = option(vm, &d, "element", who)?;
    if e.is_undefined() {
        return vm.type_error("WebAssembly.Table(): Property 'element' is required");
    }
    let elem = match ref_kind(vm, &e)? {
        Some(t) => t,
        None => return vm.type_error("WebAssembly.Table(): Descriptor property 'element' must be a WebAssembly reference type"),
    };
    let (limits, _) = size_options(vm, &d, who)?;
    let v = if args.len() < 2 { default_of(elem) } else { from_js(vm, &args[1], elem)? };
    Ok(Value::Obj(new_table_object(vm, TableType { elem, limits }, v, p)?))
}

fn ref_kind(vm: &mut Vm, v: &Value) -> Res<Option<VT>> {
    let s = vm.to_string(v)?;
    Ok(match s.to_rust().as_str() {
        "anyfunc" | "funcref" => Some(FUNCREF),
        "externref" => Some(EXTERNREF),
        _ => None,
    })
}

fn this_table(vm: &mut Vm, t: &Value) -> Res<(ObjId, TableType, u64)> {
    if let Value::Obj(o) = t {
        if let Some(t) = table_of(vm, *o) {
            return Ok((*o, t.ty, t.items.len() as u64));
        }
    }
    vm.type_error("Receiver is not a WebAssembly.Table")
}

fn table_get(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, ty, _) = this_table(vm, &t)?;
    let i = address(vm, &arg(args, 0), ty.limits.is64)?;
    match table_of(vm, o).and_then(|t| t.items.get(usize::try_from(i).ok()?)).copied() {
        Some(v) => Ok(to_js(vm, v, ty.elem)),
        None => vm.throw("RangeError", "WebAssembly.Table.get(): invalid address"),
    }
}

fn table_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, ty, _) = this_table(vm, &t)?;
    let i = address(vm, &arg(args, 0), ty.limits.is64)?;
    let v = if args.len() < 2 { default_of(ty.elem) } else { from_js(vm, &args[1], ty.elem)? };
    if !exec::table_copy(vm, o, i, &[v]) {
        return vm.throw("RangeError", "WebAssembly.Table.set(): invalid address");
    }
    Ok(Value::Undefined)
}

fn table_grow(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, ty, _) = this_table(vm, &t)?;
    let by = address(vm, &arg(args, 0), ty.limits.is64)?;
    let v = if args.len() < 2 { default_of(ty.elem) } else { from_js(vm, &args[1], ty.elem)? };
    match grow_table(vm, o, by, v) {
        Some(old) => Ok(address_out(old, ty.limits.is64)),
        None => vm.throw("RangeError", "WebAssembly.Table.grow(): failed to grow table"),
    }
}

fn table_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, ty, n) = this_table(vm, &t)?;
    Ok(address_out(n, ty.limits.is64))
}

// ---------------------------------------------------------------------- Global, Tag

fn value_type(vm: &mut Vm, v: &Value) -> Res<VT> {
    let s = vm.to_string(v)?;
    Ok(match s.to_rust().as_str() {
        "i32" => VT::I32,
        "i64" => VT::I64,
        "f32" => VT::F32,
        "f64" => VT::F64,
        "anyfunc" | "funcref" => FUNCREF,
        "externref" => EXTERNREF,
        "v128" => VT::V128,
        _ => return vm.type_error("not a WebAssembly value type"),
    })
}

fn new_global(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, GLOBAL, "Global")?;
    let d = arg(args, 0);
    let who = "WebAssembly.Global()";
    let mutable = option(vm, &d, "mutable", who)?;
    let mutable = vm.to_boolean(&mutable);
    let t = option(vm, &d, "value", who)?;
    let ty = value_type(vm, &t)?;
    let v = arg(args, 1);
    let v = if v.is_undefined() && (args.len() < 2 || !ty.is_ref()) { default_of(ty) } else { from_js(vm, &v, ty)? };
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Wasm(Box::new(W::Global(Global { v: v as u128, ty: GlobalType { ty, mutable } })))))))
}

fn global_value(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(o) = t {
        if let Some((v, t)) = global_of(vm, o).map(|g| (g.v, g.ty.ty)) {
            if t == VT::V128 {
                return vm.type_error("a vector cannot be given to or taken from JavaScript");
            }
            return Ok(to_js(vm, v as u64, t));
        }
    }
    vm.type_error("Receiver is not a WebAssembly.Global")
}

fn set_global_value(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let g = if let Value::Obj(o) = t { global_of(vm, o).map(|g| (o, g.ty)) } else { None };
    let Some((o, ty)) = g else { return vm.type_error("Receiver is not a WebAssembly.Global") };
    if args.is_empty() {
        return vm.type_error("1 argument required");
    }
    if !ty.mutable {
        return vm.type_error("set WebAssembly.Global.value: Can't set the value of an immutable global.");
    }
    let v = from_js(vm, &args[0], ty.ty)?;
    if let Some(g) = exec::global_mut(vm, o) {
        g.v = v as u128;
    }
    Ok(Value::Undefined)
}

fn new_tag(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, TAG, "Tag")?;
    let l = option(vm, &arg(args, 0), "parameters", "WebAssembly.Tag()")?;
    if !matches!(l, Value::Obj(_)) {
        return vm.type_error("WebAssembly.Tag(): Argument 0 must be a tag type with 'parameters'");
    }
    let mut params = Vec::new();
    for v in vm.iterate_to_vec(&l)? {
        params.push(value_type(vm, &v)?);
    }
    let t = vm.wasm.types.func(FuncType { params, results: Vec::new() });
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Wasm(Box::new(W::Tag(t)))))))
}

// ---------------------------------------------------------------------- Exception

pub fn tag_type(vm: &Vm, tag: ObjId) -> Option<Rc<FuncType>> {
    match w_of(vm, tag) {
        Some(W::Tag(t)) => vm.wasm.types.func_type(*t).cloned(),
        _ => None,
    }
}

pub fn new_exception(vm: &mut Vm, tag: ObjId, values: Vec<u128>) -> ObjId {
    make(vm, EXCEPTION, W::Exception { tag, values })
}

pub fn exception_of(vm: &Vm, o: ObjId) -> Option<(ObjId, Vec<u128>)> {
    match w_of(vm, o) {
        Some(W::Exception { tag, values }) => Some((*tag, values.clone())),
        _ => None,
    }
}

fn tag_argument(vm: &mut Vm, v: &Value) -> Res<(ObjId, Rc<FuncType>)> {
    if let Value::Obj(o) = v {
        if let Some(t) = tag_type(vm, *o) {
            return Ok((*o, t));
        }
    }
    vm.type_error("Argument 0 must be a WebAssembly.Tag")
}

fn construct_exception(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let p = place(vm, nt, EXCEPTION, "Exception")?;
    let (tag, t) = tag_argument(vm, &arg(args, 0))?;
    if vm.intr.wasm[JSTAG] == Some(tag) {
        return vm.type_error("WebAssembly.Exception(): the tag of JavaScript cannot be used here");
    }
    if !matches!(arg(args, 1), Value::Obj(_)) {
        return vm.type_error("WebAssembly.Exception(): Argument 1 must be iterable");
    }
    let l = vm.iterate_to_vec(&arg(args, 1))?;
    if l.len() != t.params.len() {
        return vm.type_error("WebAssembly.Exception(): the number of values does not match the tag");
    }
    let mut values = Vec::with_capacity(l.len());
    for (v, t) in l.iter().zip(&t.params) {
        values.push(from_js(vm, v, *t)? as u128);
    }
    let options = arg(args, 2);
    let stack = if let Value::Obj(o) = options { vm.get(o, &PropKey::from_str("traceStack"))? } else { Value::Undefined };
    let o = vm.alloc(Object::new(p, Kind::Wasm(Box::new(W::Exception { tag, values }))));
    if vm.to_boolean(&stack) {
        // (The text of an error made here; it stays with the object, out of sight.)
        if let Value::Obj(e) = vm.make_error("Error", "") {
            let text = vm.stack_text(e)?;
            if let Some(x) = vm.obj_mut(o) {
                x.props.insert(PropKey::from_str("stack"), Prop::data(Value::str(&text), false, false, true));
            }
        }
    }
    Ok(Value::Obj(o))
}

fn this_exception(vm: &mut Vm, t: &Value) -> Res<(ObjId, Vec<u128>)> {
    let x = if let Value::Obj(o) = t { exception_of(vm, *o) } else { None };
    match x {
        Some(x) => Ok(x),
        None => vm.type_error("Receiver is not a WebAssembly.Exception"),
    }
}

fn exception_is(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (tag, _) = this_exception(vm, &t)?;
    let (other, _) = tag_argument(vm, &arg(args, 0))?;
    Ok(Value::Bool(tag == other))
}

fn exception_value(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (tag, values) = this_exception(vm, &t)?;
    if args.len() < 2 {
        return vm.type_error("WebAssembly.Exception.getArg(): 2 arguments required");
    }
    let (other, ft) = tag_argument(vm, &args[0])?;
    let n = vm.to_number(&args[1])?;
    if tag != other {
        return vm.type_error("WebAssembly.Exception.getArg(): the exception has another tag");
    }
    let i = if n >= 0.0 && n < values.len() as f64 { n as usize } else { usize::MAX };
    match (values.get(i), ft.params.get(i)) {
        (Some(_), Some(VT::V128)) => vm.type_error("a vector cannot be given to or taken from JavaScript"),
        (Some(v), Some(t)) => Ok(to_js(vm, *v as u64, *t)),
        _ => vm.throw("RangeError", "WebAssembly.Exception.getArg(): no such value"),
    }
}

fn exception_stack(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    this_exception(vm, &t)?;
    Ok(Value::Undefined)
}

fn js_tag(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(vm.intr.wasm[JSTAG].map_or(Value::Undefined, Value::Obj))
}

// ---------------------------------------------------------------------- the functions of the namespace

fn validate(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = bytes_of(vm, &arg(args, 0))?;
    vm.charge_n(b.len() as u64 / 16)?;
    Ok(Value::Bool(Module::read(&b, &mut vm.wasm.types).is_ok()))
}

/// A promise settled with the outcome.
fn settled(vm: &mut Vm, r: Res<Value>) -> Res<Value> {
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    match r {
        Ok(v) => crate::promise::resolve_promise(vm, p, v)?,
        Err(e) if vm.fatal.is_some() => return Err(e),
        Err(e) => crate::promise::reject_promise(vm, p, e),
    }
    Ok(Value::Obj(p))
}

fn compile_module(vm: &mut Vm, v: &Value, who: &str) -> Res<Value> {
    let b = bytes_of(vm, v)?;
    let m = compile(vm, &b, who)?;
    Ok(Value::Obj(make(vm, MODULE, W::Module(m))))
}

fn compile_later(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = compile_module(vm, &arg(args, 0), "WebAssembly.compile()");
    settled(vm, r)
}

fn instantiate_later(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (what, imports) = (arg(args, 0), arg(args, 1));
    if !matches!(imports, Value::Undefined | Value::Obj(_)) {
        let e = vm.type_error("WebAssembly.instantiate(): Argument 1 must be an object");
        return settled(vm, e);
    }
    if let Some(m) = module_of(vm, &what) {
        let p = vm.intr.wasm[INSTANCE];
        let r = instantiate(vm, &m, &imports, p).map(Value::Obj);
        return settled(vm, r);
    }
    let r = compile_module(vm, &what, "WebAssembly.instantiate()");
    let first = settled(vm, r)?;
    // The imports are looked at only after the module is ready.
    let then = vm.make_native("", 1, finish, false);
    if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(then) {
        *data = imports;
    }
    crate::promise::promise_then(vm, first, &[Value::Obj(then)], None)
}

fn finish(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let imports = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data, .. }) => data.clone(),
        _ => Value::Undefined,
    };
    let module = arg(args, 0);
    let Some(m) = module_of(vm, &module) else { return vm.type_error("not a WebAssembly.Module") };
    let p = vm.intr.wasm[INSTANCE];
    let i = instantiate(vm, &m, &imports, p)?;
    let op = vm.intr.object_proto;
    let o = vm.new_object(op);
    if let Some(x) = vm.obj_mut(o) {
        x.props.insert(PropKey::from_str("module"), Prop::data(module, true, true, true));
        x.props.insert(PropKey::from_str("instance"), Prop::data(Value::Obj(i), true, true, true));
    }
    Ok(Value::Obj(o))
}

// ---------------------------------------------------------------------- setup

type F = NativeFn;

fn put(vm: &mut Vm, o: ObjId, k: PropKey, v: Value, w: bool, e: bool, c: bool) {
    if let Some(x) = vm.obj_mut(o) {
        x.props.insert(k, Prop::data(v, w, e, c));
    }
}

fn methods(vm: &mut Vm, o: ObjId, l: &[(&str, u32, F)]) {
    for (name, n, f) in l {
        let m = vm.make_native(name, *n, *f, false);
        put(vm, o, PropKey::from_str(name), Value::Obj(m), true, true, true);
    }
}

fn attribute(vm: &mut Vm, o: ObjId, name: &str, get: F, set: Option<F>) {
    let g = vm.make_native(&alloc::format!("get {name}"), 0, get, false);
    let s = set.map(|f| vm.make_native(&alloc::format!("set {name}"), 1, f, false));
    if let Some(x) = vm.obj_mut(o) {
        x.props.insert(PropKey::from_str(name), Prop { slot: Slot::Accessor { get: Some(g), set: s }, writable: false, enumerable: true, configurable: true });
    }
}

pub fn setup(vm: &mut Vm) {
    let op = vm.intr.object_proto;
    let ns = vm.new_object(op);
    let g = vm.global;
    put(vm, g, PropKey::from_str("WebAssembly"), Value::Obj(ns), true, false, true);
    let tag = PropKey::Sym(vm.wk.to_string_tag);
    put(vm, ns, tag.clone(), Value::str("WebAssembly"), false, false, true);
    methods(vm, ns, &[("compile", 1, compile_later), ("instantiate", 1, instantiate_later), ("validate", 1, validate)]);
    let classes: [(&str, F); 7] = [("Module", new_module), ("Instance", new_instance), ("Memory", new_memory), ("Table", new_table), ("Global", new_global), ("Tag", new_tag), ("Exception", construct_exception)];
    for (i, (name, f)) in classes.into_iter().enumerate() {
        let p = vm.new_object(op);
        vm.intr.wasm[i] = Some(p);
        let c = vm.make_native(name, if i == EXCEPTION { 2 } else { 1 }, f, true);
        put(vm, c, PropKey::from_str("prototype"), Value::Obj(p), false, false, false);
        put(vm, p, PropKey::from_str("constructor"), Value::Obj(c), true, false, true);
        put(vm, p, tag.clone(), Value::str(&alloc::format!("WebAssembly.{name}")), false, false, true);
        put(vm, ns, PropKey::from_str(name), Value::Obj(c), true, false, true);
        match i {
            MODULE => methods(vm, c, &[("exports", 1, module_exports), ("imports", 1, module_imports), ("customSections", 2, custom_sections)]),
            INSTANCE => attribute(vm, p, "exports", instance_exports, None),
            MEMORY => {
                methods(vm, p, &[("grow", 1, memory_grow), ("toFixedLengthBuffer", 0, fixed_buffer), ("toResizableBuffer", 0, resizable_buffer)]);
                attribute(vm, p, "buffer", memory_buffer, None);
            }
            TABLE => {
                methods(vm, p, &[("grow", 1, table_grow), ("get", 1, table_get), ("set", 1, table_set)]);
                attribute(vm, p, "length", table_length, None);
            }
            GLOBAL => {
                methods(vm, p, &[("valueOf", 0, global_value)]);
                attribute(vm, p, "value", global_value, Some(set_global_value));
            }
            EXCEPTION => {
                methods(vm, p, &[("getArg", 2, exception_value), ("is", 1, exception_is)]);
                attribute(vm, p, "stack", exception_stack, None);
            }
            _ => {}
        }
    }
    let t = vm.wasm.types.func(FuncType { params: alloc::vec![EXTERNREF], results: Vec::new() });
    vm.intr.wasm[JSTAG] = Some(make(vm, TAG, W::Tag(t)));
    attribute(vm, ns, "JSTag", js_tag, None);
    crate::builtins::error_classes(vm, ns, &["CompileError", "LinkError", "RuntimeError"]);
}
