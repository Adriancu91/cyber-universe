//! Binary data (ECMA-262 25.1 - 25.3 and 23.2): ArrayBuffer (fixed-length and resizable), SharedArrayBuffer
//! (one agent: no other thread ever sees it), the TypedArray exotic objects with %TypedArray% and the twelve
//! concrete constructors, and DataView.
//!
//! A buffer keeps its bytes inline (`Kind::ArrayBuffer`). Views (`Kind::TypedArray`, `Kind::DataView`) hold the
//! buffer's id, a byte offset and a length (`None` = tracks the length of a resizable buffer). The engine is one
//! little-endian agent.

use crate::bigint::BigInt;
use crate::object::*;
use crate::shared::SharedBlock;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

// ---------------------------------------------------------------------- element types (table 71)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    I8,
    U8,
    U8C,
    I16,
    U16,
    I32,
    U32,
    F16,
    F32,
    F64,
    BI64,
    BU64,
}

pub const ALL: [Ty; 12] = [Ty::I8, Ty::U8, Ty::U8C, Ty::I16, Ty::U16, Ty::I32, Ty::U32, Ty::F16, Ty::F32, Ty::F64, Ty::BI64, Ty::BU64];

impl Ty {
    pub fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 | Ty::U8C => 1,
            Ty::I16 | Ty::U16 | Ty::F16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 | Ty::BI64 | Ty::BU64 => 8,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Ty::I8 => "Int8Array",
            Ty::U8 => "Uint8Array",
            Ty::U8C => "Uint8ClampedArray",
            Ty::I16 => "Int16Array",
            Ty::U16 => "Uint16Array",
            Ty::I32 => "Int32Array",
            Ty::U32 => "Uint32Array",
            Ty::F16 => "Float16Array",
            Ty::F32 => "Float32Array",
            Ty::F64 => "Float64Array",
            Ty::BI64 => "BigInt64Array",
            Ty::BU64 => "BigUint64Array",
        }
    }
    pub fn is_big(self) -> bool {
        matches!(self, Ty::BI64 | Ty::BU64)
    }
    pub fn idx(self) -> usize {
        ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// The data of an ArrayBuffer / SharedArrayBuffer.
pub struct Buf {
    /// The bytes, when not shared.
    pub data: Vec<u8>,
    /// The bytes of a SharedArrayBuffer.
    pub mem: Option<SharedBlock>,
    pub detached: bool,
    /// [[ArrayBufferMaxByteLength]]: present for resizable / growable buffers.
    pub max: Option<usize>,
    /// An immutable ArrayBuffer (proposal): never written, resized or detached.
    pub immutable: bool,
    /// The bytes of a WebAssembly memory: not to be detached or resized by scripts.
    pub locked: bool,
}

impl Buf {
    pub fn shared(&self) -> bool {
        self.mem.is_some()
    }
    pub fn len(&self) -> usize {
        self.mem.as_ref().map_or(self.data.len(), |m| m.len())
    }
    /// Copies bytes out; false if out of range.
    pub fn read(&self, at: usize, out: &mut [u8]) -> bool {
        if let Some(m) = &self.mem {
            return m.read(at, out);
        }
        match self.data.get(at..at.saturating_add(out.len())) {
            Some(s) => {
                out.copy_from_slice(s);
                true
            }
            None => false,
        }
    }
    /// Copies bytes in; false if out of range.
    pub fn write(&mut self, at: usize, bytes: &[u8]) -> bool {
        if let Some(m) = &self.mem {
            return m.write(at, bytes);
        }
        match self.data.get_mut(at..at.saturating_add(bytes.len())) {
            Some(d) => {
                d.copy_from_slice(bytes);
                true
            }
            None => false,
        }
    }
    /// A copy of `n` bytes from `at`; None if out of range.
    pub fn bytes(&self, at: usize, n: usize) -> Option<Vec<u8>> {
        if at.checked_add(n)? > self.len() {
            return None;
        }
        let mut out = vec![0; n];
        self.read(at, &mut out).then_some(out)
    }
}

/// A TypedArray or DataView: the viewed buffer, byte offset and length (elements for a TypedArray, bytes for a
/// DataView; `None` = auto, tracking a resizable buffer).
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub ty: Ty,
    pub buf: ObjId,
    pub offset: usize,
    pub len: Option<usize>,
}

// ---------------------------------------------------------------------- numbers <-> bytes

/// IEEE 754 binary16 from a Number, rounding ties to even (directly from the f64: no double rounding).
pub fn f64_to_f16(x: f64) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    if x.is_nan() {
        return sign | 0x7e00;
    }
    let a = x.abs();
    if a.is_infinite() {
        return sign | 0x7c00;
    }
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    if raw_exp == 0 {
        return sign; // f64 subnormals and zeros are far below the f16 range
    }
    let mut exp = raw_exp - 1023;
    let mant = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    if exp >= -14 {
        let mut q = mant >> 42;
        let r = mant & ((1u64 << 42) - 1);
        let half = 1u64 << 41;
        if r > half || (r == half && q & 1 == 1) {
            q += 1;
        }
        if q == 1 << 11 {
            q >>= 1;
            exp += 1;
        }
        if exp > 15 {
            return sign | 0x7c00;
        }
        return sign | (((exp + 15) as u16) << 10) | (q as u16 & 0x3ff);
    }
    let s = (28 - exp) as u32; // >= 43
    if s >= 64 {
        return sign;
    }
    let mut q = mant >> s;
    let r = mant & ((1u64 << s) - 1);
    let half = 1u64 << (s - 1);
    if r > half || (r == half && q & 1 == 1) {
        q += 1;
    }
    sign | q as u16
}

pub fn f16_to_f64(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f64;
    if e == 0 {
        return sign * m * pow2(-24);
    }
    if e == 31 {
        return if m == 0.0 { sign * f64::INFINITY } else { f64::NAN };
    }
    sign * (1.0 + m / 1024.0) * pow2(e - 15)
}

fn pow2(e: i32) -> f64 {
    f64::from_bits(((e + 1023) as u64) << 52)
}

/// ToUint8Clamp (7.1.12).
fn to_uint8_clamp(n: f64) -> u8 {
    if n.is_nan() || n <= 0.0 {
        return 0;
    }
    if n >= 255.0 {
        return 255;
    }
    let f = crate::math::FloatExt::floor(n);
    if f + 0.5 < n {
        return (f + 1.0) as u8;
    }
    if n < f + 0.5 {
        return f as u8;
    }
    let fi = f as u8;
    if fi % 2 == 0 { fi } else { fi + 1 }
}

fn bigint_to_u64(b: &BigInt) -> u64 {
    match b.as_uint_n(64, 1 << 22) {
        Some(x) => x.to_u64_sat(),
        None => 0,
    }
}

/// NumericToRawBytes, little-endian. `v` is a Number or a BigInt matching the type.
fn encode(ty: Ty, v: &Value) -> [u8; 8] {
    let n = match v {
        Value::Num(n) => *n,
        _ => 0.0,
    };
    let mut out = [0u8; 8];
    match ty {
        Ty::I8 | Ty::U8 => out[0] = to_uint32(n) as u8,
        Ty::U8C => out[0] = to_uint8_clamp(n),
        Ty::I16 | Ty::U16 => out[..2].copy_from_slice(&(to_uint32(n) as u16).to_le_bytes()),
        Ty::I32 | Ty::U32 => out[..4].copy_from_slice(&to_uint32(n).to_le_bytes()),
        Ty::F16 => out[..2].copy_from_slice(&f64_to_f16(n).to_le_bytes()),
        Ty::F32 => out[..4].copy_from_slice(&(n as f32).to_bits().to_le_bytes()),
        Ty::F64 => out.copy_from_slice(&n.to_bits().to_le_bytes()),
        Ty::BI64 | Ty::BU64 => {
            let b = match v {
                Value::BigInt(b) => bigint_to_u64(b),
                _ => 0,
            };
            out.copy_from_slice(&b.to_le_bytes());
        }
    }
    out
}

/// RawBytesToNumeric, little-endian.
fn decode(ty: Ty, b: &[u8]) -> Value {
    let g = |i: usize| b.get(i).copied().unwrap_or(0);
    let u16v = || u16::from_le_bytes([g(0), g(1)]);
    let u32v = || u32::from_le_bytes([g(0), g(1), g(2), g(3)]);
    let u64v = || u64::from_le_bytes([g(0), g(1), g(2), g(3), g(4), g(5), g(6), g(7)]);
    match ty {
        Ty::I8 => Value::Num(g(0) as i8 as f64),
        Ty::U8 | Ty::U8C => Value::Num(g(0) as f64),
        Ty::I16 => Value::Num(u16v() as i16 as f64),
        Ty::U16 => Value::Num(u16v() as f64),
        Ty::I32 => Value::Num(u32v() as i32 as f64),
        Ty::U32 => Value::Num(u32v() as f64),
        Ty::F16 => Value::Num(f16_to_f64(u16v())),
        Ty::F32 => Value::Num(f32::from_bits(u32v()) as f64),
        Ty::F64 => Value::Num(f64::from_bits(u64v())),
        Ty::BI64 => Value::BigInt(Rc::new(BigInt::from_i64(u64v() as i64))),
        Ty::BU64 => Value::BigInt(Rc::new(BigInt::from_u64(u64v()))),
    }
}

// ---------------------------------------------------------------------- buffers

pub fn buf_ref(vm: &Vm, b: ObjId) -> Option<&Buf> {
    match &vm.obj(b).kind {
        Kind::ArrayBuffer(x) => Some(x),
        _ => None,
    }
}

pub(crate) fn buf_mut(vm: &mut Vm, b: ObjId) -> Option<&mut Buf> {
    match &mut vm.obj_mut(b)?.kind {
        Kind::ArrayBuffer(x) => Some(x),
        _ => None,
    }
}

/// Byte length of a buffer, None when detached.
pub fn buf_len(vm: &Vm, b: ObjId) -> Option<usize> {
    let x = buf_ref(vm, b)?;
    if x.detached { None } else { Some(x.len()) }
}

fn is_detached(vm: &Vm, b: ObjId) -> bool {
    buf_ref(vm, b).is_none_or(|x| x.detached)
}

fn is_fixed(vm: &Vm, b: ObjId) -> bool {
    buf_ref(vm, b).is_none_or(|x| x.max.is_none())
}

pub fn is_immutable(vm: &Vm, b: ObjId) -> bool {
    buf_ref(vm, b).is_some_and(|x| x.immutable)
}

fn is_shared(vm: &Vm, b: ObjId) -> bool {
    buf_ref(vm, b).is_some_and(|x| x.shared())
}

/// Reads a value of type `ty` at `byte` (GetValueFromBuffer); undefined if out of range.
pub fn read_raw(vm: &Vm, b: ObjId, byte: usize, ty: Ty, little: bool) -> Value {
    let Some(x) = buf_ref(vm, b) else { return Value::Undefined };
    let mut tmp = [0u8; 8];
    if !x.read(byte, &mut tmp[..ty.size()]) {
        return Value::Undefined;
    }
    if !little {
        tmp[..ty.size()].reverse();
    }
    decode(ty, &tmp[..ty.size()])
}

/// SetValueInBuffer; ignored if out of range.
pub fn write_raw(vm: &mut Vm, b: ObjId, byte: usize, ty: Ty, v: &Value, little: bool) {
    let mut bytes = encode(ty, v);
    let n = ty.size();
    if !little {
        bytes[..n].reverse();
    }
    if let Some(x) = buf_mut(vm, b) {
        x.write(byte, &bytes[..n]);
    }
}

/// Largest single buffer the engine allocates (a RangeError above it, as CreateByteDataBlock allows).
fn max_block(vm: &Vm) -> usize {
    (vm.limits.max_memory_bytes / 2).max(1 << 20)
}

fn create_block(vm: &mut Vm, len: f64) -> Res<Vec<u8>> {
    if len > max_block(vm) as f64 {
        return vm.throw("RangeError", "Array buffer allocation failed");
    }
    vm.charge_n(len as u64 / 4096)?;
    Ok(vec![0u8; len as usize])
}

/// AllocateArrayBuffer / AllocateSharedArrayBuffer with the prototype from `nt`.
fn allocate_buffer(vm: &mut Vm, nt: Option<ObjId>, len: f64, max: Option<f64>, shared: bool) -> Res<ObjId> {
    if let Some(m) = max {
        if len > m {
            return vm.throw("RangeError", "byteLength exceeds maxByteLength");
        }
    }
    let default = if shared { vm.intr.sab_proto } else { vm.intr.arraybuffer_proto };
    let proto = match nt {
        Some(nt) => vm.proto_from_ctor(nt, default)?,
        None => default,
    };
    let data = create_block(vm, if shared { 0.0 } else { len })?;
    if len.max(max.unwrap_or(0.0)) > max_block(vm) as f64 {
        return vm.throw("RangeError", "Invalid maxByteLength");
    }
    let max = max.map(|m| m as usize);
    let mem = if shared {
        vm.charge_n(len.max(max.unwrap_or(0) as f64) as u64 / 1024)?;
        Some(SharedBlock::new(len as usize, max))
    } else {
        None
    };
    let b = Buf { data, mem, detached: false, max, immutable: false, locked: false };
    Ok(vm.alloc(Object::new(proto, Kind::ArrayBuffer(Box::new(b)))))
}

/// A SharedArrayBuffer object over memory that came from another agent.
pub fn shared_object(vm: &mut Vm, mem: SharedBlock) -> ObjId {
    let max = mem.max();
    let proto = vm.intr.sab_proto;
    vm.alloc(Object::new(proto, Kind::ArrayBuffer(Box::new(Buf { data: Vec::new(), mem: Some(mem), detached: false, max, immutable: false, locked: false }))))
}

/// An ArrayBuffer with these bytes (from the host).
pub fn bytes_object(vm: &mut Vm, data: Vec<u8>) -> ObjId {
    let proto = vm.intr.arraybuffer_proto;
    vm.alloc(Object::new(proto, Kind::ArrayBuffer(Box::new(Buf { data, mem: None, detached: false, max: None, immutable: false, locked: false }))))
}

/// A new %ArrayBuffer% of `len` bytes.
pub fn new_buffer(vm: &mut Vm, len: f64) -> Res<ObjId> {
    allocate_buffer(vm, None, len, None, false)
}

/// CloneArrayBuffer(src, offset, len).
fn clone_buffer(vm: &mut Vm, src: ObjId, offset: usize, len: usize) -> Res<ObjId> {
    let nb = new_buffer(vm, len as f64)?;
    let bytes = buf_ref(vm, src).and_then(|x| x.bytes(offset, len)).unwrap_or_default();
    if let Some(x) = buf_mut(vm, nb) {
        x.write(0, &bytes);
    }
    Ok(nb)
}

/// A Uint8Array over an immutable buffer with these bytes (`bytes` modules).
pub fn immutable_bytes(vm: &mut Vm, bytes: &[u8]) -> Res<Value> {
    let buf = new_buffer(vm, bytes.len() as f64)?;
    if let Some(x) = buf_mut(vm, buf) {
        x.data.copy_from_slice(bytes);
        x.immutable = true;
    }
    let proto = vm.intr.ta_protos.get(Ty::U8.idx()).copied().flatten();
    Ok(Value::Obj(make_ta(vm, proto, View { ty: Ty::U8, buf, offset: 0, len: Some(bytes.len()) })))
}

/// DetachArrayBuffer (the host's `$262.detachArrayBuffer`).
pub fn detach(vm: &mut Vm, b: &Value) -> Res<()> {
    let Value::Obj(o) = b else { return vm.type_error("not an ArrayBuffer") };
    match buf_mut(vm, *o) {
        Some(x) if x.immutable => vm.type_error("Cannot detach an immutable ArrayBuffer"),
        Some(x) if x.locked => vm.type_error("Cannot detach the buffer of a WebAssembly memory"),
        Some(x) if !x.shared() => {
            x.data = Vec::new();
            x.detached = true;
            Ok(())
        }
        _ => vm.type_error("not an ArrayBuffer"),
    }
}

fn to_index(vm: &mut Vm, v: &Value) -> Res<f64> {
    let i = vm.to_integer_or_infinity(v)?;
    if !(0.0..=9007199254740991.0).contains(&i) {
        return vm.throw("RangeError", "Invalid index");
    }
    Ok(i)
}

/// ToClampedIndex(value, len).
fn clamped_index(vm: &mut Vm, v: &Value, len: usize) -> Res<usize> {
    let mut i = vm.to_integer_or_infinity(v)?;
    let l = len as f64;
    if i < 0.0 {
        i += l;
    }
    Ok(i.clamp(0.0, l) as usize)
}

fn max_option(vm: &mut Vm, options: &Value) -> Res<Option<f64>> {
    let Value::Obj(o) = options else { return Ok(None) };
    let m = vm.get(*o, &vm.key("maxByteLength"))?;
    if m.is_undefined() {
        return Ok(None);
    }
    Ok(Some(to_index(vm, &m)?))
}

pub fn ab_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    buffer_construct(vm, args, nt, false)
}

pub fn sab_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    buffer_construct(vm, args, nt, true)
}

fn buffer_construct(vm: &mut Vm, args: &[Value], nt: Option<ObjId>, shared: bool) -> Res<Value> {
    let Some(nt) = nt else {
        return vm.type_error(if shared { "Constructor SharedArrayBuffer requires 'new'" } else { "Constructor ArrayBuffer requires 'new'" });
    };
    let len = to_index(vm, &arg(args, 0))?;
    let max = max_option(vm, &arg(args, 1))?;
    Ok(Value::Obj(allocate_buffer(vm, Some(nt), len, max, shared)?))
}

pub fn ab_is_view(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Obj(o) if matches!(vm.obj(o).kind, Kind::TypedArray(_) | Kind::DataView(_)))))
}

/// The `this` buffer of an ArrayBuffer (shared = false) or SharedArrayBuffer (shared = true) method.
fn this_buf(vm: &mut Vm, t: &Value, shared: bool, name: &str) -> Res<ObjId> {
    if let Value::Obj(o) = t {
        if let Some(x) = buf_ref(vm, *o) {
            if x.shared() == shared {
                return Ok(*o);
            }
        }
    }
    let m = alloc::format!("{name} called on incompatible receiver");
    vm.type_error(&m)
}

pub fn ab_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.byteLength")?;
    Ok(Value::Num(buf_len(vm, b).unwrap_or(0) as f64))
}

pub fn ab_detached(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.detached")?;
    Ok(Value::Bool(is_detached(vm, b)))
}

pub fn ab_max_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.maxByteLength")?;
    let x = buf_ref(vm, b);
    Ok(Value::Num(match x {
        Some(x) if x.detached => 0.0,
        Some(x) => x.max.unwrap_or(x.data.len()) as f64,
        None => 0.0,
    }))
}

pub fn ab_immutable(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.immutable")?;
    Ok(Value::Bool(is_immutable(vm, b)))
}

/// ArrayBuffer.prototype.sliceToImmutable(start, end).
pub fn ab_slice_immutable(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.sliceToImmutable")?;
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    let len = buf_len(vm, b).unwrap_or(0) as f64;
    let rs = vm.to_integer_or_infinity(&arg(args, 0))?;
    let from = if rs < 0.0 { (len + rs).max(0.0) } else { rs.min(len) };
    let e = arg(args, 1);
    let re = if e.is_undefined() { len } else { vm.to_integer_or_infinity(&e)? };
    let to = if re < 0.0 { (len + re).max(0.0) } else { re.min(len) };
    let new_len = (to - from).max(0.0);
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    let cur = buf_len(vm, b).unwrap_or(0) as f64;
    if cur < to {
        return vm.throw("RangeError", "ArrayBuffer is too small for the requested slice");
    }
    let nb = clone_buffer(vm, b, from as usize, new_len as usize)?;
    if let Some(x) = buf_mut(vm, nb) {
        x.immutable = true;
    }
    Ok(Value::Obj(nb))
}

pub fn ab_resizable(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.resizable")?;
    Ok(Value::Bool(!is_fixed(vm, b)))
}

pub fn ab_resize(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.resize")?;
    if is_fixed(vm, b) {
        return vm.type_error("ArrayBuffer.prototype.resize called on a fixed-length buffer");
    }
    let n = to_index(vm, &arg(args, 0))?;
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    let max = buf_ref(vm, b).and_then(|x| x.max).unwrap_or(0);
    if n > max as f64 {
        return vm.throw("RangeError", "new length exceeds maxByteLength");
    }
    if buf_ref(vm, b).is_some_and(|x| x.locked && (n < x.len() as f64 || n as u64 % 65536 != 0)) {
        return vm.throw("RangeError", "a WebAssembly memory grows by whole pages");
    }
    let data = create_block(vm, n)?;
    if let Some(x) = buf_mut(vm, b) {
        let mut d = data;
        let c = d.len().min(x.data.len());
        d[..c].copy_from_slice(&x.data[..c]);
        x.data = d;
    }
    Ok(Value::Undefined)
}

pub fn sab_grow(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, true, "SharedArrayBuffer.prototype.grow")?;
    if is_fixed(vm, b) {
        return vm.type_error("SharedArrayBuffer.prototype.grow called on a fixed-length buffer");
    }
    let n = to_index(vm, &arg(args, 0))?;
    let max = buf_ref(vm, b).and_then(|x| x.max).unwrap_or(0);
    let grown = n <= max as f64 && buf_ref(vm, b).and_then(|x| x.mem.as_ref()).is_some_and(|m| m.grow(n as usize));
    if !grown {
        return vm.throw("RangeError", "Invalid length for SharedArrayBuffer.prototype.grow");
    }
    Ok(Value::Undefined)
}

pub fn sab_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, true, "SharedArrayBuffer.prototype.byteLength")?;
    Ok(Value::Num(buf_len(vm, b).unwrap_or(0) as f64))
}

pub fn sab_growable(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, true, "SharedArrayBuffer.prototype.growable")?;
    Ok(Value::Bool(!is_fixed(vm, b)))
}

pub fn sab_max_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let b = this_buf(vm, &t, true, "SharedArrayBuffer.prototype.maxByteLength")?;
    Ok(Value::Num(buf_ref(vm, b).map(|x| x.max.unwrap_or(x.len())).unwrap_or(0) as f64))
}

pub fn ab_slice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    buffer_slice(vm, t, args, false)
}

pub fn sab_slice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    buffer_slice(vm, t, args, true)
}

fn buffer_slice(vm: &mut Vm, t: Value, args: &[Value], shared: bool) -> Res<Value> {
    let b = this_buf(vm, &t, shared, if shared { "SharedArrayBuffer.prototype.slice" } else { "ArrayBuffer.prototype.slice" })?;
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    let len = buf_len(vm, b).unwrap_or(0);
    let first = clamped_index(vm, &arg(args, 0), len)?;
    let end = arg(args, 1);
    let fin = if end.is_undefined() { len } else { clamped_index(vm, &end, len)? };
    let new_len = fin.saturating_sub(first);
    let default = if shared { vm.intr.sab_ctor } else { vm.intr.arraybuffer_ctor };
    let default = default.map(Value::Obj).unwrap_or(Value::Undefined);
    let c = crate::promise::species_constructor(vm, b, default)?;
    let new = vm.construct(&c, &[Value::Num(new_len as f64)], None)?;
    let Value::Obj(no) = new else { return vm.type_error("species constructor did not return an ArrayBuffer") };
    match buf_ref(vm, no) {
        Some(x) if x.shared() == shared => {}
        _ => return vm.type_error("species constructor did not return an ArrayBuffer"),
    }
    if !shared && is_detached(vm, no) {
        return vm.type_error("new ArrayBuffer is detached");
    }
    if is_immutable(vm, no) {
        return vm.type_error("species constructor returned an immutable ArrayBuffer");
    }
    if no == b {
        return vm.type_error("species constructor returned the same buffer");
    }
    if buf_len(vm, no).unwrap_or(0) < new_len {
        return vm.type_error("new ArrayBuffer is too small");
    }
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    let cur = buf_len(vm, b).unwrap_or(0);
    if cur > first {
        let count = new_len.min(cur - first);
        let bytes = buf_ref(vm, b).and_then(|x| x.bytes(first, count)).unwrap_or_default();
        if let Some(x) = buf_mut(vm, no) {
            x.write(0, &bytes);
        }
    }
    Ok(new)
}

pub fn ab_transfer(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    copy_and_detach(vm, t, args, 1)
}

pub fn ab_transfer_fixed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    copy_and_detach(vm, t, args, 0)
}

pub fn ab_transfer_immutable(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    copy_and_detach(vm, t, args, 2)
}

/// ArrayBufferCopyAndDetach; `mode` 0 fixed-length, 1 preserve-resizability, 2 immutable.
fn copy_and_detach(vm: &mut Vm, t: Value, args: &[Value], mode: u8) -> Res<Value> {
    let b = this_buf(vm, &t, false, "ArrayBuffer.prototype.transfer")?;
    let nl = arg(args, 0);
    let new_len = if nl.is_undefined() { buf_len(vm, b).unwrap_or(0) as f64 } else { to_index(vm, &nl)? };
    if is_detached(vm, b) {
        return vm.type_error("ArrayBuffer is detached");
    }
    if is_immutable(vm, b) {
        return vm.type_error("Cannot transfer an immutable ArrayBuffer");
    }
    if buf_ref(vm, b).is_some_and(|x| x.locked) {
        return vm.type_error("Cannot transfer the buffer of a WebAssembly memory");
    }
    let max = if mode == 1 { buf_ref(vm, b).and_then(|x| x.max).map(|m| m as f64) } else { None };
    let nb = allocate_buffer(vm, None, new_len, max, false)?;
    if mode == 2 {
        if let Some(x) = buf_mut(vm, nb) {
            x.immutable = true;
        }
    }
    let old = buf_mut(vm, b).map(|x| core::mem::take(&mut x.data)).unwrap_or_default();
    if let Some(x) = buf_mut(vm, nb) {
        let c = old.len().min(x.data.len());
        x.data[..c].copy_from_slice(&old[..c]);
    }
    detach(vm, &Value::Obj(b))?;
    Ok(Value::Obj(nb))
}

// ---------------------------------------------------------------------- TypedArray exotic objects (10.4.5)

pub fn view_of(vm: &Vm, o: ObjId) -> Option<View> {
    match &vm.obj(o).kind {
        Kind::TypedArray(v) => Some(*v),
        _ => None,
    }
}

/// TypedArrayLength of a TypedArray With Buffer Witness Record; None when out of bounds (or detached).
pub fn ta_length(vm: &Vm, v: &View) -> Option<usize> {
    let bl = buf_len(vm, v.buf)?;
    if v.offset > bl {
        return None;
    }
    match v.len {
        None => Some((bl - v.offset) / v.ty.size()),
        Some(n) => {
            let end = n.checked_mul(v.ty.size())?.checked_add(v.offset)?;
            if end > bl { None } else { Some(n) }
        }
    }
}

/// IsTypedArrayFixedLength.
pub fn ta_fixed_length(vm: &Vm, v: &View) -> bool {
    v.len.is_some() && (is_fixed(vm, v.buf) || is_shared(vm, v.buf))
}

/// CanonicalNumericIndexString for a property key (None = not numeric).
pub fn canonical_numeric(k: &PropKey) -> Option<f64> {
    let PropKey::Str(s) = k else { return None };
    if let Some(i) = s.array_index() {
        return Some(i as f64);
    }
    let u = s.units();
    let first = *u.first()?;
    if !(first == b'-' as u16 || first == b'I' as u16 || first == b'N' as u16 || (b'0' as u16..=b'9' as u16).contains(&first)) {
        return None;
    }
    if s.eq_str("-0") {
        return Some(-0.0);
    }
    let n = string_to_number(u);
    if number_to_string(n).encode_utf16().eq(u.iter().copied()) { Some(n) } else { None }
}

/// IsValidIntegerIndex.
pub fn valid_index(vm: &Vm, v: &View, idx: f64) -> bool {
    if is_detached(vm, v.buf) || !idx.is_finite() || crate::math::FloatExt::trunc(idx) != idx {
        return false;
    }
    if idx == 0.0 && idx.is_sign_negative() || idx < 0.0 {
        return false;
    }
    match ta_length(vm, v) {
        Some(len) => idx < len as f64,
        None => false,
    }
}

/// TypedArrayGetElement.
pub fn ta_get(vm: &Vm, v: &View, idx: f64) -> Value {
    if !valid_index(vm, v, idx) {
        return Value::Undefined;
    }
    read_raw(vm, v.buf, idx as usize * v.ty.size() + v.offset, v.ty, true)
}

/// The bytes of element `i` in a buffer that is this engine's alone and never changes size.
#[inline]
fn plain_range(b: &Buf, v: &View, i: f64) -> Option<(usize, usize)> {
    let at = i as usize;
    if b.mem.is_some() || b.detached || b.max.is_some() || at as f64 != i || at >= v.len? {
        return None;
    }
    let start = at * v.ty.size() + v.offset;
    Some((start, start + v.ty.size()))
}

/// Element `i` of a typed array in the plainest case; None = take the general path.
#[inline]
pub fn quick_get(objects: &[Option<Object>], v: &View, i: f64) -> Option<Value> {
    let Kind::ArrayBuffer(b) = &objects.get(v.buf.0 as usize)?.as_ref()?.kind else { return None };
    let (from, to) = plain_range(b, v, i)?;
    let x = match (v.ty, b.data.get(from..to)?) {
        (Ty::U8 | Ty::U8C, &[a]) => a as f64,
        (Ty::I8, &[a]) => a as i8 as f64,
        (Ty::U16, &[a, b]) => u16::from_le_bytes([a, b]) as f64,
        (Ty::I16, &[a, b]) => i16::from_le_bytes([a, b]) as f64,
        (Ty::U32, &[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]) as f64,
        (Ty::I32, &[a, b, c, d]) => i32::from_le_bytes([a, b, c, d]) as f64,
        (Ty::F32, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]) as f64,
        (Ty::F64, &[a, b, c, d, e, f, g, h]) => f64::from_le_bytes([a, b, c, d, e, f, g, h]),
        _ => return None,
    };
    Some(Value::Num(x))
}

/// Writes the number `x` to element `i` in the plainest case; false = take the general path.
#[inline]
pub fn quick_set(objects: &mut [Option<Object>], v: &View, i: f64, x: f64) -> bool {
    let Some(Some(Object { kind: Kind::ArrayBuffer(b), .. })) = objects.get_mut(v.buf.0 as usize) else { return false };
    if b.immutable {
        return false;
    }
    let Some((from, to)) = plain_range(b, v, i) else { return false };
    let Some(out) = b.data.get_mut(from..to) else { return false };
    match v.ty {
        Ty::U8 | Ty::I8 => out.copy_from_slice(&[to_int32(x) as u8]),
        Ty::U16 | Ty::I16 => out.copy_from_slice(&(to_int32(x) as u16).to_le_bytes()),
        Ty::U32 | Ty::I32 => out.copy_from_slice(&to_int32(x).to_le_bytes()),
        Ty::F32 => out.copy_from_slice(&(x as f32).to_le_bytes()),
        Ty::F64 => out.copy_from_slice(&x.to_le_bytes()),
        Ty::U8C if x as u8 as f64 == x && (0.0..=255.0).contains(&x) => out.copy_from_slice(&[x as u8]),
        _ => return false,
    }
    true
}

/// Converts a value for storing in an element of type `ty` (ToBigInt / ToNumber).
fn to_element(vm: &mut Vm, ty: Ty, v: &Value) -> Res<Value> {
    if ty.is_big() {
        Ok(Value::BigInt(Rc::new(crate::builtins::to_bigint(vm, v)?)))
    } else {
        Ok(Value::Num(vm.to_number(v)?))
    }
}

/// TypedArraySetElement.
pub fn ta_set(vm: &mut Vm, v: &View, idx: f64, value: &Value) -> Res<()> {
    let num = to_element(vm, v.ty, value)?;
    ta_store(vm, v, idx, &num);
    Ok(())
}

/// Stores an already converted value if the index is (still) valid.
fn ta_store(vm: &mut Vm, v: &View, idx: f64, num: &Value) {
    if valid_index(vm, v, idx) {
        write_raw(vm, v.buf, idx as usize * v.ty.size() + v.offset, v.ty, num, true);
    }
}

/// [[GetOwnProperty]] for a numeric key.
pub fn ta_own_desc(vm: &Vm, v: &View, idx: f64) -> Option<Desc> {
    let mutable = !is_immutable(vm, v.buf);
    match ta_get(vm, v, idx) {
        Value::Undefined => None,
        x => Some(Desc::data(x, mutable, true, mutable)),
    }
}

/// [[DefineOwnProperty]] for a numeric key.
pub fn ta_define(vm: &mut Vm, v: &View, idx: f64, d: &Desc) -> Res<bool> {
    if !valid_index(vm, v, idx) {
        return Ok(false);
    }
    if is_immutable(vm, v.buf) {
        // ValidateAndApplyPropertyDescriptor against the frozen element: only a no-change definition works.
        let Some(cur) = ta_own_desc(vm, v, idx) else { return Ok(false) };
        if d.configurable == Some(true) || d.writable == Some(true) || d.is_accessor() || d.enumerable == Some(false) {
            return Ok(false);
        }
        if let (Some(a), Some(b)) = (&d.value, &cur.value) {
            return Ok(vm.same_value(a, b));
        }
        return Ok(true);
    }
    if d.configurable == Some(false) || d.enumerable == Some(false) || d.is_accessor() || d.writable == Some(false) {
        return Ok(false);
    }
    if let Some(val) = &d.value {
        ta_set(vm, v, idx, val)?;
    }
    Ok(true)
}

/// The integer keys of [[OwnPropertyKeys]].
pub fn ta_index_keys(vm: &Vm, v: &View) -> Vec<PropKey> {
    let n = ta_length(vm, v).unwrap_or(0);
    (0..n as u32).map(PropKey::index).collect()
}

// ---------------------------------------------------------------------- %TypedArray% helpers (23.2.4)

/// ValidateTypedArray: the TypedArray, its view and its current length.
fn validate(vm: &mut Vm, t: &Value) -> Res<(ObjId, View, usize)> {
    let Value::Obj(o) = t else { return vm.type_error("this is not a typed array") };
    let Some(v) = view_of(vm, *o) else { return vm.type_error("this is not a typed array") };
    match ta_length(vm, &v) {
        Some(n) => Ok((*o, v, n)),
        None => vm.type_error("typed array is detached or out of bounds"),
    }
}

/// ValidateTypedArray(O, order, ~write~): an immutable buffer is a TypeError.
fn validate_write(vm: &mut Vm, t: &Value) -> Res<(ObjId, View, usize)> {
    let r = validate(vm, t)?;
    if is_immutable(vm, r.1.buf) {
        return vm.type_error("Cannot write to a typed array backed by an immutable ArrayBuffer");
    }
    Ok(r)
}

/// Current length after side effects (ValidateTypedArrayBounds), as a fresh record.
fn revalidate(vm: &mut Vm, v: &View) -> Res<usize> {
    match ta_length(vm, v) {
        Some(n) => Ok(n),
        None => vm.type_error("typed array is detached or out of bounds"),
    }
}

/// TypedArrayCreateFromConstructor.
fn create_from_ctor(vm: &mut Vm, c: &Value, args: &[Value]) -> Res<(ObjId, View)> {
    let r = vm.construct(c, args, None)?;
    let (o, v, len) = validate_write(vm, &r)?;
    if let [Value::Num(n)] = args {
        if (len as f64) < *n {
            return vm.type_error("derived typed array is too short");
        }
    }
    Ok((o, v))
}

fn intrinsic_ctor(vm: &Vm, ty: Ty) -> Value {
    vm.intr.ta_ctors.get(ty.idx()).copied().flatten().map(Value::Obj).unwrap_or(Value::Undefined)
}

/// TypedArraySpeciesCreate with ~read~ access (subarray: a view of the same, maybe immutable, buffer).
fn species_create_read(vm: &mut Vm, ex: ObjId, ty: Ty, args: &[Value]) -> Res<(ObjId, View)> {
    let d = intrinsic_ctor(vm, ty);
    let c = crate::promise::species_constructor(vm, ex, d)?;
    let r = vm.construct(&c, args, None)?;
    let (o, v, _) = validate(vm, &r)?;
    if v.ty.is_big() != ty.is_big() {
        return vm.type_error("species constructor returned a typed array of another content type");
    }
    Ok((o, v))
}

/// TypedArraySpeciesCreate.
fn species_create(vm: &mut Vm, ex: ObjId, ty: Ty, args: &[Value]) -> Res<(ObjId, View)> {
    let d = intrinsic_ctor(vm, ty);
    let c = crate::promise::species_constructor(vm, ex, d)?;
    let (o, v) = create_from_ctor(vm, &c, args)?;
    if v.ty.is_big() != ty.is_big() {
        return vm.type_error("species constructor returned a typed array of another content type");
    }
    Ok((o, v))
}

/// TypedArrayCreateSameType.
pub(crate) fn create_same_type(vm: &mut Vm, ty: Ty, len: usize) -> Res<(ObjId, View)> {
    let c = intrinsic_ctor(vm, ty);
    create_from_ctor(vm, &c, &[Value::Num(len as f64)])
}

fn make_ta(vm: &mut Vm, proto: Option<ObjId>, v: View) -> ObjId {
    vm.alloc(Object::new(proto, Kind::TypedArray(v)))
}

fn current_ty(vm: &Vm) -> Ty {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Num(n), .. }) => ALL.get(*n as usize).copied().unwrap_or(Ty::U8),
        _ => Ty::U8,
    }
}

/// The TypedArray constructors (23.2.5.1), one native function per element type.
pub fn ta_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let ty = current_ty(vm);
    let Some(nt) = nt else {
        let m = alloc::format!("Constructor {} requires 'new'", ty.name());
        return vm.type_error(&m);
    };
    let default = vm.intr.ta_protos.get(ty.idx()).copied().flatten();
    let first = arg(args, 0);
    let Value::Obj(f) = first else {
        let len = if args.is_empty() { 0.0 } else { to_index(vm, &first)? };
        let proto = vm.proto_from_ctor(nt, default)?;
        let buf = new_buffer(vm, len * ty.size() as f64)?;
        return Ok(Value::Obj(make_ta(vm, proto, View { ty, buf, offset: 0, len: Some(len as usize) })));
    };
    let proto = vm.proto_from_ctor(nt, default)?;
    if let Some(src) = view_of(vm, f) {
        return from_typed_array(vm, ty, proto, &src);
    }
    if buf_ref(vm, f).is_some() {
        return from_array_buffer(vm, ty, proto, f, &arg(args, 1), &arg(args, 2));
    }
    from_elements(vm, ty, proto, f)
}

fn from_typed_array(vm: &mut Vm, ty: Ty, proto: Option<ObjId>, src: &View) -> Res<Value> {
    let n = revalidate(vm, src)?;
    let byte_len = n * ty.size();
    let buf = if ty == src.ty {
        clone_buffer(vm, src.buf, src.offset, byte_len)?
    } else {
        let b = new_buffer(vm, byte_len as f64)?;
        if src.ty.is_big() != ty.is_big() {
            return vm.type_error("Content types of source and target typed arrays differ");
        }
        for i in 0..n {
            let x = read_raw(vm, src.buf, src.offset + i * src.ty.size(), src.ty, true);
            write_raw(vm, b, i * ty.size(), ty, &x, true);
        }
        b
    };
    Ok(Value::Obj(make_ta(vm, proto, View { ty, buf, offset: 0, len: Some(n) })))
}

fn from_array_buffer(vm: &mut Vm, ty: Ty, proto: Option<ObjId>, buf: ObjId, byte_offset: &Value, length: &Value) -> Res<Value> {
    let size = ty.size();
    let offset = to_index(vm, byte_offset)?;
    if offset % size as f64 != 0.0 {
        return vm.throw("RangeError", "start offset of typed array should be a multiple of the element size");
    }
    let fixed = is_fixed(vm, buf);
    let new_len = if length.is_undefined() { None } else { Some(to_index(vm, length)?) };
    let Some(bl) = buf_len(vm, buf) else { return vm.type_error("ArrayBuffer is detached") };
    let bl = bl as f64;
    let len = if new_len.is_none() && !fixed {
        if offset > bl {
            return vm.throw("RangeError", "start offset is outside the bounds of the buffer");
        }
        None
    } else {
        let nbl = match new_len {
            None => {
                if bl % size as f64 != 0.0 {
                    let m = alloc::format!("byte length of {} should be a multiple of {size}", ty.name());
                    return vm.throw("RangeError", &m);
                }
                let r = bl - offset;
                if r < 0.0 {
                    return vm.throw("RangeError", "start offset is outside the bounds of the buffer");
                }
                r
            }
            Some(l) => {
                let r = l * size as f64;
                if offset + r > bl {
                    return vm.throw("RangeError", "invalid typed array length");
                }
                r
            }
        };
        Some((nbl / size as f64) as usize)
    };
    Ok(Value::Obj(make_ta(vm, proto, View { ty, buf, offset: offset as usize, len })))
}

/// IteratorToList(GetIteratorFromMethod(obj, method)).
fn list_from_method(vm: &mut Vm, obj: &Value, m: &Value) -> Res<Vec<Value>> {
    let it = vm.call(m, obj.clone(), &[])?;
    if !matches!(it, Value::Obj(_)) {
        return vm.type_error("Result of the Symbol.iterator method is not an object");
    }
    let next = vm.get_v(&it, &vm.key("next"))?;
    let mut out = Vec::new();
    while let Some(x) = vm.iter_step(&it, &next)? {
        vm.charge()?;
        out.push(x);
        if out.len() > 50_000_000 {
            return vm.fatal(crate::JsError::OutOfMemory);
        }
    }
    Ok(out)
}

fn from_elements(vm: &mut Vm, ty: Ty, proto: Option<ObjId>, src: ObjId) -> Res<Value> {
    let it = vm.wk.iterator;
    let m = vm.get_method_sym(&Value::Obj(src), it)?;
    let list = if m.is_undefined() { None } else { Some(list_from_method(vm, &Value::Obj(src), &m)?) };
    let len = match &list {
        Some(l) => l.len() as f64,
        None => {
            let l = vm.get(src, &vm.key("length"))?;
            vm.to_length(&l)?
        }
    };
    let buf = new_buffer(vm, len * ty.size() as f64)?;
    let v = View { ty, buf, offset: 0, len: Some(len as usize) };
    let o = make_ta(vm, proto, v);
    vm.roots.push(Value::Obj(o));
    let r = (|| {
        for k in 0..len as usize {
            vm.charge()?;
            let x = match &list {
                Some(l) => l[k].clone(),
                None => vm.get(src, &PropKey::index(k as u32))?,
            };
            ta_set(vm, &v, k as f64, &x)?;
        }
        Ok(())
    })();
    vm.roots.pop();
    r?;
    Ok(Value::Obj(o))
}

pub fn typed_array_abstract(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.type_error("Abstract class TypedArray not directly constructable")
}

pub fn ta_from(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !vm.is_constructor(&t) {
        return vm.type_error("TypedArray.from: this is not a constructor");
    }
    let mapper = arg(args, 1);
    let this_arg = arg(args, 2);
    let mapping = !mapper.is_undefined();
    if mapping && !vm.is_callable(&mapper) {
        return vm.type_error("TypedArray.from: mapper is not a function");
    }
    let source = arg(args, 0);
    let it = vm.wk.iterator;
    let m = vm.get_method_sym(&source, it)?;
    if !m.is_undefined() {
        let values = list_from_method(vm, &source, &m)?;
        let (o, v) = create_from_ctor(vm, &t, &[Value::Num(values.len() as f64)])?;
        for (k, x) in values.into_iter().enumerate() {
            let mv = if mapping { vm.call(&mapper, this_arg.clone(), &[x, Value::Num(k as f64)])? } else { x };
            ta_set(vm, &v, k as f64, &mv)?;
        }
        return Ok(Value::Obj(o));
    }
    let src = vm.to_object(&source)?;
    let l = vm.get(src, &vm.key("length"))?;
    let len = vm.to_length(&l)?;
    let (o, v) = create_from_ctor(vm, &t, &[Value::Num(len)])?;
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        let x = vm.get(src, &PropKey::from_str(&number_to_string(k)))?;
        let mv = if mapping { vm.call(&mapper, this_arg.clone(), &[x, Value::Num(k)])? } else { x };
        ta_set(vm, &v, k, &mv)?;
        k += 1.0;
    }
    Ok(Value::Obj(o))
}

pub fn ta_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !vm.is_constructor(&t) {
        return vm.type_error("TypedArray.of: this is not a constructor");
    }
    let (o, v) = create_from_ctor(vm, &t, &[Value::Num(args.len() as f64)])?;
    for (k, x) in args.iter().enumerate() {
        ta_set(vm, &v, k as f64, x)?;
    }
    Ok(Value::Obj(o))
}

// ---------------------------------------------------------------------- %TypedArray%.prototype (23.2.3)

fn this_ta(vm: &mut Vm, t: &Value, name: &str) -> Res<(ObjId, View)> {
    if let Value::Obj(o) = t {
        if let Some(v) = view_of(vm, *o) {
            return Ok((*o, v));
        }
    }
    let m = alloc::format!("{name} called on incompatible receiver");
    vm.type_error(&m)
}

pub fn ta_buffer(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = this_ta(vm, &t, "get TypedArray.prototype.buffer")?;
    Ok(Value::Obj(v.buf))
}

pub fn ta_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = this_ta(vm, &t, "get TypedArray.prototype.byteLength")?;
    Ok(Value::Num(ta_length(vm, &v).map(|n| n * v.ty.size()).unwrap_or(0) as f64))
}

pub fn ta_byte_offset(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = this_ta(vm, &t, "get TypedArray.prototype.byteOffset")?;
    Ok(Value::Num(if ta_length(vm, &v).is_some() { v.offset as f64 } else { 0.0 }))
}

pub fn ta_length_getter(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = this_ta(vm, &t, "get TypedArray.prototype.length")?;
    Ok(Value::Num(ta_length(vm, &v).unwrap_or(0) as f64))
}

pub fn ta_to_string_tag(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(match t {
        Value::Obj(o) => match view_of(vm, o) {
            Some(v) => Value::str(v.ty.name()),
            None => Value::Undefined,
        },
        _ => Value::Undefined,
    })
}

pub fn ta_at(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    let mut k = vm.to_integer_or_infinity(&arg(args, 0))?;
    if k < 0.0 {
        k += len as f64;
    }
    if k < 0.0 || k >= len as f64 {
        return Ok(Value::Undefined);
    }
    Ok(ta_get(vm, &v, k))
}

pub fn ta_copy_within(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate_write(vm, &t)?;
    let target = clamped_index(vm, &arg(args, 0), len)?;
    let start = clamped_index(vm, &arg(args, 1), len)?;
    let e = arg(args, 2);
    let end = if e.is_undefined() { len } else { clamped_index(vm, &e, len)? };
    let count = end as i64 - start as i64;
    let count = count.min(len as i64 - target as i64);
    if count > 0 {
        let len = revalidate(vm, &v)?;
        let count = (count as usize).min(len.saturating_sub(start)).min(len.saturating_sub(target));
        let size = v.ty.size();
        let from = start * size + v.offset;
        let to = target * size + v.offset;
        let bytes = count * size;
        if let Some(x) = buf_mut(vm, v.buf) {
            if let Some(m) = x.bytes(from, bytes) {
                x.write(to, &m);
            }
        }
    }
    Ok(Value::Obj(o))
}

fn iter_of(vm: &mut Vm, t: Value, kind: u8) -> Res<Value> {
    let (o, _, _) = validate(vm, &t)?;
    let p = vm.intr.array_iter_proto;
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::ArrayIter { obj: Value::Obj(o), next: 0, kind, done: false }))))
}

pub fn ta_entries(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    iter_of(vm, t, 2)
}
pub fn ta_keys(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    iter_of(vm, t, 0)
}
pub fn ta_values(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    iter_of(vm, t, 1)
}

fn callback(vm: &mut Vm, f: &Value) -> Res<()> {
    if !vm.is_callable(f) {
        return vm.type_error("callback is not a function");
    }
    Ok(())
}

/// every (0), some (1), forEach (2).
fn ta_iterate(vm: &mut Vm, t: Value, args: &[Value], which: u8) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let f = arg(args, 0);
    callback(vm, &f)?;
    let this_arg = arg(args, 1);
    for k in 0..len {
        let x = ta_get(vm, &v, k as f64);
        let r = vm.call(&f, this_arg.clone(), &[x, Value::Num(k as f64), Value::Obj(o)])?;
        let b = vm.to_boolean(&r);
        match which {
            0 if !b => return Ok(Value::Bool(false)),
            1 if b => return Ok(Value::Bool(true)),
            _ => {}
        }
    }
    Ok(match which {
        0 => Value::Bool(true),
        1 => Value::Bool(false),
        _ => Value::Undefined,
    })
}

pub fn ta_every(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_iterate(vm, t, args, 0)
}
pub fn ta_some(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_iterate(vm, t, args, 1)
}
pub fn ta_for_each(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_iterate(vm, t, args, 2)
}

pub fn ta_fill(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate_write(vm, &t)?;
    let value = to_element(vm, v.ty, &arg(args, 0))?;
    let start = clamped_index(vm, &arg(args, 1), len)?;
    let e = arg(args, 2);
    let end = if e.is_undefined() { len } else { clamped_index(vm, &e, len)? };
    let len = revalidate(vm, &v)?;
    let end = end.min(len);
    for k in start..end {
        if k % 4096 == 0 {
            vm.charge()?;
        }
        ta_store(vm, &v, k as f64, &value);
    }
    Ok(Value::Obj(o))
}

pub fn ta_filter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let f = arg(args, 0);
    callback(vm, &f)?;
    let this_arg = arg(args, 1);
    let mut kept = Vec::new();
    for k in 0..len {
        let x = ta_get(vm, &v, k as f64);
        let r = vm.call(&f, this_arg.clone(), &[x.clone(), Value::Num(k as f64), Value::Obj(o)])?;
        if vm.to_boolean(&r) {
            kept.push(x);
        }
    }
    let (ro, rv) = species_create(vm, o, v.ty, &[Value::Num(kept.len() as f64)])?;
    for (n, x) in kept.iter().enumerate() {
        ta_set(vm, &rv, n as f64, x)?;
    }
    Ok(Value::Obj(ro))
}

/// find (0), findIndex (1), findLast (2), findLastIndex (3).
fn ta_find_impl(vm: &mut Vm, t: Value, args: &[Value], which: u8) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("predicate is not a function");
    }
    let this_arg = arg(args, 1);
    for i in 0..len {
        let k = if which >= 2 { len - 1 - i } else { i };
        let x = ta_get(vm, &v, k as f64);
        let r = vm.call(&f, this_arg.clone(), &[x.clone(), Value::Num(k as f64), Value::Obj(o)])?;
        if vm.to_boolean(&r) {
            return Ok(if which % 2 == 0 { x } else { Value::Num(k as f64) });
        }
    }
    Ok(if which % 2 == 0 { Value::Undefined } else { Value::Num(-1.0) })
}

pub fn ta_find(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_find_impl(vm, t, args, 0)
}
pub fn ta_find_index(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_find_impl(vm, t, args, 1)
}
pub fn ta_find_last(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_find_impl(vm, t, args, 2)
}
pub fn ta_find_last_index(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_find_impl(vm, t, args, 3)
}

fn same_value_zero(vm: &Vm, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) if x.is_nan() && y.is_nan() => true,
        _ => vm.strict_equals(a, b),
    }
}

pub fn ta_includes(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    if len == 0 {
        return Ok(Value::Bool(false));
    }
    let k = clamped_index(vm, &arg(args, 1), len)?;
    let s = arg(args, 0);
    for i in k..len {
        let x = ta_get(vm, &v, i as f64);
        if same_value_zero(vm, &s, &x) {
            return Ok(Value::Bool(true));
        }
    }
    Ok(Value::Bool(false))
}

pub fn ta_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    if len == 0 {
        return Ok(Value::Num(-1.0));
    }
    let k = clamped_index(vm, &arg(args, 1), len)?;
    let s = arg(args, 0);
    for i in k..len {
        if valid_index(vm, &v, i as f64) {
            let x = ta_get(vm, &v, i as f64);
            if vm.strict_equals(&s, &x) {
                return Ok(Value::Num(i as f64));
            }
        }
    }
    Ok(Value::Num(-1.0))
}

pub fn ta_last_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    if len == 0 {
        return Ok(Value::Num(-1.0));
    }
    let mut k = (len - 1) as f64;
    if args.len() > 1 {
        let mut f = vm.to_integer_or_infinity(&args[1])?;
        if f.is_finite() && f < 0.0 {
            f += len as f64;
        }
        if f == f64::NEG_INFINITY {
            return Ok(Value::Num(-1.0));
        }
        k = k.min(f);
    }
    let s = arg(args, 0);
    while k >= 0.0 {
        if valid_index(vm, &v, k) {
            let x = ta_get(vm, &v, k);
            if vm.strict_equals(&s, &x) {
                return Ok(Value::Num(k));
            }
        }
        k -= 1.0;
    }
    Ok(Value::Num(-1.0))
}

/// JoinIndexedProperties for a TypedArray (`locale`: toLocaleString on each element).
fn join(vm: &mut Vm, v: &View, len: usize, sep: &JsStr, locale: bool) -> Res<Value> {
    let mut out: Vec<u16> = Vec::new();
    for k in 0..len {
        vm.charge()?;
        if k > 0 {
            out.extend_from_slice(sep.units());
        }
        let x = ta_get(vm, v, k as f64);
        if x.is_nullish() {
            continue;
        }
        let s = if locale {
            let f = vm.get_v(&x, &vm.key("toLocaleString"))?;
            let r = vm.call(&f, x.clone(), &[])?;
            vm.to_string(&r)?
        } else {
            vm.to_string(&x)?
        };
        out.extend_from_slice(s.units());
        if out.len() > (1 << 29) {
            return vm.throw("RangeError", "Invalid string length");
        }
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

pub fn ta_join(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    let s = arg(args, 0);
    let sep = if s.is_undefined() { JsStr::from_str(",") } else { vm.to_string(&s)? };
    join(vm, &v, len, &sep, false)
}

pub fn ta_to_locale_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    join(vm, &v, len, &JsStr::from_str(","), true)
}

pub fn ta_map(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let f = arg(args, 0);
    callback(vm, &f)?;
    let this_arg = arg(args, 1);
    let (ro, rv) = species_create(vm, o, v.ty, &[Value::Num(len as f64)])?;
    for k in 0..len {
        let x = ta_get(vm, &v, k as f64);
        let m = vm.call(&f, this_arg.clone(), &[x, Value::Num(k as f64), Value::Obj(o)])?;
        ta_set(vm, &rv, k as f64, &m)?;
    }
    Ok(Value::Obj(ro))
}

fn ta_reduce_impl(vm: &mut Vm, t: Value, args: &[Value], right: bool) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let f = arg(args, 0);
    callback(vm, &f)?;
    if len == 0 && args.len() < 2 {
        return vm.type_error("Reduce of empty array with no initial value");
    }
    let order: Vec<usize> = if right { (0..len).rev().collect() } else { (0..len).collect() };
    let mut it = order.into_iter();
    let mut acc = if args.len() >= 2 {
        args[1].clone()
    } else {
        match it.next() {
            Some(k) => ta_get(vm, &v, k as f64),
            None => Value::Undefined,
        }
    };
    for k in it {
        let x = ta_get(vm, &v, k as f64);
        acc = vm.call(&f, Value::Undefined, &[acc, x, Value::Num(k as f64), Value::Obj(o)])?;
    }
    Ok(acc)
}

pub fn ta_reduce(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_reduce_impl(vm, t, args, false)
}
pub fn ta_reduce_right(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ta_reduce_impl(vm, t, args, true)
}

pub fn ta_reverse(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate_write(vm, &t)?;
    let mut lo = 0;
    while lo < len / 2 {
        let hi = len - lo - 1;
        let a = ta_get(vm, &v, lo as f64);
        let b = ta_get(vm, &v, hi as f64);
        ta_store(vm, &v, lo as f64, &b);
        ta_store(vm, &v, hi as f64, &a);
        lo += 1;
    }
    Ok(Value::Obj(o))
}

pub fn ta_set_method(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, target) = this_ta(vm, &t, "TypedArray.prototype.set")?;
    if is_immutable(vm, target.buf) {
        return vm.type_error("Cannot write to a typed array backed by an immutable ArrayBuffer");
    }
    let off = vm.to_integer_or_infinity(&arg(args, 1))?;
    if off < 0.0 {
        return vm.throw("RangeError", "offset is out of bounds");
    }
    let source = arg(args, 0);
    if let Value::Obj(s) = &source {
        if let Some(src) = view_of(vm, *s) {
            set_from_typed_array(vm, &target, off, &src)?;
            return Ok(Value::Undefined);
        }
    }
    let tlen = revalidate(vm, &target)?;
    let src = vm.to_object(&source)?;
    let l = vm.get(src, &vm.key("length"))?;
    let slen = vm.to_length(&l)?;
    if off == f64::INFINITY || slen + off > tlen as f64 {
        return vm.throw("RangeError", "offset is out of bounds");
    }
    let mut k = 0.0;
    while k < slen {
        vm.charge()?;
        let x = vm.get(src, &PropKey::from_str(&number_to_string(k)))?;
        ta_set(vm, &target, off + k, &x)?;
        k += 1.0;
    }
    Ok(Value::Undefined)
}

fn set_from_typed_array(vm: &mut Vm, target: &View, off: f64, src: &View) -> Res<()> {
    let tlen = revalidate(vm, target)?;
    let slen = revalidate(vm, src)?;
    if off == f64::INFINITY || slen as f64 + off > tlen as f64 {
        return vm.throw("RangeError", "offset is out of bounds");
    }
    if target.ty.is_big() != src.ty.is_big() {
        return vm.type_error("Content types of source and target typed arrays differ");
    }
    let off = off as usize;
    // Copy the source bytes first (the buffers may be the same).
    let sbytes = buf_ref(vm, src.buf).and_then(|x| x.bytes(src.offset, slen * src.ty.size())).unwrap_or_default();
    let tstart = target.offset + off * target.ty.size();
    if src.ty == target.ty {
        if let Some(x) = buf_mut(vm, target.buf) {
            x.write(tstart, &sbytes);
        }
        return Ok(());
    }
    for i in 0..slen {
        let s = sbytes.get(i * src.ty.size()..(i + 1) * src.ty.size()).unwrap_or(&[]);
        let x = decode(src.ty, s);
        write_raw(vm, target.buf, tstart + i * target.ty.size(), target.ty, &x, true);
    }
    Ok(())
}

pub fn ta_slice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v, len) = validate(vm, &t)?;
    let start = clamped_index(vm, &arg(args, 0), len)?;
    let e = arg(args, 1);
    let mut end = if e.is_undefined() { len } else { clamped_index(vm, &e, len)? };
    let count = end.saturating_sub(start);
    let (ro, rv) = species_create(vm, o, v.ty, &[Value::Num(count as f64)])?;
    if count > 0 {
        let len = revalidate(vm, &v)?;
        end = end.min(len);
        let count = end.saturating_sub(start);
        if v.ty == rv.ty {
            let size = v.ty.size();
            let from = start * size + v.offset;
            // Byte by byte, front to back (the result may view the same buffer).
            for i in 0..count * size {
                let mut b = [0];
                if buf_ref(vm, v.buf).is_some_and(|x| x.read(from + i, &mut b)) {
                    if let Some(x) = buf_mut(vm, rv.buf) {
                        x.write(rv.offset + i, &b);
                    }
                }
            }
        } else {
            for (n, k) in (start..end).enumerate() {
                let x = ta_get(vm, &v, k as f64);
                ta_set(vm, &rv, n as f64, &x)?;
            }
        }
    }
    Ok(Value::Obj(ro))
}

/// CompareTypedArrayElements.
fn compare(vm: &mut Vm, f: &Value, x: &Value, y: &Value) -> Res<f64> {
    if !f.is_undefined() {
        let r = vm.call(f, Value::Undefined, &[x.clone(), y.clone()])?;
        let n = vm.to_number(&r)?;
        return Ok(if n.is_nan() { 0.0 } else { n });
    }
    Ok(match (x, y) {
        (Value::BigInt(a), Value::BigInt(b)) => match a.cmp(b) {
            core::cmp::Ordering::Less => -1.0,
            core::cmp::Ordering::Equal => 0.0,
            core::cmp::Ordering::Greater => 1.0,
        },
        (Value::Num(a), Value::Num(b)) => {
            let (a, b) = (*a, *b);
            if a.is_nan() && b.is_nan() {
                0.0
            } else if a.is_nan() {
                1.0
            } else if b.is_nan() {
                -1.0
            } else if a < b {
                -1.0
            } else if a > b {
                1.0
            } else if a == 0.0 && b == 0.0 && a.is_sign_negative() && !b.is_sign_negative() {
                -1.0
            } else if a == 0.0 && b == 0.0 && !a.is_sign_negative() && b.is_sign_negative() {
                1.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    })
}

/// A stable merge sort with a comparator that may throw.
fn merge_sort(vm: &mut Vm, items: Vec<Value>, f: &Value) -> Res<Vec<Value>> {
    let n = items.len();
    let mut a = items;
    let mut width = 1;
    while width < n {
        let mut out = Vec::with_capacity(n);
        let mut i = 0;
        while i < n {
            let mid = (i + width).min(n);
            let end = (i + 2 * width).min(n);
            let (mut l, mut r) = (i, mid);
            while l < mid && r < end {
                vm.charge()?;
                if compare(vm, f, &a[r], &a[l])? < 0.0 {
                    out.push(a[r].clone());
                    r += 1;
                } else {
                    out.push(a[l].clone());
                    l += 1;
                }
            }
            out.extend_from_slice(&a[l..mid]);
            out.extend_from_slice(&a[r..end]);
            i = end;
        }
        a = out;
        width *= 2;
    }
    Ok(a)
}

pub fn ta_sort(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !f.is_undefined() && !vm.is_callable(&f) {
        return vm.type_error("The comparison function must be either a function or undefined");
    }
    let (o, v, len) = validate_write(vm, &t)?;
    let items: Vec<Value> = (0..len).map(|k| ta_get(vm, &v, k as f64)).collect();
    let sorted = merge_sort(vm, items, &f)?;
    for (j, x) in sorted.iter().enumerate() {
        ta_store(vm, &v, j as f64, x);
    }
    Ok(Value::Obj(o))
}

pub fn ta_to_sorted(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !f.is_undefined() && !vm.is_callable(&f) {
        return vm.type_error("The comparison function must be either a function or undefined");
    }
    let (_, v, len) = validate(vm, &t)?;
    let (ro, rv) = create_same_type(vm, v.ty, len)?;
    let items: Vec<Value> = (0..len).map(|k| ta_get(vm, &v, k as f64)).collect();
    let sorted = merge_sort(vm, items, &f)?;
    for (j, x) in sorted.iter().enumerate() {
        ta_store(vm, &rv, j as f64, x);
    }
    Ok(Value::Obj(ro))
}

pub fn ta_to_reversed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    let (ro, rv) = create_same_type(vm, v.ty, len)?;
    for k in 0..len {
        let x = ta_get(vm, &v, (len - k - 1) as f64);
        ta_store(vm, &rv, k as f64, &x);
    }
    Ok(Value::Obj(ro))
}

pub fn ta_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v, len) = validate(vm, &t)?;
    let mut idx = vm.to_integer_or_infinity(&arg(args, 0))?;
    if idx.is_finite() && idx < 0.0 {
        idx += len as f64;
    }
    let value = to_element(vm, v.ty, &arg(args, 1))?;
    if !valid_index(vm, &v, idx) {
        return vm.throw("RangeError", "Invalid typed array index");
    }
    let (ro, rv) = create_same_type(vm, v.ty, len)?;
    for k in 0..len {
        let x = if k as f64 == idx { value.clone() } else { ta_get(vm, &v, k as f64) };
        ta_set(vm, &rv, k as f64, &x)?;
    }
    Ok(Value::Obj(ro))
}

pub fn ta_subarray(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, v) = this_ta(vm, &t, "TypedArray.prototype.subarray")?;
    let src_len = ta_length(vm, &v).unwrap_or(0);
    let start = clamped_index(vm, &arg(args, 0), src_len)?;
    let begin = v.offset + start * v.ty.size();
    let e = arg(args, 1);
    if v.len.is_none() && e.is_undefined() {
        let (ro, _) = species_create_read(vm, o, v.ty, &[Value::Obj(v.buf), Value::Num(begin as f64)])?;
        return Ok(Value::Obj(ro));
    }
    let end = if e.is_undefined() { src_len } else { clamped_index(vm, &e, src_len)? };
    let n = end.saturating_sub(start);
    let (ro, _) = species_create_read(vm, o, v.ty, &[Value::Obj(v.buf), Value::Num(begin as f64), Value::Num(n as f64)])?;
    Ok(Value::Obj(ro))
}

// ---------------------------------------------------------------------- DataView (25.3)

pub fn dv_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor DataView requires 'new'") };
    let b = match arg(args, 0) {
        Value::Obj(o) if buf_ref(vm, o).is_some() => o,
        _ => return vm.type_error("First argument to DataView constructor must be an ArrayBuffer"),
    };
    let offset = to_index(vm, &arg(args, 1))?;
    let Some(bl) = buf_len(vm, b) else { return vm.type_error("ArrayBuffer is detached") };
    if offset > bl as f64 {
        return vm.throw("RangeError", "Start offset is outside the bounds of the buffer");
    }
    let fixed = is_fixed(vm, b);
    let bl_arg = arg(args, 2);
    let view_len = if bl_arg.is_undefined() {
        if fixed { Some(bl as f64 - offset) } else { None }
    } else {
        let l = to_index(vm, &bl_arg)?;
        if offset + l > bl as f64 {
            return vm.throw("RangeError", "Invalid DataView length");
        }
        Some(l)
    };
    let default = vm.intr.dataview_proto;
    let proto = vm.proto_from_ctor(nt, default)?;
    let Some(bl) = buf_len(vm, b) else { return vm.type_error("ArrayBuffer is detached") };
    if offset > bl as f64 {
        return vm.throw("RangeError", "Start offset is outside the bounds of the buffer");
    }
    if let (false, Some(l)) = (bl_arg.is_undefined(), view_len) {
        if offset + l > bl as f64 {
            return vm.throw("RangeError", "Invalid DataView length");
        }
    }
    let v = View { ty: Ty::U8, buf: b, offset: offset as usize, len: view_len.map(|l| l as usize) };
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::DataView(v)))))
}

fn this_dv(vm: &mut Vm, t: &Value, name: &str) -> Res<View> {
    if let Value::Obj(o) = t {
        if let Kind::DataView(v) = &vm.obj(*o).kind {
            return Ok(*v);
        }
    }
    let m = alloc::format!("{name} called on incompatible receiver");
    vm.type_error(&m)
}

/// GetViewByteLength; None when out of bounds.
fn dv_length(vm: &Vm, v: &View) -> Option<usize> {
    let bl = buf_len(vm, v.buf)?;
    if v.offset > bl {
        return None;
    }
    match v.len {
        None => Some(bl - v.offset),
        Some(n) => {
            if v.offset + n > bl { None } else { Some(n) }
        }
    }
}

pub fn dv_buffer(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = this_dv(vm, &t, "get DataView.prototype.buffer")?;
    Ok(Value::Obj(v.buf))
}

pub fn dv_byte_length(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = this_dv(vm, &t, "get DataView.prototype.byteLength")?;
    match dv_length(vm, &v) {
        Some(n) => Ok(Value::Num(n as f64)),
        None => Ok(Value::Num(0.0)),
    }
}

pub fn dv_byte_offset(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = this_dv(vm, &t, "get DataView.prototype.byteOffset")?;
    match dv_length(vm, &v) {
        Some(_) => Ok(Value::Num(v.offset as f64)),
        None => Ok(Value::Num(0.0)),
    }
}

fn dv_ty(vm: &Vm) -> Ty {
    current_ty(vm)
}

/// DataView.prototype.getXxx (GetViewValue); the element type is the native function's data.
pub fn dv_get(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let ty = dv_ty(vm);
    let v = this_dv(vm, &t, "DataView.prototype.get")?;
    let idx = to_index(vm, &arg(args, 0))?;
    let little = vm.to_boolean(&arg(args, 1));
    let Some(size) = dv_length(vm, &v) else { return vm.type_error("DataView is detached or out of bounds") };
    if idx + ty.size() as f64 > size as f64 {
        return vm.throw("RangeError", "Offset is outside the bounds of the DataView");
    }
    Ok(read_raw(vm, v.buf, idx as usize + v.offset, ty, little))
}

pub fn dv_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let ty = dv_ty(vm);
    let v = this_dv(vm, &t, "DataView.prototype.set")?;
    if is_immutable(vm, v.buf) {
        return vm.type_error("Cannot write to a DataView of an immutable ArrayBuffer");
    }
    let idx = to_index(vm, &arg(args, 0))?;
    let num = to_element(vm, ty, &arg(args, 1))?;
    let little = vm.to_boolean(&arg(args, 2));
    let Some(size) = dv_length(vm, &v) else { return vm.type_error("DataView is detached or out of bounds") };
    if idx + ty.size() as f64 > size as f64 {
        return vm.throw("RangeError", "Offset is outside the bounds of the DataView");
    }
    write_raw(vm, v.buf, idx as usize + v.offset, ty, &num, little);
    Ok(Value::Undefined)
}

/// DataView method name stem for an element type ("Int8", "BigUint64" …).
pub fn dv_stem(ty: Ty) -> &'static str {
    match ty {
        Ty::I8 => "Int8",
        Ty::U8 | Ty::U8C => "Uint8",
        Ty::I16 => "Int16",
        Ty::U16 => "Uint16",
        Ty::I32 => "Int32",
        Ty::U32 => "Uint32",
        Ty::F16 => "Float16",
        Ty::F32 => "Float32",
        Ty::F64 => "Float64",
        Ty::BI64 => "BigInt64",
        Ty::BU64 => "BigUint64",
    }
}

/// Math.f16round (21.3.2.17).
pub fn math_f16round(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let n = vm.to_number(&arg(args, 0))?;
    Ok(Value::Num(f16_to_f64(f64_to_f16(n))))
}

// ---------------------------------------------------------------------- Atomics (25.4), one agent

/// ValidateIntegerTypedArray: the view (waitable = only Int32Array / BigInt64Array).
fn atomic_view(vm: &mut Vm, t: &Value, waitable: bool) -> Res<View> {
    let (_, v, _) = validate(vm, t)?;
    let ok = if waitable { matches!(v.ty, Ty::I32 | Ty::BI64) } else { !matches!(v.ty, Ty::U8C | Ty::F16 | Ty::F32 | Ty::F64) };
    if !ok {
        return vm.type_error("Atomics: invalid typed array type");
    }
    Ok(v)
}

/// ValidateIntegerTypedArray with ~write~ access: an immutable buffer is a TypeError.
fn atomic_view_write(vm: &mut Vm, t: &Value) -> Res<View> {
    let v = atomic_view(vm, t, false)?;
    if is_immutable(vm, v.buf) {
        return vm.type_error("Atomics: the typed array is backed by an immutable ArrayBuffer");
    }
    Ok(v)
}

/// ValidateAtomicAccess: the byte index of element `idx`.
fn atomic_index(vm: &mut Vm, v: &View, idx: &Value) -> Res<usize> {
    let len = ta_length(vm, v).unwrap_or(0);
    let i = to_index(vm, idx)?;
    if i >= len as f64 {
        return vm.throw("RangeError", "Atomics: index out of range");
    }
    Ok(i as usize * v.ty.size() + v.offset)
}

/// RevalidateAtomicAccess after the value conversions.
fn atomic_revalidate(vm: &mut Vm, v: &View, byte: usize) -> Res<()> {
    let Some(len) = ta_length(vm, v) else { return vm.type_error("Atomics: typed array is detached or out of bounds") };
    if byte >= v.offset + len * v.ty.size() {
        return vm.throw("RangeError", "Atomics: index out of range");
    }
    Ok(())
}

fn atomic_value(vm: &mut Vm, ty: Ty, x: &Value) -> Res<Value> {
    if ty.is_big() {
        Ok(Value::BigInt(Rc::new(crate::builtins::to_bigint(vm, x)?)))
    } else {
        let n = vm.to_integer_or_infinity(x)?;
        Ok(Value::Num(if n == 0.0 { 0.0 } else { n }))
    }
}

/// One indivisible read-modify-write of `n` bytes (GetModifySetValueInBuffer); `f` gives the new value, or None
/// to leave the old one. Returns the old one.
fn atomic_update(vm: &mut Vm, b: ObjId, byte: usize, n: usize, f: impl Fn(u64) -> Option<u64>) -> u64 {
    fn step(n: usize, f: impl Fn(u64) -> Option<u64>, read: impl FnOnce(&mut [u8]), write: impl FnOnce(&[u8])) -> u64 {
        let mut raw = [0u8; 8];
        read(&mut raw[..n]);
        let old = u64::from_le_bytes(raw);
        if let Some(new) = f(old) {
            write(&new.to_le_bytes()[..n]);
        }
        old
    }
    let Some(x) = buf_mut(vm, b) else { return 0 };
    if let Some(m) = x.mem.clone() {
        return m.locked(|| {
            step(n, f, |o| { m.read(byte, o); }, |w| { m.write(byte, w); })
        });
    }
    let Some(cell) = x.data.get_mut(byte..byte + n) else { return 0 };
    let old: Vec<u8> = cell.to_vec();
    step(n, f, |o| o.copy_from_slice(&old), |w| cell.copy_from_slice(w))
}

/// AtomicReadModifyWrite: 0 add, 1 and, 2 exchange, 3 or, 4 sub, 5 xor.
fn atomic_rmw(vm: &mut Vm, args: &[Value], op: u8) -> Res<Value> {
    let v = atomic_view_write(vm, &arg(args, 0))?;
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    let val = atomic_value(vm, v.ty, &arg(args, 2))?;
    atomic_revalidate(vm, &v, byte)?;
    let n = v.ty.size();
    let x = u64::from_le_bytes(encode(v.ty, &val));
    let old = atomic_update(vm, v.buf, byte, n, |old| {
        Some(match op {
            0 => old.wrapping_add(x),
            1 => old & x,
            2 => x,
            3 => old | x,
            4 => old.wrapping_sub(x),
            _ => old ^ x,
        })
    });
    Ok(decode(v.ty, &old.to_le_bytes()[..n]))
}

macro_rules! rmw {
    ($name:ident, $op:expr) => {
        pub fn $name(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
            atomic_rmw(vm, args, $op)
        }
    };
}

rmw!(atomics_add, 0);
rmw!(atomics_and, 1);
rmw!(atomics_exchange, 2);
rmw!(atomics_or, 3);
rmw!(atomics_sub, 4);
rmw!(atomics_xor, 5);

pub fn atomics_load(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = atomic_view(vm, &arg(args, 0), false)?;
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    atomic_revalidate(vm, &v, byte)?;
    let n = v.ty.size();
    let cur = atomic_update(vm, v.buf, byte, n, |_| None);
    Ok(decode(v.ty, &cur.to_le_bytes()[..n]))
}

pub fn atomics_store(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = atomic_view_write(vm, &arg(args, 0))?;
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    let val = atomic_value(vm, v.ty, &arg(args, 2))?;
    atomic_revalidate(vm, &v, byte)?;
    let x = u64::from_le_bytes(encode(v.ty, &val));
    atomic_update(vm, v.buf, byte, v.ty.size(), |_| Some(x));
    Ok(val)
}

pub fn atomics_compare_exchange(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = atomic_view_write(vm, &arg(args, 0))?;
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    let expected = atomic_value(vm, v.ty, &arg(args, 2))?;
    let replacement = atomic_value(vm, v.ty, &arg(args, 3))?;
    atomic_revalidate(vm, &v, byte)?;
    let n = v.ty.size();
    let exp = u64::from_le_bytes(encode(v.ty, &expected)) & low_bytes(n);
    let rep = u64::from_le_bytes(encode(v.ty, &replacement));
    let old = atomic_update(vm, v.buf, byte, n, |old| (old == exp).then_some(rep));
    Ok(decode(v.ty, &old.to_le_bytes()[..n]))
}

fn low_bytes(n: usize) -> u64 {
    if n == 8 { u64::MAX } else { (1u64 << (8 * n)) - 1 }
}

pub fn atomics_is_lock_free(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let n = vm.to_integer_or_infinity(&arg(args, 0))?;
    Ok(Value::Bool(n == 1.0 || n == 2.0 || n == 4.0 || n == 8.0))
}

/// A wait that was accepted: the memory, the waiter's place in its list, when it ends (host clock, ms).
struct Waiting {
    mem: SharedBlock,
    place: usize,
    until: f64,
}

/// DoWait up to the waiting itself: Err(text) is an answer known at once.
fn begin_wait(vm: &mut Vm, args: &[Value], sync: bool) -> Res<Result<Waiting, &'static str>> {
    let v = atomic_view(vm, &arg(args, 0), true)?;
    let Some(mem) = buf_ref(vm, v.buf).and_then(|b| b.mem.clone()) else {
        return vm.type_error("Atomics.wait requires a shared typed array");
    };
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    let val = atomic_value(vm, v.ty, &arg(args, 2))?;
    let q = vm.to_number(&arg(args, 3))?;
    let timeout = if q.is_nan() { f64::INFINITY } else { q.max(0.0) };
    if sync && !vm.host.can_block() {
        return vm.type_error("Atomics.wait cannot be called in this context");
    }
    let n = v.ty.size();
    let want = u64::from_le_bytes(encode(v.ty, &val)) & low_bytes(n);
    // One more millisecond: the host's clock may count whole ones only.
    let until = vm.host.now_ms() + timeout + 1.0;
    let place = mem.locked(|| {
        let mut raw = [0u8; 8];
        mem.read(byte, &mut raw[..n]);
        if u64::from_le_bytes(raw) != want {
            return Err("not-equal");
        }
        if timeout == 0.0 {
            return Err("timed-out");
        }
        Ok(mem.add_waiter(byte))
    });
    match place {
        Err(text) => Ok(Err(text)),
        Ok(None) => vm.throw("RangeError", "too many waiters on one SharedArrayBuffer"),
        Ok(Some(place)) => Ok(Ok(Waiting { mem, place, until })),
    }
}

/// Atomics.wait: blocks this agent through the host until it is notified or the time is over.
pub fn atomics_wait(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let w = match begin_wait(vm, args, true)? {
        Ok(w) => w,
        Err(text) => return Ok(Value::str(text)),
    };
    loop {
        let left = w.until - vm.host.now_ms();
        if w.mem.take_waiter(w.place, left <= 0.0) {
            return Ok(Value::str("ok"));
        }
        if left <= 0.0 {
            return Ok(Value::str("timed-out"));
        }
        if !vm.host.pause(left.min(1.0)) {
            w.mem.take_waiter(w.place, true);
            return vm.fatal(crate::JsError::StepBudget);
        }
    }
}

pub fn atomics_notify(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = atomic_view(vm, &arg(args, 0), true)?;
    let byte = atomic_index(vm, &v, &arg(args, 1))?;
    let c = arg(args, 2);
    let count = if c.is_undefined() { f64::INFINITY } else { vm.to_integer_or_infinity(&c)?.max(0.0) };
    let n = buf_ref(vm, v.buf).and_then(|b| b.mem.as_ref()).map_or(0, |m| m.notify(byte, count));
    Ok(Value::Num(n as f64))
}

pub fn atomics_pause(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    match arg(args, 0) {
        Value::Undefined => Ok(Value::Undefined),
        Value::Num(n) if n.is_finite() && crate::math::FloatExt::trunc(n) == n => Ok(Value::Undefined),
        _ => vm.type_error("Atomics.pause: argument must be an integral Number"),
    }
}

/// A pending Atomics.waitAsync.
pub struct AsyncWait {
    wait: Waiting,
    pub promise: ObjId,
}

/// Atomics.waitAsync: the promise settles from `poll_waits`, which the job loop calls.
pub fn atomics_wait_async(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let w = begin_wait(vm, args, false)?;
    let result = vm.plain_object();
    let (is_async, value) = match w {
        Err(text) => (false, Value::str(text)),
        Ok(wait) => {
            let pp = vm.intr.promise_proto;
            let promise = crate::promise::new_promise(vm, pp);
            vm.waits.push(AsyncWait { wait, promise });
            (true, Value::Obj(promise))
        }
    };
    vm.create_data(result, vm.key("async"), Value::Bool(is_async))?;
    vm.create_data(result, vm.key("value"), value)?;
    Ok(Value::Obj(result))
}

/// Settles the promises of the asynchronous waits that were notified or ran out of time.
pub fn poll_waits(vm: &mut Vm) {
    if vm.waits.is_empty() {
        return;
    }
    let now = vm.host.now_ms();
    let mut done = Vec::new();
    vm.waits.retain(|w| {
        let late = now >= w.wait.until;
        let woken = w.wait.mem.take_waiter(w.wait.place, late);
        if woken || late {
            done.push((w.promise, woken));
        }
        !(woken || late)
    });
    for (p, woken) in done {
        crate::promise::fulfill_promise(vm, p, Value::str(if woken { "ok" } else { "timed-out" }));
    }
}
