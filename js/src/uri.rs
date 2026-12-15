//! URI handling functions (ECMA-262 19.2.6) and Annex B.2.1 `escape` / `unescape`.

use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

const HEX: &[u8; 16] = b"0123456789ABCDEF";
const URI_RESERVED: &str = ";/?:@&=+$,";
const URI_MARK: &str = "-_.!~*'()";

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn is_alnum(u: u16) -> bool {
    (u as u8 as u16 == u) && (u as u8).is_ascii_alphanumeric()
}

fn in_set(u: u16, set: &str) -> bool {
    u < 128 && set.as_bytes().contains(&(u as u8))
}

fn hex_val(u: u16) -> Option<u8> {
    match u {
        0x30..=0x39 => Some((u - 0x30) as u8),
        0x41..=0x46 => Some((u - 0x41 + 10) as u8),
        0x61..=0x66 => Some((u - 0x61 + 10) as u8),
        _ => None,
    }
}

fn push_byte(out: &mut Vec<u16>, b: u8) {
    out.push(b'%' as u16);
    out.push(HEX[(b >> 4) as usize] as u16);
    out.push(HEX[(b & 15) as usize] as u16);
}

/// Encode (19.2.6.5): `extra` = the characters kept besides the unreserved ones.
fn encode(vm: &mut Vm, s: &JsStr, extra: &str) -> Res<Value> {
    let u = s.units();
    let mut out: Vec<u16> = Vec::with_capacity(u.len());
    let mut k = 0;
    while k < u.len() {
        let c = u[k];
        if is_alnum(c) || in_set(c, URI_MARK) || in_set(c, extra) {
            out.push(c);
            k += 1;
            continue;
        }
        let cp: u32 = if (0xD800..0xDC00).contains(&c) {
            match u.get(k + 1) {
                Some(&d) if (0xDC00..0xE000).contains(&d) => {
                    k += 1;
                    0x10000 + (((c as u32) - 0xD800) << 10) + ((d as u32) - 0xDC00)
                }
                _ => return vm.throw("URIError", "URI malformed"),
            }
        } else if (0xDC00..0xE000).contains(&c) {
            return vm.throw("URIError", "URI malformed");
        } else {
            c as u32
        };
        k += 1;
        let mut buf = [0u8; 4];
        let n = match char::from_u32(cp) {
            Some(ch) => ch.encode_utf8(&mut buf).len(),
            None => return vm.throw("URIError", "URI malformed"),
        };
        for b in &buf[..n] {
            push_byte(&mut out, *b);
        }
        if out.len() % 4096 == 0 {
            vm.charge()?;
        }
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

fn octet_at(u: &[u16], k: usize) -> Option<u8> {
    if u.get(k) != Some(&(b'%' as u16)) {
        return None;
    }
    let h = hex_val(*u.get(k + 1)?)?;
    let l = hex_val(*u.get(k + 2)?)?;
    Some(h * 16 + l)
}

/// Decode (19.2.6.6): escapes of characters in `preserve` stay as they are.
fn decode(vm: &mut Vm, s: &JsStr, preserve: &str) -> Res<Value> {
    let u = s.units();
    let mut out: Vec<u16> = Vec::with_capacity(u.len());
    let mut k = 0;
    while k < u.len() {
        let c = u[k];
        if c != b'%' as u16 {
            out.push(c);
            k += 1;
            continue;
        }
        let Some(b) = octet_at(u, k) else { return vm.throw("URIError", "URI malformed") };
        let n = b.leading_ones() as usize;
        if n == 0 {
            if in_set(b as u16, preserve) {
                out.extend_from_slice(&u[k..k + 3]);
            } else {
                out.push(b as u16);
            }
            k += 3;
            continue;
        }
        if n == 1 || n > 4 {
            return vm.throw("URIError", "URI malformed");
        }
        let mut bytes = [b, 0, 0, 0];
        for (j, slot) in bytes.iter_mut().enumerate().take(n).skip(1) {
            match octet_at(u, k + 3 * j) {
                Some(x) if x & 0xC0 == 0x80 => *slot = x,
                _ => return vm.throw("URIError", "URI malformed"),
            }
        }
        // Rejects overlong forms, surrogates and values past U+10FFFF.
        let Ok(st) = core::str::from_utf8(&bytes[..n]) else { return vm.throw("URIError", "URI malformed") };
        let Some(ch) = st.chars().next() else { return vm.throw("URIError", "URI malformed") };
        let mut b16 = [0u16; 2];
        out.extend_from_slice(ch.encode_utf16(&mut b16));
        k += 3 * n;
        if out.len() % 4096 == 0 {
            vm.charge()?;
        }
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

fn encode_uri(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    encode(vm, &s, ";/?:@&=+$,#")
}

fn encode_uri_component(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    encode(vm, &s, "")
}

fn decode_uri(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    let mut preserve = alloc::string::String::from(URI_RESERVED);
    preserve.push('#');
    decode(vm, &s, &preserve)
}

fn decode_uri_component(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    decode(vm, &s, "")
}

/// escape (B.2.1.1).
fn escape(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    let mut out: Vec<u16> = Vec::with_capacity(s.len());
    for &c in s.units() {
        if is_alnum(c) || in_set(c, "@*_+-./") {
            out.push(c);
        } else if c < 256 {
            push_byte(&mut out, c as u8);
        } else {
            out.push(b'%' as u16);
            out.push(b'u' as u16);
            for sh in [12, 8, 4, 0] {
                out.push(HEX[((c >> sh) & 15) as usize] as u16);
            }
        }
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

/// unescape (B.2.1.2).
fn unescape(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    let u = s.units();
    let mut out: Vec<u16> = Vec::with_capacity(u.len());
    let mut k = 0;
    while k < u.len() {
        let c = u[k];
        if c == b'%' as u16 {
            if u.get(k + 1) == Some(&(b'u' as u16)) && k + 6 <= u.len() {
                let h: Option<Vec<u8>> = u[k + 2..k + 6].iter().map(|&x| hex_val(x)).collect();
                if let Some(h) = h {
                    out.push(h.iter().fold(0u16, |a, &d| a * 16 + d as u16));
                    k += 6;
                    continue;
                }
            }
            if k + 3 <= u.len() {
                if let (Some(h), Some(l)) = (hex_val(u[k + 1]), hex_val(u[k + 2])) {
                    out.push((h * 16 + l) as u16);
                    k += 3;
                    continue;
                }
            }
        }
        out.push(c);
        k += 1;
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

pub fn setup(vm: &mut Vm) {
    let g = vm.global;
    crate::builtins::method(vm, g, "encodeURI", 1, encode_uri);
    crate::builtins::method(vm, g, "encodeURIComponent", 1, encode_uri_component);
    crate::builtins::method(vm, g, "decodeURI", 1, decode_uri);
    crate::builtins::method(vm, g, "decodeURIComponent", 1, decode_uri_component);
    crate::builtins::method(vm, g, "escape", 1, escape);
    crate::builtins::method(vm, g, "unescape", 1, unescape);
}
