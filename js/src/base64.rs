//! Uint8Array to / from base64 and hex (the arraybuffer-base64 proposal tested by test262):
//! `Uint8Array.fromBase64`, `Uint8Array.fromHex`, `Uint8Array.prototype.{toBase64, toHex, setFromBase64,
//! setFromHex}`.

use crate::object::*;
use crate::typed::{Ty, View};
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::string::String;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// ValidateUint8Array.
fn validate_u8(vm: &mut Vm, t: &Value) -> Res<(ObjId, View)> {
    if let Value::Obj(o) = t {
        if let Some(v) = crate::typed::view_of(vm, *o) {
            if v.ty == Ty::U8 {
                return Ok((*o, v));
            }
        }
    }
    vm.type_error("this is not a Uint8Array")
}

/// GetOptionsObject.
fn options(vm: &mut Vm, v: &Value) -> Res<Option<ObjId>> {
    match v {
        Value::Undefined => Ok(None),
        Value::Obj(o) => Ok(Some(*o)),
        _ => vm.type_error("options must be an object"),
    }
}

fn opt_get(vm: &mut Vm, o: Option<ObjId>, k: &str) -> Res<Value> {
    match o {
        Some(o) => vm.get(o, &PropKey::from_str(k)),
        None => Ok(Value::Undefined),
    }
}

/// The "alphabet" option: true = base64url.
fn alphabet(vm: &mut Vm, o: Option<ObjId>) -> Res<bool> {
    let a = opt_get(vm, o, "alphabet")?;
    match &a {
        Value::Undefined => Ok(false),
        Value::Str(s) if s.eq_str("base64") => Ok(false),
        Value::Str(s) if s.eq_str("base64url") => Ok(true),
        _ => vm.type_error("alphabet must be \"base64\" or \"base64url\""),
    }
}

/// The "lastChunkHandling" option: 0 loose, 1 strict, 2 stop-before-partial.
fn last_chunk(vm: &mut Vm, o: Option<ObjId>) -> Res<u8> {
    let a = opt_get(vm, o, "lastChunkHandling")?;
    match &a {
        Value::Undefined => Ok(0),
        Value::Str(s) if s.eq_str("loose") => Ok(0),
        Value::Str(s) if s.eq_str("strict") => Ok(1),
        Value::Str(s) if s.eq_str("stop-before-partial") => Ok(2),
        _ => vm.type_error("lastChunkHandling must be \"loose\", \"strict\" or \"stop-before-partial\""),
    }
}

fn get_bytes(vm: &mut Vm, v: &View) -> Res<Vec<u8>> {
    let Some(len) = crate::typed::ta_length(vm, v) else { return vm.type_error("typed array is detached or out of bounds") };
    let data = crate::typed::buf_ref(vm, v.buf).map(|b| b.data.as_slice()).unwrap_or(&[]);
    Ok(data.get(v.offset..v.offset + len).map(|s| s.to_vec()).unwrap_or_default())
}

fn set_bytes(vm: &mut Vm, v: &View, bytes: &[u8]) {
    let off = v.offset;
    if let Some(b) = crate::typed::buf_mut(vm, v.buf) {
        for (i, x) in bytes.iter().enumerate() {
            if let Some(d) = b.data.get_mut(off + i) {
                *d = *x;
            }
        }
    }
}

fn new_u8(vm: &mut Vm, bytes: &[u8]) -> Res<Value> {
    let (o, v) = crate::typed::create_same_type(vm, Ty::U8, bytes.len())?;
    set_bytes(vm, &v, bytes);
    Ok(Value::Obj(o))
}

fn is_ws(c: u16) -> bool {
    matches!(c, 0x09 | 0x0A | 0x0C | 0x0D | 0x20)
}

fn sextet(c: u16) -> Option<u8> {
    if c > 127 {
        return None;
    }
    STD.iter().position(|&x| x as u16 == c).map(|p| p as u8)
}

/// DecodeBase64Chunk: Err(()) when strict and the unused bits are not zero.
fn decode_chunk(chunk: &[u8], strict: bool) -> Result<Vec<u8>, ()> {
    let mut c = [0u8; 4];
    for (i, x) in chunk.iter().enumerate() {
        c[i] = *x;
    }
    let n = ((c[0] as u32) << 18) | ((c[1] as u32) << 12) | ((c[2] as u32) << 6) | c[3] as u32;
    let b = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
    match chunk.len() {
        2 => {
            if strict && b[1] != 0 {
                return Err(());
            }
            Ok(alloc::vec![b[0]])
        }
        3 => {
            if strict && b[2] != 0 {
                return Err(());
            }
            Ok(alloc::vec![b[0], b[1]])
        }
        _ => Ok(b.to_vec()),
    }
}

/// FromBase64: (read, bytes, error?).
fn from_base64(s: &[u16], url: bool, last: u8, max: usize) -> (usize, Vec<u8>, bool) {
    let mut bytes = Vec::new();
    if max == 0 {
        return (0, bytes, false);
    }
    let mut read = 0;
    let mut chunk: Vec<u8> = Vec::new();
    let mut i = 0;
    let len = s.len();
    loop {
        while i < len && is_ws(s[i]) {
            i += 1;
        }
        if i == len {
            if !chunk.is_empty() {
                if last == 2 {
                    return (read, bytes, false);
                } else if last == 0 {
                    if chunk.len() == 1 {
                        return (read, bytes, true);
                    }
                    if let Ok(b) = decode_chunk(&chunk, false) {
                        bytes.extend(b);
                    }
                } else {
                    return (read, bytes, true);
                }
            }
            return (len, bytes, false);
        }
        let mut c = s[i];
        i += 1;
        if c == b'=' as u16 {
            if chunk.len() < 2 {
                return (read, bytes, true);
            }
            while i < len && is_ws(s[i]) {
                i += 1;
            }
            if chunk.len() == 2 {
                if i == len {
                    if last == 2 {
                        return (read, bytes, false);
                    }
                    return (read, bytes, true);
                }
                if s[i] == b'=' as u16 {
                    i += 1;
                    while i < len && is_ws(s[i]) {
                        i += 1;
                    }
                }
            }
            if i < len {
                return (read, bytes, true);
            }
            match decode_chunk(&chunk, last == 1) {
                Ok(b) => bytes.extend(b),
                Err(()) => return (read, bytes, true),
            }
            return (len, bytes, false);
        }
        if url {
            if c == b'+' as u16 || c == b'/' as u16 {
                return (read, bytes, true);
            }
            if c == b'-' as u16 {
                c = b'+' as u16;
            } else if c == b'_' as u16 {
                c = b'/' as u16;
            }
        }
        let Some(x) = sextet(c) else { return (read, bytes, true) };
        let remaining = max - bytes.len();
        if (remaining == 1 && chunk.len() == 2) || (remaining == 2 && chunk.len() == 3) {
            return (read, bytes, false);
        }
        chunk.push(x);
        if chunk.len() == 4 {
            if let Ok(b) = decode_chunk(&chunk, false) {
                bytes.extend(b);
            }
            chunk.clear();
            read = i;
            if bytes.len() == max {
                return (read, bytes, false);
            }
        }
    }
}

/// FromHex: (read, bytes, error?).
fn from_hex(s: &[u16], max: usize) -> (usize, Vec<u8>, bool) {
    let mut bytes = Vec::new();
    if s.len() % 2 != 0 {
        return (0, bytes, true);
    }
    let hv = |c: u16| -> Option<u8> {
        match c {
            0x30..=0x39 => Some((c - 0x30) as u8),
            0x41..=0x46 => Some((c - 0x41 + 10) as u8),
            0x61..=0x66 => Some((c - 0x61 + 10) as u8),
            _ => None,
        }
    };
    let mut read = 0;
    while read < s.len() && bytes.len() < max {
        match (hv(s[read]), hv(s[read + 1])) {
            (Some(h), Some(l)) => bytes.push(h * 16 + l),
            _ => return (read, bytes, true),
        }
        read += 2;
    }
    (read, bytes, false)
}

fn this_string(vm: &mut Vm, v: &Value) -> Res<JsStr> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        _ => vm.type_error("argument must be a string"),
    }
}

fn from_base64_static(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = this_string(vm, &arg(args, 0))?;
    let o = options(vm, &arg(args, 1))?;
    let url = alphabet(vm, o)?;
    let last = last_chunk(vm, o)?;
    let (_, bytes, err) = from_base64(s.units(), url, last, usize::MAX);
    if err {
        return vm.throw("SyntaxError", "invalid base64 string");
    }
    new_u8(vm, &bytes)
}

fn from_hex_static(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = this_string(vm, &arg(args, 0))?;
    let (_, bytes, err) = from_hex(s.units(), usize::MAX);
    if err {
        return vm.throw("SyntaxError", "invalid hex string");
    }
    new_u8(vm, &bytes)
}

fn result_object(vm: &mut Vm, read: usize, written: usize) -> Res<Value> {
    let o = vm.plain_object();
    vm.create_data(o, PropKey::from_str("read"), Value::Num(read as f64))?;
    vm.create_data(o, PropKey::from_str("written"), Value::Num(written as f64))?;
    Ok(Value::Obj(o))
}

fn set_from_base64(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = validate_u8(vm, &t)?;
    if crate::typed::is_immutable(vm, v.buf) {
        return vm.type_error("Cannot write to a Uint8Array backed by an immutable ArrayBuffer");
    }
    let s = this_string(vm, &arg(args, 0))?;
    let o = options(vm, &arg(args, 1))?;
    let url = alphabet(vm, o)?;
    let last = last_chunk(vm, o)?;
    let Some(len) = crate::typed::ta_length(vm, &v) else { return vm.type_error("typed array is detached or out of bounds") };
    let (read, bytes, err) = from_base64(s.units(), url, last, len);
    set_bytes(vm, &v, &bytes);
    if err {
        return vm.throw("SyntaxError", "invalid base64 string");
    }
    result_object(vm, read, bytes.len())
}

fn set_from_hex(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = validate_u8(vm, &t)?;
    if crate::typed::is_immutable(vm, v.buf) {
        return vm.type_error("Cannot write to a Uint8Array backed by an immutable ArrayBuffer");
    }
    let s = this_string(vm, &arg(args, 0))?;
    let Some(len) = crate::typed::ta_length(vm, &v) else { return vm.type_error("typed array is detached or out of bounds") };
    let (read, bytes, err) = from_hex(s.units(), len);
    set_bytes(vm, &v, &bytes);
    if err {
        return vm.throw("SyntaxError", "invalid hex string");
    }
    result_object(vm, read, bytes.len())
}

fn to_base64(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = validate_u8(vm, &t)?;
    let o = options(vm, &arg(args, 0))?;
    let url = alphabet(vm, o)?;
    let op = opt_get(vm, o, "omitPadding")?;
    let omit = vm.to_boolean(&op);
    let bytes = get_bytes(vm, &v)?;
    let mut out = String::new();
    for ch in bytes.chunks(3) {
        let n = ((ch[0] as u32) << 16) | ((*ch.get(1).unwrap_or(&0) as u32) << 8) | *ch.get(2).unwrap_or(&0) as u32;
        let idx = [(n >> 18) & 63, (n >> 12) & 63, (n >> 6) & 63, n & 63];
        let keep = ch.len() + 1;
        for (j, &k) in idx.iter().enumerate() {
            if j < keep {
                let mut c = STD[k as usize] as char;
                if url {
                    c = match c {
                        '+' => '-',
                        '/' => '_',
                        x => x,
                    };
                }
                out.push(c);
            } else if !omit {
                out.push('=');
            }
        }
    }
    Ok(Value::str(&out))
}

fn to_hex(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, v) = validate_u8(vm, &t)?;
    let bytes = get_bytes(vm, &v)?;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0'));
        out.push(char::from_digit((b & 15) as u32, 16).unwrap_or('0'));
    }
    Ok(Value::str(&out))
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let Some(c) = vm.intr.ta_ctors.get(Ty::U8.idx()).copied().flatten() else { return };
    method(vm, c, "fromBase64", 1, from_base64_static);
    method(vm, c, "fromHex", 1, from_hex_static);
    let p = match vm.obj(c).props.get(&PropKey::from_str("prototype")).map(|p| p.slot.clone()) {
        Some(Slot::Data(Value::Obj(p))) => p,
        _ => return,
    };
    method(vm, p, "toBase64", 0, to_base64);
    method(vm, p, "toHex", 0, to_hex);
    method(vm, p, "setFromBase64", 1, set_from_base64);
    method(vm, p, "setFromHex", 1, set_from_hex);
}
