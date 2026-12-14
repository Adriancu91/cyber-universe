//! Smaller built-ins: number formatting with exact digits (`toFixed`, `toExponential`, `toPrecision`),
//! Annex B `__defineGetter__` & co., `Error.isError`, the `Error.prototype.stack` accessor, `Object.groupBy`,
//! `Array.prototype.toLocaleString`, `JSON.rawJSON` / `JSON.isRawJSON`, `%AsyncIteratorPrototype%[@@asyncDispose]`.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::string::String;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

// ---------------------------------------------------------------------- exact decimal digits

/// The exact decimal expansion of finite x > 0: (digits, e) with x = d0.d1d2... × 10^e.
fn exact_digits(x: f64) -> (Vec<u8>, i32) {
    let s = alloc::format!("{:.800e}", x);
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let mut d: Vec<u8> = m.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    while d.len() > 1 && d.last() == Some(&0) {
        d.pop();
    }
    (d, e.parse::<i32>().unwrap_or(0))
}

/// Rounds the expansion to `n` significant digits, halves away from zero ("pick the larger n").
/// Returns the digits (exactly n) and the new exponent.
fn round_sig(d: &[u8], e: i32, n: usize) -> (Vec<u8>, i32) {
    let mut out: Vec<u8> = (0..n).map(|i| d.get(i).copied().unwrap_or(0)).collect();
    let up = d.get(n).is_some_and(|&x| x >= 5);
    let mut e = e;
    if up {
        let mut i = n;
        loop {
            if i == 0 {
                out.insert(0, 1);
                out.truncate(n.max(1));
                e += 1;
                break;
            }
            i -= 1;
            if out[i] == 9 {
                out[i] = 0;
            } else {
                out[i] += 1;
                break;
            }
        }
    }
    (out, e)
}

fn digits_str(d: &[u8]) -> String {
    d.iter().map(|&x| (b'0' + x) as char).collect()
}

/// Number.prototype.toFixed's digits for 0 <= |x| < 1e21.
pub fn to_fixed(x: f64, f: usize) -> String {
    let neg = x < 0.0;
    let ax = x.abs();
    let mut s = {
        let (d, e) = if ax == 0.0 { (alloc::vec![0u8], 0) } else { exact_digits(ax) };
        let nsig = e + 1 + f as i32;
        // n = round(x * 10^f) as a digit string.
        let n: String = if nsig < 0 {
            String::from("0")
        } else if nsig == 0 {
            if d.first().is_some_and(|&x| x >= 5) { String::from("1") } else { String::from("0") }
        } else {
            let (r, re) = round_sig(&d, e, nsig as usize);
            let mut t = digits_str(&r);
            if re > e {
                t.push('0');
            }
            t
        };
        let n = n.trim_start_matches('0');
        let n = if n.is_empty() { "0" } else { n };
        if f == 0 {
            String::from(n)
        } else {
            let mut m = String::from(n);
            if m.len() <= f {
                let pad = f + 1 - m.len();
                let mut z = String::new();
                for _ in 0..pad {
                    z.push('0');
                }
                z.push_str(&m);
                m = z;
            }
            let k = m.len() - f;
            alloc::format!("{}.{}", &m[..k], &m[k..])
        }
    };
    if neg {
        s.insert(0, '-');
    }
    s
}

fn exp_suffix(e: i32) -> String {
    if e >= 0 { alloc::format!("e+{e}") } else { alloc::format!("e-{}", -e) }
}

fn number_to_exponential(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = crate::builtins::this_number(vm, &t)?;
    let fd = arg(args, 0);
    let f = vm.to_integer_or_infinity(&fd)?;
    if !x.is_finite() {
        return Ok(Value::str(&number_to_string(x)));
    }
    if !(0.0..=100.0).contains(&f) {
        return vm.throw("RangeError", "toExponential() argument must be between 0 and 100");
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let ax = x.abs();
    let (digits, e): (Vec<u8>, i32) = if ax == 0.0 {
        (alloc::vec![0; f as usize + 1], 0)
    } else if fd.is_undefined() {
        // As few digits as possible: the digits of Number::toString.
        let (d, e) = shortest_digits(ax);
        (d, e)
    } else {
        let (d, e) = exact_digits(ax);
        round_sig(&d, e, f as usize + 1)
    };
    let mut m = String::new();
    m.push((b'0' + digits[0]) as char);
    if digits.len() > 1 {
        m.push('.');
        m.push_str(&digits_str(&digits[1..]));
    }
    Ok(Value::str(&alloc::format!("{sign}{m}{}", exp_suffix(e))))
}

/// The shortest round-tripping digits of x > 0 (as Number::toString picks them).
fn shortest_digits(x: f64) -> (Vec<u8>, i32) {
    let s = alloc::format!("{:e}", x);
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let d: Vec<u8> = m.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    (d, e.parse::<i32>().unwrap_or(0))
}

fn number_to_precision(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = crate::builtins::this_number(vm, &t)?;
    let pv = arg(args, 0);
    if pv.is_undefined() {
        return Ok(Value::str(&number_to_string(x)));
    }
    let p = vm.to_integer_or_infinity(&pv)?;
    if !x.is_finite() {
        return Ok(Value::str(&number_to_string(x)));
    }
    if !(1.0..=100.0).contains(&p) {
        return vm.throw("RangeError", "toPrecision() argument must be between 1 and 100");
    }
    let p = p as usize;
    let sign = if x < 0.0 { "-" } else { "" };
    let ax = x.abs();
    let (d, e) = if ax == 0.0 {
        (alloc::vec![0u8; p], 0)
    } else {
        let (d, e) = exact_digits(ax);
        round_sig(&d, e, p)
    };
    let m = digits_str(&d);
    if ax != 0.0 && (e < -6 || e >= p as i32) {
        let mut r = String::from(&m[..1]);
        if p != 1 {
            r.push('.');
            r.push_str(&m[1..]);
        }
        return Ok(Value::str(&alloc::format!("{sign}{r}{}", exp_suffix(e))));
    }
    if e == p as i32 - 1 {
        return Ok(Value::str(&alloc::format!("{sign}{m}")));
    }
    if e >= 0 {
        let k = e as usize + 1;
        return Ok(Value::str(&alloc::format!("{sign}{}.{}", &m[..k], &m[k..])));
    }
    let mut z = String::from("0.");
    for _ in 0..(-(e + 1)) {
        z.push('0');
    }
    Ok(Value::str(&alloc::format!("{sign}{z}{m}")))
}

fn number_to_locale_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = crate::builtins::this_number(vm, &t)?;
    Ok(Value::str(&number_to_string(x)))
}

// ---------------------------------------------------------------------- Annex B.2.2.2 - B.2.2.5

fn define_getter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let g = arg(args, 1);
    if !vm.is_callable(&g) {
        return vm.type_error("Object.prototype.__defineGetter__: Expecting function");
    }
    let k = vm.to_property_key(&arg(args, 0))?;
    let d = Desc { get: Some(g.as_obj()), enumerable: Some(true), configurable: Some(true), ..Desc::default() };
    vm.define_or_throw(o, k, d)?;
    Ok(Value::Undefined)
}

fn define_setter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let s = arg(args, 1);
    if !vm.is_callable(&s) {
        return vm.type_error("Object.prototype.__defineSetter__: Expecting function");
    }
    let k = vm.to_property_key(&arg(args, 0))?;
    let d = Desc { set: Some(s.as_obj()), enumerable: Some(true), configurable: Some(true), ..Desc::default() };
    vm.define_or_throw(o, k, d)?;
    Ok(Value::Undefined)
}

fn lookup(vm: &mut Vm, t: Value, args: &[Value], getter: bool) -> Res<Value> {
    let mut o = vm.to_object(&t)?;
    let k = vm.to_property_key(&arg(args, 0))?;
    loop {
        vm.charge()?;
        if let Some(d) = vm.get_own_prop(o, &k)? {
            if d.is_accessor() {
                let f = if getter { d.get } else { d.set };
                return Ok(f.flatten().map(Value::Obj).unwrap_or(Value::Undefined));
            }
            return Ok(Value::Undefined);
        }
        match vm.get_proto(o)? {
            Some(p) => o = p,
            None => return Ok(Value::Undefined),
        }
    }
}

fn lookup_getter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lookup(vm, t, args, true)
}

fn lookup_setter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lookup(vm, t, args, false)
}

// ---------------------------------------------------------------------- Error

fn error_is_error(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Obj(o) if matches!(vm.obj(o).kind, Kind::Error))))
}

fn error_stack_get(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("Error.prototype.stack getter called on non-object") };
    if !matches!(vm.obj(o).kind, Kind::Error) {
        return Ok(Value::Undefined);
    }
    Ok(Value::str(""))
}

fn error_stack_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("Error.prototype.stack setter called on non-object") };
    let v = arg(args, 0);
    if !matches!(v, Value::Str(_)) {
        return vm.type_error("Error.prototype.stack setter requires a string");
    }
    // SetterThatIgnoresPrototypeProperties(this, %Error.prototype%, "stack", v).
    if Some(o) == vm.intr.error_proto {
        return vm.type_error("Cannot set Error.prototype.stack");
    }
    let k = PropKey::from_str("stack");
    if vm.get_own_prop(o, &k)?.is_none() {
        if !vm.create_data(o, k, v)? {
            return vm.type_error("Cannot define property stack");
        }
    } else {
        vm.put(&Value::Obj(o), k, v, true)?;
    }
    Ok(Value::Undefined)
}

// ---------------------------------------------------------------------- Object.groupBy

fn object_group_by(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let items = arg(args, 0);
    let cb = arg(args, 1);
    if items.is_nullish() {
        return vm.type_error("Object.groupBy called on null or undefined");
    }
    if !vm.is_callable(&cb) {
        return vm.type_error("callback is not a function");
    }
    let (it, next) = vm.get_iterator(&items)?;
    let mut groups: Vec<(PropKey, Vec<Value>)> = Vec::new();
    let mut k = 0.0;
    loop {
        let Some(v) = vm.iter_step(&it, &next)? else { break };
        let key = match vm.call(&cb, Value::Undefined, &[v.clone(), Value::Num(k)]).and_then(|x| vm.to_property_key(&x)) {
            Ok(x) => x,
            Err(e) => {
                if vm.fatal.is_none() {
                    let _ = vm.iter_close(&it);
                }
                return Err(e);
            }
        };
        match groups.iter_mut().find(|(g, _)| *g == key) {
            Some((_, l)) => l.push(v),
            None => groups.push((key, alloc::vec![v])),
        }
        k += 1.0;
    }
    let o = vm.new_object(None);
    for (key, l) in groups {
        let a = vm.new_array(l);
        vm.create_data(o, key, Value::Obj(a))?;
    }
    Ok(Value::Obj(o))
}

// ---------------------------------------------------------------------- Array.prototype.toLocaleString

fn array_to_locale_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let lv = vm.get(o, &PropKey::from_str("length"))?;
    let len = vm.to_length(&lv)?;
    let mut out: Vec<u16> = Vec::new();
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        if k > 0.0 {
            out.push(b',' as u16);
        }
        let pk = vm.to_property_key(&Value::Num(k))?;
        let e = vm.get(o, &pk)?;
        if !e.is_nullish() {
            let f = vm.get_v(&e, &PropKey::from_str("toLocaleString"))?;
            let r = vm.call(&f, e, &[])?;
            let s = vm.to_string(&r)?;
            out.extend_from_slice(s.units());
        }
        k += 1.0;
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

// ---------------------------------------------------------------------- JSON.rawJSON / JSON.isRawJSON

fn json_raw(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?;
    let u = s.units();
    let bad = |c: u16| matches!(c, 0x09 | 0x0A | 0x0D | 0x20);
    if u.is_empty() || bad(u[0]) || bad(u[u.len() - 1]) {
        return vm.throw("SyntaxError", "Invalid value for JSON.rawJSON");
    }
    let text = s.to_rust();
    if !crate::json_check::is_valid_json(&text) || text.starts_with('{') || text.starts_with('[') {
        return vm.throw("SyntaxError", "Invalid value for JSON.rawJSON");
    }
    let o = vm.alloc(Object::new(None, Kind::RawJson));
    vm.create_data(o, PropKey::from_str("rawJSON"), Value::Str(s))?;
    vm.freeze(o);
    Ok(Value::Obj(o))
}

fn json_is_raw(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Obj(o) if matches!(vm.obj(o).kind, Kind::RawJson))))
}

// ---------------------------------------------------------------------- %AsyncIteratorPrototype%[@@asyncDispose]

fn async_iterator_dispose(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    let r = (|| -> Res<Value> {
        let ret = vm.get_method(&t, "return")?;
        if ret.is_undefined() {
            return Ok(Value::Undefined);
        }
        vm.call(&ret, t.clone(), &[Value::Undefined])
    })();
    match r {
        Ok(v) => {
            if v.is_undefined() {
                crate::promise::fulfill_promise(vm, p, Value::Undefined);
            } else {
                // Await the result, then resolve with undefined.
                let pc = vm.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
                match crate::promise::promise_resolve(vm, &pc, v) {
                    Ok(Value::Obj(inner)) => {
                        let f = vm.make_native("", 1, resolve_undefined, false);
                        if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(f) {
                            *data = Value::Obj(p);
                        }
                        let rj = vm.make_native("", 1, reject_with, false);
                        if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(rj) {
                            *data = Value::Obj(p);
                        }
                        crate::promise::perform_then(vm, inner, crate::promise::Handler::Js(Value::Obj(f)), crate::promise::Handler::Js(Value::Obj(rj)), None);
                    }
                    Ok(_) => crate::promise::fulfill_promise(vm, p, Value::Undefined),
                    Err(e) => {
                        if vm.fatal.is_some() {
                            return Err(e);
                        }
                        crate::promise::reject_promise(vm, p, e);
                    }
                }
            }
        }
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(Value::Obj(p))
}

fn data_promise(vm: &Vm) -> Option<ObjId> {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Obj(p), .. }) => Some(*p),
        _ => None,
    }
}

fn resolve_undefined(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(p) = data_promise(vm) {
        crate::promise::fulfill_promise(vm, p, Value::Undefined);
    }
    Ok(Value::Undefined)
}

fn reject_with(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(p) = data_promise(vm) {
        crate::promise::reject_promise(vm, p, arg(args, 0));
    }
    Ok(Value::Undefined)
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let g = vm.global;
    let get = |vm: &mut Vm, o: ObjId, n: &str| -> Option<ObjId> {
        match vm.obj(o).props.get(&PropKey::from_str(n)).map(|p| p.slot.clone()) {
            Some(Slot::Data(Value::Obj(x))) => Some(x),
            _ => None,
        }
    };
    if let Some(np) = vm.intr.number_proto {
        method(vm, np, "toExponential", 1, number_to_exponential);
        method(vm, np, "toPrecision", 1, number_to_precision);
        method(vm, np, "toLocaleString", 0, number_to_locale_string);
    }
    if let Some(op) = vm.intr.object_proto {
        method(vm, op, "__defineGetter__", 2, define_getter);
        method(vm, op, "__defineSetter__", 2, define_setter);
        method(vm, op, "__lookupGetter__", 1, lookup_getter);
        method(vm, op, "__lookupSetter__", 1, lookup_setter);
    }
    if let Some(ec) = get(vm, g, "Error") {
        method(vm, ec, "isError", 1, error_is_error);
    }
    if let Some(ep) = vm.intr.error_proto {
        let gf = vm.make_native("get stack", 0, error_stack_get, false);
        let sf = vm.make_native("set stack", 1, error_stack_set, false);
        if let Some(o) = vm.obj_mut(ep) {
            o.props.insert(PropKey::from_str("stack"), Prop { slot: Slot::Accessor { get: Some(gf), set: Some(sf) }, writable: false, enumerable: false, configurable: true });
        }
    }
    if let Some(oc) = get(vm, g, "Object") {
        method(vm, oc, "groupBy", 2, object_group_by);
    }
    if let Some(ap) = vm.intr.array_proto {
        method(vm, ap, "toLocaleString", 0, array_to_locale_string);
    }
    if let Some(j) = get(vm, g, "JSON") {
        method(vm, j, "rawJSON", 1, json_raw);
        method(vm, j, "isRawJSON", 1, json_is_raw);
    }
    if let Some(aip) = vm.intr.async_iterator_proto {
        let f = vm.make_native("[Symbol.asyncDispose]", 0, async_iterator_dispose, false);
        let s = vm.wk.async_dispose;
        if let Some(o) = vm.obj_mut(aip) {
            o.props.insert(PropKey::Sym(s), Prop::data(Value::Obj(f), true, false, true));
        }
    }
}
