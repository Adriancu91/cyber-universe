//! String.prototype, the rest (ECMA-262 22.1.3, annex B.2.2): the methods that were missing, the string paths
//! of replace / replaceAll / split / match / search (the RegExp paths go through @@replace … of the argument),
//! GetSubstitution, case mapping on UTF-16 (lone surrogates kept), String.raw / String.fromCodePoint.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

const MAX_LEN: usize = 1 << 29;

fn require_coercible(vm: &mut Vm, t: &Value, name: &str) -> Res<()> {
    if t.is_nullish() {
        let m = alloc::format!("String.prototype.{name} called on null or undefined");
        return vm.type_error(&m);
    }
    Ok(())
}

fn this_str(vm: &mut Vm, t: &Value, name: &str) -> Res<JsStr> {
    require_coercible(vm, t, name)?;
    vm.to_string(t)
}

fn s(units: Vec<u16>) -> Value {
    Value::Str(JsStr::from_units(units))
}

fn sl(units: &[u16]) -> Value {
    Value::Str(JsStr::from_slice(units))
}

fn index_of(h: &[u16], n: &[u16], from: usize) -> Option<usize> {
    if from > h.len() {
        return None;
    }
    if n.is_empty() {
        return Some(from);
    }
    if n.len() > h.len() {
        return None;
    }
    // The first unit is looked for along the text; the rest is compared only where it is found.
    let (first, rest) = (n[0], &n[1..]);
    let last = h.len() - n.len();
    let mut i = from;
    while i <= last {
        i += h.get(i..=last)?.iter().position(|&c| c == first)?;
        if h.get(i + 1..i + n.len()) == Some(rest) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// IsRegExp (7.2.6).
pub fn is_regexp(vm: &mut Vm, v: &Value) -> Res<bool> {
    let Value::Obj(o) = v else { return Ok(false) };
    let m = vm.wk.match_;
    let matcher = vm.get(*o, &PropKey::Sym(m))?;
    if !matcher.is_undefined() {
        return Ok(vm.to_boolean(&matcher));
    }
    Ok(matches!(vm.obj(*o).kind, Kind::RegExp { .. }))
}

/// CodePointAt: (code point, code units).
fn code_point_at(u: &[u16], i: usize) -> (u32, usize) {
    let a = u[i];
    if (0xD800..0xDC00).contains(&a) {
        if let Some(&b) = u.get(i + 1) {
            if (0xDC00..0xE000).contains(&b) {
                return (0x10000 + (((a as u32) - 0xD800) << 10) + (b as u32 - 0xDC00), 2);
            }
        }
    }
    (a as u32, 1)
}

fn push_cp(out: &mut Vec<u16>, cp: u32) {
    crate::lexer::push_utf16(out, cp);
}

fn is_ws(c: u16) -> bool {
    char::from_u32(c as u32).is_some_and(|c| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c))
}

/// TrimString: 0 both, 1 start, 2 end.
fn trim(u: &[u16], which: u8) -> Vec<u16> {
    let mut a = 0;
    let mut b = u.len();
    if which != 2 {
        while a < b && is_ws(u[a]) {
            a += 1;
        }
    }
    if which != 1 {
        while b > a && is_ws(u[b - 1]) {
            b -= 1;
        }
    }
    u[a..b].to_vec()
}

pub fn trim_start(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "trimStart")?;
    Ok(s(trim(x.units(), 1)))
}
pub fn trim_end(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "trimEnd")?;
    Ok(s(trim(x.units(), 2)))
}
pub fn trim_both(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "trim")?;
    Ok(s(trim(x.units(), 0)))
}

/// Case mapping over UTF-16: valid runs go through Unicode full case mapping (with the final sigma rule),
/// lone surrogates stay as they are.
fn map_case(u: &[u16], upper: bool) -> Vec<u16> {
    let mut out = Vec::with_capacity(u.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut Vec<u16>| {
        if !run.is_empty() {
            let m = if upper { run.to_uppercase() } else { run.to_lowercase() };
            out.extend(m.encode_utf16());
            run.clear();
        }
    };
    let mut i = 0;
    while i < u.len() {
        let (cp, n) = code_point_at(u, i);
        match char::from_u32(cp) {
            Some(c) => run.push(c),
            None => {
                flush(&mut run, &mut out);
                out.push(u[i]);
            }
        }
        i += n;
    }
    flush(&mut run, &mut out);
    out
}

pub fn to_upper(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "toUpperCase")?;
    Ok(s(map_case(x.units(), true)))
}
pub fn to_lower(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "toLowerCase")?;
    Ok(s(map_case(x.units(), false)))
}

pub fn at(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "at")?;
    let len = x.len() as f64;
    let rel = vm.to_integer_or_infinity(&arg(args, 0))?;
    let k = if rel >= 0.0 { rel } else { len + rel };
    if k < 0.0 || k >= len {
        return Ok(Value::Undefined);
    }
    Ok(sl(&[x.units()[k as usize]]))
}

pub fn code_point_at_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "codePointAt")?;
    let p = vm.to_integer_or_infinity(&arg(args, 0))?;
    if p < 0.0 || p >= x.len() as f64 {
        return Ok(Value::Undefined);
    }
    Ok(Value::Num(code_point_at(x.units(), p as usize).0 as f64))
}

pub fn concat(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "concat")?;
    let mut out = x.units().to_vec();
    for a in args {
        let y = vm.to_string(a)?;
        out.extend_from_slice(y.units());
        if out.len() > MAX_LEN {
            return vm.throw("RangeError", "Invalid string length");
        }
    }
    Ok(s(out))
}

fn search_args(vm: &mut Vm, t: &Value, args: &[Value], name: &str) -> Res<(JsStr, JsStr)> {
    let x = this_str(vm, t, name)?;
    if is_regexp(vm, &arg(args, 0))? {
        let m = alloc::format!("First argument to String.prototype.{name} must not be a regular expression");
        return vm.type_error(&m);
    }
    let y = vm.to_string(&arg(args, 0))?;
    Ok((x, y))
}

pub fn includes(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (x, y) = search_args(vm, &t, args, "includes")?;
    let p = vm.to_integer_or_infinity(&arg(args, 1))?.clamp(0.0, x.len() as f64) as usize;
    Ok(Value::Bool(index_of(x.units(), y.units(), p).is_some()))
}

pub fn starts_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (x, y) = search_args(vm, &t, args, "startsWith")?;
    let p = vm.to_integer_or_infinity(&arg(args, 1))?.clamp(0.0, x.len() as f64) as usize;
    Ok(Value::Bool(x.units()[p..].starts_with(y.units())))
}

pub fn ends_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (x, y) = search_args(vm, &t, args, "endsWith")?;
    let e = arg(args, 1);
    let end = if e.is_undefined() { x.len() } else { vm.to_integer_or_infinity(&e)?.clamp(0.0, x.len() as f64) as usize };
    Ok(Value::Bool(x.units()[..end].ends_with(y.units())))
}

pub fn last_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "lastIndexOf")?;
    let y = vm.to_string(&arg(args, 0))?;
    let n = vm.to_number(&arg(args, 1))?;
    let pos = if n.is_nan() { f64::INFINITY } else { vm.to_integer_or_infinity(&Value::Num(n))? };
    let len = x.len();
    let start = pos.clamp(0.0, len as f64) as usize;
    let sl = y.len();
    if sl > len {
        return Ok(Value::Num(-1.0));
    }
    let mut i = start.min(len - sl) as isize;
    while i >= 0 {
        let k = i as usize;
        if &x.units()[k..k + sl] == y.units() {
            return Ok(Value::Num(k as f64));
        }
        i -= 1;
    }
    Ok(Value::Num(-1.0))
}

pub fn is_well_formed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "isWellFormed")?;
    let u = x.units();
    let mut i = 0;
    while i < u.len() {
        let (cp, n) = code_point_at(u, i);
        if (0xD800..0xE000).contains(&cp) {
            return Ok(Value::Bool(false));
        }
        i += n;
    }
    Ok(Value::Bool(true))
}

pub fn to_well_formed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "toWellFormed")?;
    let u = x.units();
    let mut out = Vec::with_capacity(u.len());
    let mut i = 0;
    while i < u.len() {
        let (cp, n) = code_point_at(u, i);
        if (0xD800..0xE000).contains(&cp) {
            out.push(0xFFFD);
        } else {
            out.extend_from_slice(&u[i..i + n]);
        }
        i += n;
    }
    Ok(s(out))
}

fn pad(vm: &mut Vm, t: Value, args: &[Value], start: bool) -> Res<Value> {
    let x = this_str(vm, &t, if start { "padStart" } else { "padEnd" })?;
    let l = vm.to_length(&arg(args, 0))?;
    let len = x.len();
    if l <= len as f64 {
        return Ok(Value::Str(x));
    }
    let f = arg(args, 1);
    let fill = if f.is_undefined() { JsStr::from_str(" ") } else { vm.to_string(&f)? };
    if fill.is_empty() {
        return Ok(Value::Str(x));
    }
    if l > MAX_LEN as f64 {
        return vm.throw("RangeError", "Invalid string length");
    }
    let need = l as usize - len;
    let mut filler: Vec<u16> = fill.units().iter().copied().cycle().take(need).collect();
    let out = if start {
        filler.extend_from_slice(x.units());
        filler
    } else {
        let mut o = x.units().to_vec();
        o.extend(filler);
        o
    };
    Ok(s(out))
}

pub fn pad_start(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    pad(vm, t, args, true)
}
pub fn pad_end(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    pad(vm, t, args, false)
}

pub fn locale_compare(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "localeCompare")?;
    let y = vm.to_string(&arg(args, 0))?;
    vm.charge_n((x.len() + y.len()) as u64)?;
    // Canonically equivalent strings compare equal; otherwise the order is by code point.
    let nfc = |s: &JsStr| alloc::string::String::from_utf16_lossy(&crate::normalize::normalize(s.units(), true, false));
    Ok(Value::Num(match nfc(&x).cmp(&nfc(&y)) {
        core::cmp::Ordering::Less => -1.0,
        core::cmp::Ordering::Equal => 0.0,
        core::cmp::Ordering::Greater => 1.0,
    }))
}

pub fn normalize(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "normalize")?;
    let f = arg(args, 0);
    let form = if f.is_undefined() { JsStr::from_str("NFC") } else { vm.to_string(&f)? };
    if !["NFC", "NFD", "NFKC", "NFKD"].iter().any(|n| form.eq_str(n)) {
        return vm.throw("RangeError", "The normalization form should be one of NFC, NFD, NFKC, NFKD.");
    }
    vm.charge_n(x.len() as u64)?;
    let out = crate::normalize::normalize(x.units(), !form.eq_str("NFD") && !form.eq_str("NFKD"), form.eq_str("NFKC") || form.eq_str("NFKD"));
    Ok(Value::Str(JsStr::from_units(out)))
}

/// GetSubstitution (22.1.3.19.1).
pub fn get_substitution(vm: &mut Vm, matched: &[u16], st: &[u16], position: usize, captures: &[Value], named: &Value, template: &[u16]) -> Res<Vec<u16>> {
    let mut out = Vec::new();
    let mut i = 0;
    let d = |c: u16| (b'0' as u16..=b'9' as u16).contains(&c);
    while i < template.len() {
        let c = template[i];
        if c != b'$' as u16 || i + 1 >= template.len() {
            out.push(c);
            i += 1;
            continue;
        }
        let n = template[i + 1];
        if n == b'$' as u16 {
            out.push(b'$' as u16);
            i += 2;
        } else if n == b'`' as u16 {
            out.extend_from_slice(&st[..position.min(st.len())]);
            i += 2;
        } else if n == b'&' as u16 {
            out.extend_from_slice(matched);
            i += 2;
        } else if n == b'\'' as u16 {
            let tail = (position + matched.len()).min(st.len());
            out.extend_from_slice(&st[tail..]);
            i += 2;
        } else if d(n) {
            let two = i + 2 < template.len() && d(template[i + 2]);
            let mut digits = if two { 2 } else { 1 };
            let mut index = (n - b'0' as u16) as usize;
            if two {
                index = index * 10 + (template[i + 2] - b'0' as u16) as usize;
            }
            if index > captures.len() && digits == 2 {
                digits = 1;
                index = (n - b'0' as u16) as usize;
            }
            if index >= 1 && index <= captures.len() {
                let cap = &captures[index - 1];
                if !cap.is_undefined() {
                    let cs = vm.to_string(cap)?;
                    out.extend_from_slice(cs.units());
                }
            } else {
                out.extend_from_slice(&template[i..i + 1 + digits]);
            }
            i += 1 + digits;
        } else if n == b'<' as u16 {
            let gt = template[i..].iter().position(|&c| c == b'>' as u16);
            match (gt, named.is_undefined()) {
                (Some(g), false) => {
                    let name = JsStr::from_slice(&template[i + 2..i + g]);
                    let cap = vm.get_v(named, &PropKey::Str(name))?;
                    if !cap.is_undefined() {
                        let cs = vm.to_string(&cap)?;
                        out.extend_from_slice(cs.units());
                    }
                    i += g + 1;
                }
                _ => {
                    out.extend_from_slice(&template[i..i + 2]);
                    i += 2;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
        if out.len() > MAX_LEN {
            return vm.throw("RangeError", "Invalid string length");
        }
    }
    Ok(out)
}

/// Calls `searchValue[sym](this, ...)` when the argument has that method (the RegExp protocol).
fn delegate(vm: &mut Vm, v: &Value, sym: SymId, this: &Value, rest: &[Value]) -> Res<Option<Value>> {
    if !matches!(v, Value::Obj(_)) {
        return Ok(None);
    }
    let m = vm.get_method_sym(v, sym)?;
    if m.is_undefined() {
        return Ok(None);
    }
    let mut a = vec![this.clone()];
    a.extend_from_slice(rest);
    Ok(Some(vm.call(&m, v.clone(), &a)?))
}

pub fn replace(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    require_coercible(vm, &t, "replace")?;
    let sv = arg(args, 0);
    let rv = arg(args, 1);
    let sym = vm.wk.replace;
    if let Some(r) = delegate(vm, &sv, sym, &t, &[rv.clone()])? {
        return Ok(r);
    }
    let st = vm.to_string(&t)?;
    let ss = vm.to_string(&sv)?;
    let functional = vm.is_callable(&rv);
    let template = if functional { None } else { Some(vm.to_string(&rv)?) };
    let Some(pos) = index_of(st.units(), ss.units(), 0) else { return Ok(Value::Str(st)) };
    let replacement = match &template {
        None => {
            let r = vm.call(&rv, Value::Undefined, &[Value::Str(ss.clone()), Value::Num(pos as f64), Value::Str(st.clone())])?;
            vm.to_string(&r)?.units().to_vec()
        }
        Some(tp) => get_substitution(vm, ss.units(), st.units(), pos, &[], &Value::Undefined, tp.units())?,
    };
    let u = st.units();
    let mut out = u[..pos].to_vec();
    out.extend(replacement);
    out.extend_from_slice(&u[pos + ss.len()..]);
    Ok(s(out))
}

pub fn replace_all(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    require_coercible(vm, &t, "replaceAll")?;
    let sv = arg(args, 0);
    let rv = arg(args, 1);
    if matches!(sv, Value::Obj(_)) {
        if is_regexp(vm, &sv)? {
            let flags = vm.get_v(&sv, &vm.key("flags"))?;
            if flags.is_nullish() {
                return vm.type_error("flags is null or undefined");
            }
            let f = vm.to_string(&flags)?;
            if !f.units().contains(&(b'g' as u16)) {
                return vm.type_error("String.prototype.replaceAll called with a non-global RegExp argument");
            }
        }
        let sym = vm.wk.replace;
        if let Some(r) = delegate(vm, &sv, sym, &t, &[rv.clone()])? {
            return Ok(r);
        }
    }
    let st = vm.to_string(&t)?;
    let ss = vm.to_string(&sv)?;
    let functional = vm.is_callable(&rv);
    let template = if functional { None } else { Some(vm.to_string(&rv)?) };
    let u = st.units();
    let sl = ss.len();
    let adv = sl.max(1);
    let mut positions = Vec::new();
    let mut p = index_of(u, ss.units(), 0);
    while let Some(x) = p {
        vm.charge()?;
        positions.push(x);
        p = index_of(u, ss.units(), x + adv);
    }
    let mut end = 0;
    let mut out = Vec::new();
    for p in positions {
        out.extend_from_slice(&u[end..p]);
        let rep = match &template {
            None => {
                let r = vm.call(&rv, Value::Undefined, &[Value::Str(ss.clone()), Value::Num(p as f64), Value::Str(st.clone())])?;
                vm.to_string(&r)?.units().to_vec()
            }
            Some(tp) => get_substitution(vm, ss.units(), u, p, &[], &Value::Undefined, tp.units())?,
        };
        out.extend(rep);
        if out.len() > MAX_LEN {
            return vm.throw("RangeError", "Invalid string length");
        }
        end = p + sl;
    }
    if end < u.len() {
        out.extend_from_slice(&u[end..]);
    }
    Ok(s(out))
}

pub fn split(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    require_coercible(vm, &t, "split")?;
    let sep = arg(args, 0);
    let limit = arg(args, 1);
    let sym = vm.wk.split;
    if let Some(r) = delegate(vm, &sep, sym, &t, &[limit.clone()])? {
        return Ok(r);
    }
    let st = vm.to_string(&t)?;
    let lim = if limit.is_undefined() { u32::MAX } else { to_uint32(vm.to_number(&limit)?) };
    let r = vm.to_string(&sep)?;
    if lim == 0 {
        return Ok(Value::Obj(vm.new_array(Vec::new())));
    }
    if sep.is_undefined() {
        return Ok(Value::Obj(vm.new_array(vec![Value::Str(st)])));
    }
    let u = st.units();
    let mut out = Vec::new();
    if u.is_empty() {
        if !r.is_empty() {
            out.push(Value::Str(st.clone()));
        }
        return Ok(Value::Obj(vm.new_array(out)));
    }
    if r.is_empty() {
        for &c in u.iter().take(lim as usize) {
            out.push(sl(&[c]));
        }
        return Ok(Value::Obj(vm.new_array(out)));
    }
    // A text cut in full is often cut again the same way: its pieces are kept (part 362). The steps are counted
    // as when cutting (one for each separator found) and the array is always a new one.
    let keep = lim == u32::MAX && u.len() <= 16_384;
    if keep {
        if let Some(out) = vm.split_memo(&st, &r) {
            if out.len() > 1 {
                vm.charge_n(out.len() as u64 - 2)?;
            }
            return Ok(Value::Obj(vm.new_array(out)));
        }
    }
    let mut start = 0;
    while let Some(i) = index_of(u, r.units(), start) {
        vm.charge()?;
        out.push(Value::Str(vm.piece(&u[start..i])));
        if out.len() as u32 >= lim {
            return Ok(Value::Obj(vm.new_array(out)));
        }
        start = i + r.len();
    }
    out.push(Value::Str(vm.piece(&u[start..])));
    if keep {
        vm.split_keep(&st, &r, &out);
    }
    Ok(Value::Obj(vm.new_array(out)))
}

/// RegExpCreate(pattern, flags).
fn regexp_create(vm: &mut Vm, pattern: &Value, flags: &str) -> Res<Value> {
    crate::regexp_builtins::regexp_create(vm, pattern, &Value::str(flags))
}

fn match_like(vm: &mut Vm, t: Value, args: &[Value], sym: SymId, flags: &str, name: &str) -> Res<Value> {
    require_coercible(vm, &t, name)?;
    let rx = arg(args, 0);
    if let Some(r) = delegate(vm, &rx, sym, &t, &[])? {
        return Ok(r);
    }
    let st = vm.to_string(&t)?;
    let re = regexp_create(vm, &rx, flags)?;
    let m = vm.get_v(&re, &PropKey::Sym(sym))?;
    vm.call(&m, re, &[Value::Str(st)])
}

pub fn match_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let sym = vm.wk.match_;
    match_like(vm, t, args, sym, "", "match")
}

pub fn search(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let sym = vm.wk.search;
    match_like(vm, t, args, sym, "", "search")
}

pub fn match_all(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    require_coercible(vm, &t, "matchAll")?;
    let rx = arg(args, 0);
    if matches!(rx, Value::Obj(_)) && is_regexp(vm, &rx)? {
        let flags = vm.get_v(&rx, &vm.key("flags"))?;
        if flags.is_nullish() {
            return vm.type_error("flags is null or undefined");
        }
        let f = vm.to_string(&flags)?;
        if !f.units().contains(&(b'g' as u16)) {
            return vm.type_error("String.prototype.matchAll called with a non-global RegExp argument");
        }
    }
    let sym = vm.wk.match_all;
    match_like(vm, t, args, sym, "g", "matchAll")
}

/// B.2.2.1 String.prototype.substr.
pub fn substr(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_str(vm, &t, "substr")?;
    let size = x.len() as f64;
    let mut st = vm.to_integer_or_infinity(&arg(args, 0))?;
    if st == f64::NEG_INFINITY {
        st = 0.0;
    } else if st < 0.0 {
        st = (size + st).max(0.0);
    } else {
        st = st.min(size);
    }
    let l = arg(args, 1);
    let len = if l.is_undefined() { size } else { vm.to_integer_or_infinity(&l)? };
    let len = len.clamp(0.0, size);
    let end = (st + len).min(size);
    if st >= end {
        return Ok(Value::str(""));
    }
    Ok(sl(&x.units()[st as usize..end as usize]))
}

/// B.2.2.2.1 CreateHTML; the tag and attribute name come from the native function's data.
fn create_html(vm: &mut Vm, t: Value, args: &[Value], tag: &str, attr: &str) -> Res<Value> {
    let x = this_str(vm, &t, tag)?;
    let mut out: Vec<u16> = Vec::new();
    out.push(b'<' as u16);
    out.extend(tag.encode_utf16());
    if !attr.is_empty() {
        let v = vm.to_string(&arg(args, 0))?;
        out.push(b' ' as u16);
        out.extend(attr.encode_utf16());
        out.extend("=\"".encode_utf16());
        for &c in v.units() {
            if c == b'"' as u16 {
                out.extend("&quot;".encode_utf16());
            } else {
                out.push(c);
            }
        }
        out.push(b'"' as u16);
    }
    out.push(b'>' as u16);
    out.extend_from_slice(x.units());
    out.extend("</".encode_utf16());
    out.extend(tag.encode_utf16());
    out.push(b'>' as u16);
    Ok(s(out))
}

macro_rules! html {
    ($name:ident, $tag:expr, $attr:expr) => {
        pub fn $name(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
            create_html(vm, t, args, $tag, $attr)
        }
    };
}

html!(anchor, "a", "name");
html!(big, "big", "");
html!(blink, "blink", "");
html!(bold, "b", "");
html!(fixed, "tt", "");
html!(fontcolor, "font", "color");
html!(fontsize, "font", "size");
html!(italics, "i", "");
html!(link, "a", "href");
html!(small, "small", "");
html!(strike, "strike", "");
html!(sub, "sub", "");
html!(sup, "sup", "");

pub fn raw(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let subs = if args.len() > 1 { &args[1..] } else { &[] };
    let cooked = vm.to_object(&arg(args, 0))?;
    let r = vm.get(cooked, &vm.key("raw"))?;
    let lits = vm.to_object(&r)?;
    let l = vm.get(lits, &vm.key("length"))?;
    let count = vm.to_length(&l)?;
    if count <= 0.0 {
        return Ok(Value::str(""));
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    loop {
        vm.charge()?;
        let lit = vm.get(lits, &PropKey::index(i as u32))?;
        let ls = vm.to_string(&lit)?;
        out.extend_from_slice(ls.units());
        if (i + 1) as f64 >= count {
            return Ok(s(out));
        }
        if i < subs.len() {
            let ss = vm.to_string(&subs[i])?;
            out.extend_from_slice(ss.units());
        }
        if out.len() > MAX_LEN {
            return vm.throw("RangeError", "Invalid string length");
        }
        i += 1;
    }
}

pub fn from_code_point(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut out = Vec::new();
    for a in args {
        let n = vm.to_number(a)?;
        if !n.is_finite() || crate::math::FloatExt::trunc(n) != n || !(0.0..=1114111.0).contains(&n) {
            let m = alloc::format!("Invalid code point {}", number_to_string(n));
            return vm.throw("RangeError", &m);
        }
        push_cp(&mut out, n as u32);
    }
    Ok(s(out))
}

pub fn setup(vm: &mut Vm, string_ctor: ObjId, string_proto: ObjId) {
    use crate::builtins::method;
    method(vm, string_ctor, "raw", 1, raw);
    method(vm, string_ctor, "fromCodePoint", 1, from_code_point);
    for (n, l, f) in [
        ("at", 1, at as NativeFn),
        ("codePointAt", 1, code_point_at_m),
        ("concat", 1, concat),
        ("includes", 1, includes),
        ("startsWith", 1, starts_with),
        ("endsWith", 1, ends_with),
        ("lastIndexOf", 1, last_index_of),
        ("isWellFormed", 0, is_well_formed),
        ("toWellFormed", 0, to_well_formed),
        ("padStart", 1, pad_start),
        ("padEnd", 1, pad_end),
        ("localeCompare", 1, locale_compare),
        ("normalize", 0, normalize),
        ("replace", 2, replace),
        ("replaceAll", 2, replace_all),
        ("split", 2, split),
        ("match", 1, match_m),
        ("matchAll", 1, match_all),
        ("search", 1, search),
        ("toUpperCase", 0, to_upper),
        ("toLowerCase", 0, to_lower),
        ("toLocaleUpperCase", 0, to_upper),
        ("toLocaleLowerCase", 0, to_lower),
        ("trim", 0, trim_both),
        ("substr", 2, substr),
        ("anchor", 1, anchor),
        ("big", 0, big),
        ("blink", 0, blink),
        ("bold", 0, bold),
        ("fixed", 0, fixed),
        ("fontcolor", 1, fontcolor),
        ("fontsize", 1, fontsize),
        ("italics", 0, italics),
        ("link", 1, link),
        ("small", 0, small),
        ("strike", 0, strike),
        ("sub", 0, sub),
        ("sup", 0, sup),
    ] {
        method(vm, string_proto, n, l, f);
    }
    let ts = method(vm, string_proto, "trimStart", 0, trim_start);
    let te = method(vm, string_proto, "trimEnd", 0, trim_end);
    if let Some(o) = vm.obj_mut(string_proto) {
        o.props.insert(PropKey::from_str("trimLeft"), Prop::data(Value::Obj(ts), true, false, true));
        o.props.insert(PropKey::from_str("trimRight"), Prop::data(Value::Obj(te), true, false, true));
    }
}
