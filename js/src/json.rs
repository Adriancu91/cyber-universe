//! The JSON object (ECMA-262 25.5): JSON.parse (with the reviver) and JSON.stringify.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

/// Nesting limit of parsing and serializing (each level is one host stack frame).
const MAX_DEPTH: u32 = 2000;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

// ---------------------------------------------------------------------- parse

/// What the reviver's context needs: the parsed value, its source text (primitives) and its parts.
struct Snap {
    value: Value,
    source: Option<JsStr>,
    items: Vec<Snap>,
    /// An object's keys, one for each of `items`.
    keys: Vec<JsStr>,
}

struct P<'a> {
    s: &'a [u16],
    i: usize,
    /// With a reviver: one Snap pushed for each value parsed.
    snaps: Option<Vec<Snap>>,
}

impl P<'_> {
    /// Records a finished array / object whose parts are the last `n` snaps.
    fn record_parts(&mut self, value: Value, n: usize, keys: Vec<JsStr>) {
        if let Some(s) = &mut self.snaps {
            let items = s.split_off(s.len().saturating_sub(n));
            s.push(Snap { value, source: None, items, keys });
        }
    }
    fn ws(&mut self) {
        while let Some(&c) = self.s.get(self.i) {
            if matches!(c, 0x20 | 0x09 | 0x0A | 0x0D) {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn peek(&self) -> Option<u16> {
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c as u16) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn lit(&mut self, w: &str) -> bool {
        let b = w.as_bytes();
        if self.s.len() >= self.i + b.len() && self.s[self.i..self.i + b.len()].iter().zip(b).all(|(a, c)| *a == *c as u16) {
            self.i += b.len();
            true
        } else {
            false
        }
    }
}

/// What is wrong at this place of the text, said the way pages know it from the other browsers.
fn wrong<T>(vm: &mut Vm, p: &P, why: &str) -> Res<T> {
    if p.i >= p.s.len() && why != "Unterminated string" {
        return vm.throw("SyntaxError", "Unexpected end of JSON input");
    }
    let at = &p.s[..p.i.min(p.s.len())];
    let line = at.iter().filter(|c| **c == 10).count() + 1;
    let col = at.iter().rev().take_while(|c| **c != 10).count() + 1;
    let place = if why.ends_with("JSON") { "" } else { " in JSON" };
    let m = alloc::format!("{why}{place} at position {} (line {line} column {col})", p.i);
    vm.throw("SyntaxError", &m)
}

/// A value should begin here, and something else does.
fn syntax<T>(vm: &mut Vm, p: &P) -> Res<T> {
    // (`tru`, `nul`: the letters that are missing are looked for.)
    let rest = &p.s[p.i.min(p.s.len())..];
    let mut i = p.i;
    for w in ["true", "false", "null"] {
        let same = rest.iter().zip(w.bytes()).take_while(|(a, b)| **a == *b as u16).count();
        if same > 0 {
            i += same;
        }
    }
    let Some(&c) = p.s.get(i) else { return vm.throw("SyntaxError", "Unexpected end of JSON input") };
    match c {
        0x22 => return wrong(vm, p, "Unexpected string"),
        0x2D | 0x30..=0x39 => return wrong(vm, p, "Unexpected number"),
        _ => {}
    }
    let text = |a: usize, b: usize| JsStr::from_units(p.s[a..b].to_vec()).to_rust();
    let n = p.s.len();
    let m = if matches!(text(0, n.min(16)).as_str(), "undefined" | "[object Object]" | "NaN" | "Infinity") {
        alloc::format!("\"{}\" is not valid JSON", text(0, n))
    } else {
        let (from, to) = if n <= 20 { (0, n) } else { (i.saturating_sub(10), (i + 10).min(n)) };
        let (before, after) = (if from > 0 { "..." } else { "" }, if to < n { "..." } else { "" });
        alloc::format!("Unexpected token '{}', {before}\"{}\"{after} is not valid JSON", text(i, i + 1), text(from, to))
    };
    vm.throw("SyntaxError", &m)
}

fn parse_string(vm: &mut Vm, p: &mut P) -> Res<JsStr> {
    // At the opening quote.
    p.i += 1;
    let mut out: Vec<u16> = Vec::new();
    loop {
        let Some(c) = p.peek() else { return wrong(vm, p, "Unterminated string") };
        p.i += 1;
        match c {
            0x22 => return Ok(JsStr::from_units(out)),
            0x5C => {
                let Some(e) = p.peek() else { return wrong(vm, p, "Unterminated string") };
                p.i += 1;
                let u = match e {
                    0x22 => 0x22,
                    0x5C => 0x5C,
                    0x2F => 0x2F,
                    0x62 => 0x08,
                    0x66 => 0x0C,
                    0x6E => 0x0A,
                    0x72 => 0x0D,
                    0x74 => 0x09,
                    0x75 => {
                        let mut v: u32 = 0;
                        for _ in 0..4 {
                            let Some(h) = p.peek() else { return wrong(vm, p, "Bad Unicode escape") };
                            let d = match h {
                                0x30..=0x39 => h - 0x30,
                                0x41..=0x46 => h - 0x41 + 10,
                                0x61..=0x66 => h - 0x61 + 10,
                                _ => return wrong(vm, p, "Bad Unicode escape"),
                            };
                            v = v * 16 + d as u32;
                            p.i += 1;
                        }
                        v as u16
                    }
                    _ => {
                        p.i -= 1;
                        return wrong(vm, p, "Bad escaped character");
                    }
                };
                out.push(u);
            }
            c if c < 0x20 => {
                p.i -= 1;
                return wrong(vm, p, "Bad control character in string literal");
            }
            c => out.push(c),
        }
    }
}

fn parse_number(vm: &mut Vm, p: &mut P) -> Res<f64> {
    let start = p.i;
    p.eat(b'-');
    match p.peek() {
        Some(0x30) => {
            p.i += 1;
            if matches!(p.peek(), Some(0x30..=0x39)) {
                return wrong(vm, p, "Unexpected number");
            }
        }
        Some(0x31..=0x39) => {
            while matches!(p.peek(), Some(0x30..=0x39)) {
                p.i += 1;
            }
        }
        _ => return wrong(vm, p, "No number after minus sign"),
    }
    if p.eat(b'.') {
        if !matches!(p.peek(), Some(0x30..=0x39)) {
            return wrong(vm, p, "Unterminated fractional number");
        }
        while matches!(p.peek(), Some(0x30..=0x39)) {
            p.i += 1;
        }
    }
    if matches!(p.peek(), Some(0x65 | 0x45)) {
        p.i += 1;
        if matches!(p.peek(), Some(0x2B | 0x2D)) {
            p.i += 1;
        }
        if !matches!(p.peek(), Some(0x30..=0x39)) {
            return wrong(vm, p, "Exponent part is missing a number");
        }
        while matches!(p.peek(), Some(0x30..=0x39)) {
            p.i += 1;
        }
    }
    Ok(string_to_number(&p.s[start..p.i]))
}

fn parse_value(vm: &mut Vm, p: &mut P, depth: u32) -> Res<Value> {
    if depth > MAX_DEPTH {
        return vm.throw("RangeError", "JSON nesting too deep");
    }
    vm.charge()?;
    p.ws();
    let start = p.i;
    let v = match p.peek() {
        Some(0x7B) => {
            p.i += 1;
            let o = vm.plain_object();
            let base = vm.roots.len();
            vm.roots.push(Value::Obj(o));
            let mut keys: Vec<JsStr> = Vec::new();
            let r: Res<()> = (|| {
                p.ws();
                if p.eat(b'}') {
                    return Ok(());
                }
                let mut first = true;
                loop {
                    p.ws();
                    if p.peek() != Some(0x22) {
                        return wrong(vm, p, if first { "Expected property name or '}'" } else { "Expected double-quoted property name" });
                    }
                    let k = parse_string(vm, p)?;
                    p.ws();
                    first = false;
                    if !p.eat(b':') {
                        return wrong(vm, p, "Expected ':' after property name");
                    }
                    let v = parse_value(vm, p, depth + 1)?;
                    if p.snaps.is_some() {
                        keys.push(k.clone());
                    }
                    vm.create_data(o, PropKey::Str(k), v)?;
                    p.ws();
                    if p.eat(b',') {
                        continue;
                    }
                    if p.eat(b'}') {
                        return Ok(());
                    }
                    return wrong(vm, p, "Expected ',' or '}' after property value");
                }
            })();
            vm.roots.truncate(base);
            r?;
            p.record_parts(Value::Obj(o), keys.len(), keys);
            return Ok(Value::Obj(o));
        }
        Some(0x5B) => {
            p.i += 1;
            let a = vm.new_array(Vec::new());
            let base = vm.roots.len();
            vm.roots.push(Value::Obj(a));
            let mut n = 0u32;
            let r: Res<()> = (|| {
                p.ws();
                if p.eat(b']') {
                    return Ok(());
                }
                loop {
                    let v = parse_value(vm, p, depth + 1)?;
                    vm.create_data(a, PropKey::index(n), v)?;
                    n += 1;
                    p.ws();
                    if p.eat(b',') {
                        continue;
                    }
                    if p.eat(b']') {
                        return Ok(());
                    }
                    return wrong(vm, p, "Expected ',' or ']' after array element");
                }
            })();
            vm.roots.truncate(base);
            r?;
            p.record_parts(Value::Obj(a), n as usize, Vec::new());
            return Ok(Value::Obj(a));
        }
        Some(0x22) => Value::Str(parse_string(vm, p)?),
        Some(0x2D | 0x30..=0x39) => Value::Num(parse_number(vm, p)?),
        _ if p.lit("true") => Value::Bool(true),
        _ if p.lit("false") => Value::Bool(false),
        _ if p.lit("null") => Value::Null,
        _ => return syntax(vm, p),
    };
    let source = &p.s[start..p.i];
    if let Some(s) = &mut p.snaps {
        s.push(Snap { value: v.clone(), source: Some(JsStr::from_units(source.to_vec())), items: Vec::new(), keys: Vec::new() });
    }
    Ok(v)
}

pub fn json_parse(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let text = vm.to_string(&arg(args, 0))?;
    let units = text.units().to_vec();
    let reviver = arg(args, 1);
    let revive = vm.is_callable(&reviver);
    let mut p = P { s: &units, i: 0, snaps: revive.then(Vec::new) };
    let v = parse_value(vm, &mut p, 0)?;
    p.ws();
    if p.i != units.len() {
        return wrong(vm, &p, "Unexpected non-whitespace character after JSON");
    }
    if !revive {
        return Ok(v);
    }
    let snap = p.snaps.take().and_then(|mut s| s.pop());
    let root = vm.plain_object();
    vm.create_data(root, vm.key(""), v)?;
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(root));
    let r = internalize(vm, root, JsStr::from_str(""), &reviver, snap.as_ref(), 0);
    vm.roots.truncate(base);
    r
}

/// InternalizeJSONProperty(holder, name, reviver, parseRecord).
fn internalize(vm: &mut Vm, holder: ObjId, name: JsStr, reviver: &Value, snap: Option<&Snap>, depth: u32) -> Res<Value> {
    if depth > MAX_DEPTH {
        return vm.throw("RangeError", "JSON nesting too deep");
    }
    vm.charge()?;
    let val = vm.get(holder, &PropKey::Str(name.clone()))?;
    // The record counts only while the value is still the parsed one.
    let snap = snap.filter(|s| vm.same_value(&s.value, &val));
    let context = vm.plain_object();
    if let Some(src) = snap.and_then(|s| s.source.clone()) {
        vm.create_data(context, vm.key("source"), Value::Str(src))?;
    }
    if let Value::Obj(o) = val {
        let is_array = vm.is_array(&val)?;
        let keys: Vec<JsStr> = if is_array {
            let l = vm.get(o, &vm.key("length"))?;
            let len = vm.to_length(&l)?;
            let mut v = Vec::new();
            let mut i = 0.0;
            while i < len {
                v.push(JsStr::from_str(&number_to_string(i)));
                i += 1.0;
            }
            v
        } else {
            enumerable_own_keys(vm, o)?
        };
        for (i, k) in keys.into_iter().enumerate() {
            let part = snap.and_then(|s| match s.keys.iter().rposition(|x| *x == k) {
                _ if is_array => s.items.get(i),
                Some(p) => s.items.get(p),
                None => None,
            });
            let ne = internalize(vm, o, k.clone(), reviver, part, depth + 1)?;
            if ne.is_undefined() {
                vm.delete(o, &PropKey::Str(k))?;
            } else {
                vm.create_data(o, PropKey::Str(k), ne)?;
            }
        }
    }
    vm.call(reviver, Value::Obj(holder), &[Value::Str(name), val, Value::Obj(context)])
}

/// EnumerableOwnProperties(O, key) (string keys only).
fn enumerable_own_keys(vm: &mut Vm, o: ObjId) -> Res<Vec<JsStr>> {
    let keys = vm.own_keys(o)?;
    let mut out = Vec::new();
    for k in keys {
        if let PropKey::Str(s) = &k {
            if let Some(d) = vm.get_own_prop(o, &k)? {
                if d.enumerable == Some(true) {
                    out.push(s.clone());
                }
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------- stringify

struct S {
    replacer: Option<Value>,
    list: Option<Vec<JsStr>>,
    gap: Vec<u16>,
    indent: Vec<u16>,
    stack: Vec<ObjId>,
    /// The names by which the objects of `stack` (but the first) were reached.
    way: Vec<JsStr>,
}

/// An object inside itself: the message shows the way round.
fn circle<T>(vm: &mut Vm, st: &S, o: ObjId, last: &JsStr) -> Res<T> {
    let from = st.stack.iter().position(|x| *x == o).unwrap_or(0);
    let mut names: Vec<JsStr> = st.way.iter().skip(from + 1).cloned().collect();
    names.push(last.clone());
    let mut m = alloc::format!("Converting circular structure to JSON\n    --> starting at object with constructor '{}'", vm.maker_name(o));
    let step = |vm: &Vm, holder: ObjId, k: &JsStr| if matches!(vm.obj(holder).kind, Kind::Array(..)) { alloc::format!("index {}", k.to_rust()) } else { alloc::format!("property '{}'", k.to_rust()) };
    for (i, k) in names.iter().enumerate() {
        let (Some(&holder), next) = (st.stack.get(from + i), st.stack.get(from + i + 1)) else { break };
        let name = step(vm, holder, k);
        match next {
            // (A long way is shown by its ends.)
            Some(_) if i > 1 && i + 2 < names.len() => {
                if i == 2 {
                    m.push_str("\n    |     ...");
                }
            }
            Some(&n) => m.push_str(&alloc::format!("\n    |     {name} -> object with constructor '{}'", vm.maker_name(n))),
            None => m.push_str(&alloc::format!("\n    --- {name} closes the circle")),
        }
    }
    vm.type_error(&m)
}

fn push_str(out: &mut Vec<u16>, s: &str) {
    out.extend(s.encode_utf16());
}

/// QuoteJSONString.
fn quote(out: &mut Vec<u16>, s: &[u16]) {
    out.push(0x22);
    let hex = |out: &mut Vec<u16>, u: u16| {
        push_str(out, "\\u");
        for sh in [12, 8, 4, 0] {
            let d = (u >> sh) & 0xF;
            out.push(if d < 10 { 0x30 + d } else { 0x61 + d - 10 });
        }
    };
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        match c {
            0x08 => push_str(out, "\\b"),
            0x09 => push_str(out, "\\t"),
            0x0A => push_str(out, "\\n"),
            0x0C => push_str(out, "\\f"),
            0x0D => push_str(out, "\\r"),
            0x22 => push_str(out, "\\\""),
            0x5C => push_str(out, "\\\\"),
            c if c < 0x20 => hex(out, c),
            0xD800..=0xDBFF => {
                if let Some(&n) = s.get(i + 1) {
                    if (0xDC00..=0xDFFF).contains(&n) {
                        out.push(c);
                        out.push(n);
                        i += 2;
                        continue;
                    }
                }
                hex(out, c);
            }
            0xDC00..=0xDFFF => hex(out, c),
            c => out.push(c),
        }
        i += 1;
    }
    out.push(0x22);
}

pub fn json_stringify(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let value = arg(args, 0);
    let replacer = arg(args, 1);
    let mut space = arg(args, 2);
    let mut st = S { replacer: None, list: None, gap: Vec::new(), indent: Vec::new(), stack: Vec::new(), way: Vec::new() };
    if let Value::Obj(r) = replacer {
        if vm.is_callable(&replacer) {
            st.replacer = Some(replacer.clone());
        } else if vm.is_array(&replacer)? {
            let l = vm.get(r, &vm.key("length"))?;
            let len = vm.to_length(&l)?;
            let mut list: Vec<JsStr> = Vec::new();
            let mut k = 0.0;
            while k < len {
                vm.charge()?;
                let v = vm.get(r, &PropKey::from_str(&number_to_string(k)))?;
                let item = match &v {
                    Value::Str(s) => Some(s.clone()),
                    Value::Num(_) => Some(vm.to_string(&v)?),
                    Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::String(_) | Kind::Number(_)) => Some(vm.to_string(&v)?),
                    _ => None,
                };
                if let Some(it) = item {
                    if !list.contains(&it) {
                        list.push(it);
                    }
                }
                k += 1.0;
            }
            st.list = Some(list);
        }
    }
    if let Value::Obj(so) = space {
        let tag = match vm.obj(so).kind {
            Kind::Number(_) => 1,
            Kind::String(_) => 2,
            _ => 0,
        };
        if tag == 1 {
            space = Value::Num(vm.to_number(&space)?);
        } else if tag == 2 {
            space = Value::Str(vm.to_string(&space)?);
        }
    }
    match &space {
        Value::Num(_) => {
            let n = vm.to_integer_or_infinity(&space)?.min(10.0);
            if n >= 1.0 {
                st.gap = alloc::vec![0x20; n as usize];
            }
        }
        Value::Str(s) => st.gap = s.units().iter().take(10).copied().collect(),
        _ => {}
    }
    let wrapper = vm.plain_object();
    vm.create_data(wrapper, vm.key(""), value)?;
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(wrapper));
    vm.roots.push(replacer);
    let mut out = Vec::new();
    let r = serialize(vm, &mut st, JsStr::from_str(""), wrapper, &mut out);
    vm.roots.truncate(base);
    Ok(if r? { Value::Str(JsStr::from_units(out)) } else { Value::Undefined })
}

/// SerializeJSONProperty: appends the text to `out`; false when the value is not serializable (undefined).
fn serialize(vm: &mut Vm, st: &mut S, key: JsStr, holder: ObjId, out: &mut Vec<u16>) -> Res<bool> {
    vm.charge()?;
    let mut value = vm.get(holder, &PropKey::Str(key.clone()))?;
    if matches!(value, Value::Obj(_) | Value::BigInt(_)) {
        let tj = vm.get_v(&value, &vm.key("toJSON"))?;
        if vm.is_callable(&tj) {
            value = vm.call(&tj, value.clone(), &[Value::Str(key.clone())])?;
        }
    }
    if let Some(r) = st.replacer.clone() {
        value = vm.call(&r, Value::Obj(holder), &[Value::Str(key.clone()), value])?;
    }
    if let Value::Obj(o) = value {
        let tag = match &vm.obj(o).kind {
            Kind::Number(_) => 1,
            Kind::String(_) => 2,
            Kind::Boolean(b) => {
                if *b { 3 } else { 4 }
            }
            Kind::BigInt(_) => 5,
            _ => 0,
        };
        value = match tag {
            1 => Value::Num(vm.to_number(&value)?),
            2 => Value::Str(vm.to_string(&value)?),
            3 => Value::Bool(true),
            4 => Value::Bool(false),
            5 => match &vm.obj(o).kind {
                Kind::BigInt(v) => v.clone(),
                _ => value,
            },
            _ => value,
        };
    }
    match &value {
        Value::Null => push_str(out, "null"),
        Value::Bool(true) => push_str(out, "true"),
        Value::Bool(false) => push_str(out, "false"),
        Value::Str(s) => quote(out, s.units()),
        Value::Num(n) => {
            if n.is_finite() {
                push_str(out, &number_to_string(*n));
            } else {
                push_str(out, "null");
            }
        }
        Value::BigInt(_) => return vm.type_error("Do not know how to serialize a BigInt"),
        // JSON.rawJSON objects are written as their text (SerializeJSONProperty, raw JSON step).
        Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::RawJson) => {
            let o = *o;
            let t = vm.get(o, &vm.key("rawJSON"))?;
            let t = vm.to_string(&t)?;
            out.extend_from_slice(t.units());
        }
        Value::Obj(o) if !vm.is_callable(&value) => {
            let o = *o;
            if vm.undetectable(o) {
                return Ok(false);
            }
            if st.stack.contains(&o) {
                return circle(vm, st, o, &key);
            }
            if st.stack.len() as u32 > MAX_DEPTH {
                return vm.throw("RangeError", "JSON nesting too deep");
            }
            st.stack.push(o);
            st.way.push(key.clone());
            let r = if vm.is_array(&value)? { serialize_array(vm, st, o, out) } else { serialize_object(vm, st, o, out) };
            st.stack.pop();
            st.way.pop();
            r?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn open_close(st: &S, indent: &[u16], out: &mut Vec<u16>, parts: Vec<Vec<u16>>, stepback: &[u16], open: u16, close: u16) {
    out.push(open);
    if parts.is_empty() {
        out.push(close);
        return;
    }
    if st.gap.is_empty() {
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                out.push(0x2C);
            }
            out.extend(p);
        }
    } else {
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                out.push(0x2C);
            }
            out.push(0x0A);
            out.extend_from_slice(indent);
            out.extend(p);
        }
        out.push(0x0A);
        out.extend_from_slice(stepback);
    }
    out.push(close);
}

fn serialize_object(vm: &mut Vm, st: &mut S, o: ObjId, out: &mut Vec<u16>) -> Res<()> {
    let stepback = st.indent.clone();
    st.indent.extend_from_slice(&st.gap.clone());
    let keys = match &st.list {
        Some(l) => l.clone(),
        None => enumerable_own_keys(vm, o)?,
    };
    let mut parts = Vec::new();
    for k in keys {
        let mut s = Vec::new();
        if serialize(vm, st, k.clone(), o, &mut s)? {
            let mut m = Vec::new();
            quote(&mut m, k.units());
            m.push(0x3A);
            if !st.gap.is_empty() {
                m.push(0x20);
            }
            m.extend(s);
            parts.push(m);
        }
    }
    let indent = core::mem::replace(&mut st.indent, stepback.clone());
    open_close(st, &indent, out, parts, &stepback, 0x7B, 0x7D);
    Ok(())
}

fn serialize_array(vm: &mut Vm, st: &mut S, o: ObjId, out: &mut Vec<u16>) -> Res<()> {
    let stepback = st.indent.clone();
    st.indent.extend_from_slice(&st.gap.clone());
    let l = vm.get(o, &vm.key("length"))?;
    let len = vm.to_length(&l)?;
    let mut parts = Vec::new();
    let mut i = 0.0;
    while i < len {
        let mut s = Vec::new();
        if !serialize(vm, st, JsStr::from_str(&number_to_string(i)), o, &mut s)? {
            s.clear();
            push_str(&mut s, "null");
        }
        parts.push(s);
        i += 1.0;
    }
    let indent = core::mem::replace(&mut st.indent, stepback.clone());
    open_close(st, &indent, out, parts, &stepback, 0x5B, 0x5D);
    Ok(())
}
