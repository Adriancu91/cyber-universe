//! RegExp objects (ECMA-262 22.2.4 - 22.2.9, annex B.2.4): the constructor, RegExpCreate for literals,
//! RegExpBuiltinExec / RegExpExec, the prototype's flag getters, exec / test / toString and the
//! @@match / @@matchAll / @@replace / @@search / @@split protocol, %RegExpStringIteratorPrototype%, RegExp.escape.

use crate::object::*;
use crate::regex_exec::{self, Prog};
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

/// The internal slots of a RegExp instance.
/// What the legacy static properties of %RegExp% (`RegExp.$1`, `RegExp.leftContext` …) show: the last match, as
/// positions in its subject.
#[derive(Default)]
pub struct Statics {
    subject: Option<JsStr>,
    /// `RegExp.input` when a program wrote it.
    input: Option<JsStr>,
    /// The match, then the groups 1-9.
    spans: Vec<Option<(usize, usize)>>,
    last_paren: Option<(usize, usize)>,
    /// The last match was by a subclass instance.
    invalid: bool,
}

#[derive(Clone)]
pub struct ReData {
    pub source: JsStr,
    pub flags: JsStr,
    pub prog: Rc<Prog>,
    pub names: Rc<Vec<Option<String>>>,
    /// [[LegacyFeaturesEnabled]]: made by %RegExp% itself (not a subclass); its matches update RegExp.$1 & co.
    pub legacy: bool,
    /// The realm it was made in.
    pub realm: u32,
}

fn data(vm: &Vm, o: ObjId) -> Option<&ReData> {
    match &vm.obj(o).kind {
        Kind::RegExp(d) => Some(d),
        _ => None,
    }
}

fn flags_has(f: &JsStr, c: char) -> bool {
    f.units().contains(&(c as u16))
}

/// The pattern as the parser wants it: code points in u / v mode, code units otherwise.
fn pattern_units(p: &JsStr, unicode: bool) -> Vec<u32> {
    let u = p.units();
    if !unicode {
        return u.iter().map(|&c| c as u32).collect();
    }
    let mut out = Vec::with_capacity(u.len());
    let mut i = 0;
    while i < u.len() {
        let a = u[i];
        if (0xD800..0xDC00).contains(&a) && i + 1 < u.len() && (0xDC00..0xE000).contains(&u[i + 1]) {
            out.push(0x10000 + (((a as u32) - 0xD800) << 10) + (u[i + 1] as u32 - 0xDC00));
            i += 2;
        } else {
            out.push(a as u32);
            i += 1;
        }
    }
    out
}

/// Parses and compiles; a SyntaxError (or an unsupported feature) as the error.
fn build(vm: &mut Vm, p: &JsStr, f: &JsStr) -> Res<ReData> {
    // Each expression has two neighbouring places in a table (part 291): it goes in a free one, else in the first,
    // taking it from the one that was there.
    let at = (p.hash() ^ f.hash().rotate_left(9)) as usize & (KEPT - 1);
    for i in [at, at ^ 1] {
        if let Some(Some(d)) = vm.regexps.get(i) {
            if d.source == *p && d.flags == *f {
                return Ok(ReData { realm: vm.cur_realm, ..d.clone() });
            }
        }
    }
    let d = build_new(vm, p, f)?;
    if vm.regexps.is_empty() {
        vm.regexps.resize_with(KEPT, || None);
    }
    let place = if vm.regexps[at].is_some() && vm.regexps[at ^ 1].is_none() { at ^ 1 } else { at };
    vm.regexps[place] = Some(d.clone());
    Ok(d)
}
/// How many compiled expressions are kept (a power of two).
const KEPT: usize = 1024;

fn build_new(vm: &mut Vm, p: &JsStr, f: &JsStr) -> Res<ReData> {
    let fs = f.to_rust();
    if !crate::regexp::valid_flags(&fs) || f.units().iter().any(|&c| c > 0x7f) {
        let m = alloc::format!("Invalid flags supplied to RegExp constructor '{fs}'");
        return vm.throw("SyntaxError", &m);
    }
    let unicode = fs.contains('u') || fs.contains('v');
    let cps = pattern_units(p, unicode);
    let pat = match crate::regexp::parse(&cps, &fs) {
        Ok(x) => x,
        Err(crate::regexp::RegexError::Syntax(m)) => {
            let m = match m {
                "missing ')'" => "Unterminated group",
                "unmatched ')'" => "Unmatched ')'",
                "nothing to repeat" => "Nothing to repeat",
                "range out of order in character class" => "Range out of order in character class",
                "invalid character class range" => "Invalid character class",
                "unterminated character class" => "Unterminated character class",
                "duplicate group name" => "Duplicate capture group name",
                "invalid escape" => "Invalid escape",
                "invalid group" => "Invalid group",
                "invalid group name" | "unterminated group name" | "empty group name" | "group name" => "Invalid capture group name",
                "invalid named reference" | "invalid \\k escape" => "Invalid named reference",
                "reference to an undefined group name" => "Invalid named capture referenced",
                "invalid property name" | "invalid property value" | "invalid property escape" => "Invalid property name",
                "lone quantifier bracket" => "Lone quantifier brackets",
                "numbers out of order in quantifier" => "numbers out of order in {} quantifier",
                "\\ at end of pattern" => "\\ at end of pattern",
                "invalid \\u escape" => "Invalid Unicode escape",
                "invalid class escape" => "Invalid class escape",
                "too many groups" => "Too many captures",
                m => m,
            };
            let m = alloc::format!("Invalid regular expression: /{}/{fs}: {m}", p.to_rust());
            return vm.throw("SyntaxError", &m);
        }
        Err(crate::regexp::RegexError::TooDeep) => return vm.fatal(crate::JsError::Unsupported("regular expression nested too deeply".into())),
    };
    let prog = match regex_exec::compile(&pat, &fs) {
        Ok(x) => x,
        Err(regex_exec::CompileError::Unsupported(m)) => return vm.fatal(crate::JsError::Unsupported(m)),
    };
    Ok(ReData { source: p.clone(), flags: f.clone(), prog: Rc::new(prog), names: Rc::new(pat.group_names.clone()), legacy: true, realm: vm.cur_realm })
}

/// RegExpAlloc: the object with its `lastIndex` property.
fn alloc_re(vm: &mut Vm, nt: Option<ObjId>) -> Res<ObjId> {
    let default = vm.intr.regexp_proto;
    let proto = match nt {
        Some(nt) => vm.proto_from_ctor(nt, default)?,
        None => default,
    };
    let o = vm.alloc(Object::new(proto, Kind::Ordinary));
    let kl = vm.keys.last_index.clone();
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(kl, Prop::data(Value::Undefined, true, false, false));
    }
    Ok(o)
}

/// RegExpInitialize.
fn initialize(vm: &mut Vm, o: ObjId, pattern: &Value, flags: &Value) -> Res<Value> {
    let p = if pattern.is_undefined() { JsStr::from_str("") } else { vm.to_string(pattern)? };
    let f = if flags.is_undefined() { JsStr::from_str("") } else { vm.to_string(flags)? };
    let d = build(vm, &p, &f)?;
    if let Some(obj) = vm.obj_mut(o) {
        obj.kind = Kind::RegExp(Box::new(d));
    }
    vm.put(&Value::Obj(o), vm.keys.last_index.clone(), Value::Num(0.0), true)?;
    Ok(Value::Obj(o))
}

/// RegExpCreate (for literals and String.prototype.match …).
pub fn regexp_create(vm: &mut Vm, p: &Value, f: &Value) -> Res<Value> {
    // RegExpAlloc with %RegExp.prototype%, then RegExpInitialize. On this fresh ordinary object, whose own `lastIndex`
    // is a writable data property, the Set of step 11 only changes its value: so it is 0 from the start, in a table of
    // one place (part 354).
    let proto = vm.intr.regexp_proto;
    let o = vm.alloc(Object::new(proto, Kind::Ordinary));
    let kl = vm.keys.last_index.clone();
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.reserve(1);
        obj.props.insert_new(kl, Prop::data(Value::Num(0.0), true, false, false));
    }
    let p = if p.is_undefined() { JsStr::from_str("") } else { vm.to_string(p)? };
    let f = if f.is_undefined() { JsStr::from_str("") } else { vm.to_string(f)? };
    let d = build(vm, &p, &f)?;
    if let Some(obj) = vm.obj_mut(o) {
        obj.kind = Kind::RegExp(Box::new(d));
    }
    Ok(Value::Obj(o))
}

/// A regular expression literal: the body and flags as source text.
pub fn literal(vm: &mut Vm, body: &JsStr, flags: &JsStr) -> Res<Value> {
    regexp_create(vm, &Value::Str(body.clone()), &Value::Str(flags.clone()))
}

pub fn regexp_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let pattern = arg(args, 0);
    let flags = arg(args, 1);
    let is_re = crate::strings::is_regexp(vm, &pattern)?;
    let new_target = match nt {
        Some(n) => n,
        None => {
            let me = vm.current_native.or(vm.intr.regexp_ctor);
            let Some(me) = me else { return vm.type_error("RegExp") };
            if is_re && flags.is_undefined() {
                let pc = vm.get_v(&pattern, &vm.key("constructor"))?;
                if matches!(pc, Value::Obj(c) if c == me) {
                    return Ok(pattern);
                }
            }
            me
        }
    };
    let (p, f) = match &pattern {
        Value::Obj(po) if data(vm, *po).is_some() => {
            let d = data(vm, *po).map(|d| (d.source.clone(), d.flags.clone()));
            let (src, fl) = d.unwrap_or((JsStr::from_str(""), JsStr::from_str("")));
            (Value::Str(src), if flags.is_undefined() { Value::Str(fl) } else { flags.clone() })
        }
        _ if is_re => {
            let src = vm.get_v(&pattern, &vm.key("source"))?;
            let fl = if flags.is_undefined() { vm.get_v(&pattern, &vm.key("flags"))? } else { flags.clone() };
            (src, fl)
        }
        _ => (pattern.clone(), flags.clone()),
    };
    let o = alloc_re(vm, Some(new_target))?;
    let r = initialize(vm, o, &p, &f)?;
    let legacy = Some(new_target) == vm.intr.regexp_ctor;
    if let Some(Object { kind: Kind::RegExp(d), .. }) = vm.obj_mut(o) {
        d.legacy = legacy;
    }
    Ok(r)
}

fn this_re(vm: &mut Vm, t: &Value, name: &str) -> Res<ObjId> {
    if let Value::Obj(o) = t {
        if data(vm, *o).is_some() {
            return Ok(*o);
        }
    }
    let m = alloc::format!("RegExp.prototype.{name} called on incompatible receiver");
    vm.type_error(&m)
}

fn this_obj(vm: &mut Vm, t: &Value, name: &str) -> Res<ObjId> {
    match t {
        Value::Obj(o) => Ok(*o),
        _ => {
            let m = alloc::format!("RegExp.prototype.{name} called on non-object");
            vm.type_error(&m)
        }
    }
}

/// AdvanceStringIndex.
pub fn advance(s: &[u16], i: f64, unicode: bool) -> f64 {
    if !unicode || i + 1.0 >= s.len() as f64 {
        return i + 1.0;
    }
    let k = i as usize;
    let a = s[k];
    if (0xD800..0xDC00).contains(&a) && (0xDC00..0xE000).contains(&s[k + 1]) {
        i + 2.0
    } else {
        i + 1.0
    }
}

fn substr(s: &JsStr, a: usize, b: usize) -> Value {
    Value::Str(JsStr::from_slice(&s.units()[a.min(s.len())..b.min(s.len())]))
}

/// RegExpBuiltinExec.
fn builtin_exec(vm: &mut Vm, r: ObjId, s: &JsStr) -> Res<Value> {
    let li = vm.get(r, &vm.keys.last_index.clone())?;
    let mut last = vm.to_length(&li)?;
    let Some(d) = data(vm, r) else { return vm.type_error("not a RegExp") };
    let flags = d.flags.clone();
    let prog = d.prog.clone();
    let names = d.names.clone();
    let global = flags_has(&flags, 'g');
    let sticky = flags_has(&flags, 'y');
    let has_indices = flags_has(&flags, 'd');
    let full_unicode = flags_has(&flags, 'u') || flags_has(&flags, 'v');
    if !global && !sticky {
        last = 0.0;
    }
    let len = s.len() as f64;
    let caps = loop {
        if last > len {
            if global || sticky {
                vm.put(&Value::Obj(r), vm.keys.last_index.clone(), Value::Num(0.0), true)?;
            }
            return Ok(Value::Null);
        }
        let found = if regex_exec::may_start(&prog, s.units(), last as usize) { regex_exec::match_at(vm, &prog, s.units(), last as usize)? } else { None };
        match found {
            Some(c) => break c,
            None => {
                if sticky {
                    vm.put(&Value::Obj(r), vm.keys.last_index.clone(), Value::Num(0.0), true)?;
                    return Ok(Value::Null);
                }
                last = advance(s.units(), last, full_unicode);
            }
        }
    };
    let none = regex_exec::none();
    let end = caps[1];
    if global || sticky {
        vm.put(&Value::Obj(r), vm.keys.last_index.clone(), Value::Num(end as f64), true)?;
    }
    let n = prog.ncap as usize;
    let mut items = vec![substr(s, caps[0], end)];
    let has_groups = names.iter().any(|x| x.is_some());
    let groups = if has_groups { Value::Obj(vm.new_object(None)) } else { Value::Undefined };
    let mut indices: Vec<Option<(usize, usize)>> = vec![Some((caps[0], end))];
    let mut group_names: Vec<Option<String>> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    for i in 1..=n {
        let (cs, ce) = (caps[2 * i], caps[2 * i + 1]);
        let v = if cs == none || ce == none {
            indices.push(None);
            Value::Undefined
        } else {
            indices.push(Some((cs, ce)));
            substr(s, cs, ce)
        };
        items.push(v.clone());
        match names.get(i - 1).cloned().flatten() {
            Some(name) => {
                if matched.contains(&name) {
                    group_names.push(None);
                } else {
                    if !v.is_undefined() {
                        matched.push(name.clone());
                    }
                    if let Value::Obj(g) = groups {
                        vm.create_data(g, PropKey::from_str(&name), v)?;
                    }
                    group_names.push(Some(name));
                }
            }
            None => group_names.push(None),
        }
    }
    let a = vm.new_array(items);
    let props = [(vm.keys.index.clone(), Value::Num(last)), (vm.keys.input.clone(), Value::Str(s.clone())), (vm.keys.groups.clone(), groups.clone())];
    if let Some(o) = vm.obj_mut(a) {
        o.props.reserve(3);
        for (k, v) in props {
            o.props.insert_new(k, Prop::data(v, true, true, true));
        }
    }
    // Legacy static properties (RegExp.$1 & co., legacy RegExp features proposal).
    let legacy = data(vm, r).is_some_and(|d| d.legacy);
    if legacy {
        let last_paren = if indices.len() > 1 { indices.last().copied().flatten() } else { None };
        let spans = indices.iter().take(10).copied().collect();
        *vm.regexp_statics = Statics { subject: Some(s.clone()), input: None, spans, last_paren, invalid: false };
    } else {
        *vm.regexp_statics = Statics { invalid: true, ..Statics::default() };
    }
    if has_indices {
        let ia = vm.new_array(Vec::new());
        let ig = if has_groups { Value::Obj(vm.new_object(None)) } else { Value::Undefined };
        vm.create_data(ia, vm.key("groups"), ig.clone())?;
        for (i, m) in indices.iter().enumerate() {
            let pair = match m {
                Some((x, y)) => Value::Obj(vm.new_array(vec![Value::Num(*x as f64), Value::Num(*y as f64)])),
                None => Value::Undefined,
            };
            vm.create_data(ia, PropKey::index(i as u32), pair.clone())?;
            if i > 0 {
                if let (Some(Some(name)), Value::Obj(g)) = (group_names.get(i - 1), &ig) {
                    vm.create_data(*g, PropKey::from_str(name), pair)?;
                }
            }
        }
        vm.create_data(a, vm.key("indices"), Value::Obj(ia))?;
    }
    Ok(Value::Obj(a))
}

/// RegExpExec.
pub fn regexp_exec(vm: &mut Vm, r: ObjId, s: &JsStr) -> Res<Value> {
    // (The engine's own `exec`, unchanged: the same steps without looking it up and calling it.)
    if untouched(vm, r, "exec", proto_exec, false) {
        return builtin_exec(vm, r, s);
    }
    let exec = vm.get(r, &vm.key("exec"))?;
    if vm.is_callable(&exec) {
        let res = vm.call(&exec, Value::Obj(r), &[Value::Str(s.clone())])?;
        if !matches!(res, Value::Obj(_) | Value::Null) {
            return vm.type_error("exec result must be an object or null");
        }
        return Ok(res);
    }
    if data(vm, r).is_none() {
        return vm.type_error("RegExp exec method called on incompatible receiver");
    }
    builtin_exec(vm, r, s)
}

pub fn proto_exec(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_re(vm, &t, "exec")?;
    let s = vm.to_string(&arg(args, 0))?;
    builtin_exec(vm, r, &s)
}

pub fn proto_test(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "test")?;
    let s = vm.to_string(&arg(args, 0))?;
    let m = regexp_exec(vm, r, &s)?;
    Ok(Value::Bool(!matches!(m, Value::Null)))
}

pub fn proto_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "toString")?;
    let src = vm.get(r, &vm.key("source"))?;
    let p = vm.to_string(&src)?;
    let fl = vm.get(r, &vm.key("flags"))?;
    let f = vm.to_string(&fl)?;
    let mut out = vec![b'/' as u16];
    out.extend_from_slice(p.units());
    out.push(b'/' as u16);
    out.extend_from_slice(f.units());
    Ok(Value::Str(JsStr::from_units(out)))
}

pub fn proto_flags(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "flags")?;
    let mut out = String::new();
    for (name, c) in [("hasIndices", 'd'), ("global", 'g'), ("ignoreCase", 'i'), ("multiline", 'm'), ("dotAll", 's'), ("unicode", 'u'), ("unicodeSets", 'v'), ("sticky", 'y')] {
        let v = vm.get(r, &PropKey::from_str(name))?;
        if vm.to_boolean(&v) {
            out.push(c);
        }
    }
    Ok(Value::str(&out))
}

/// The flag getters (22.2.6.4.1 RegExpHasFlag); the flag letter is the native function's data.
pub fn proto_flag(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let c = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Num(n), .. }) => *n as u32 as u8 as char,
        _ => 'g',
    };
    let Value::Obj(o) = t else { return vm.type_error("RegExp flag getter called on non-object") };
    match data(vm, o) {
        Some(d) => Ok(Value::Bool(flags_has(&d.flags, c))),
        None if Some(o) == vm.intr.regexp_proto => Ok(Value::Undefined),
        None => vm.type_error("RegExp flag getter called on incompatible receiver"),
    }
}

/// EscapeRegExpPattern.
fn escape_pattern(src: &JsStr) -> JsStr {
    if src.is_empty() {
        return JsStr::from_str("(?:)");
    }
    let u = src.units();
    let mut out = Vec::with_capacity(u.len());
    let mut i = 0;
    let mut in_class = false;
    while i < u.len() {
        let c = u[i];
        match c {
            0x5C => {
                out.push(c);
                if let Some(&n) = u.get(i + 1) {
                    match n {
                        0x0A => out.push(b'n' as u16),
                        0x0D => out.push(b'r' as u16),
                        0x2028 => out.extend("u2028".encode_utf16()),
                        0x2029 => out.extend("u2029".encode_utf16()),
                        _ => out.push(n),
                    }
                    i += 1;
                }
            }
            0x2F if !in_class => out.extend("\\/".encode_utf16()),
            0x0A => out.extend("\\n".encode_utf16()),
            0x0D => out.extend("\\r".encode_utf16()),
            0x2028 => out.extend("\\u2028".encode_utf16()),
            0x2029 => out.extend("\\u2029".encode_utf16()),
            _ => {
                if c == b'[' as u16 {
                    in_class = true;
                } else if c == b']' as u16 {
                    in_class = false;
                }
                out.push(c);
            }
        }
        i += 1;
    }
    JsStr::from_units(out)
}

pub fn proto_source(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("RegExp.prototype.source getter called on non-object") };
    match data(vm, o) {
        Some(d) => Ok(Value::Str(escape_pattern(&d.source))),
        None if Some(o) == vm.intr.regexp_proto => Ok(Value::str("(?:)")),
        None => vm.type_error("RegExp.prototype.source getter called on incompatible receiver"),
    }
}

/// B.2.4.1 RegExp.prototype.compile.
pub fn proto_compile(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_re(vm, &t, "compile")?;
    if !data(vm, o).is_some_and(|d| d.legacy) {
        return vm.type_error("RegExp.prototype.compile called on a RegExp subclass instance");
    }
    // Neither on one made in another realm.
    let mine = vm.cur_realm;
    if data(vm, o).is_some_and(|d| d.realm != mine) {
        return vm.type_error("RegExp.prototype.compile called on a RegExp of another realm");
    }
    let pattern = arg(args, 0);
    let flags = arg(args, 1);
    let (p, f) = match &pattern {
        Value::Obj(po) if data(vm, *po).is_some() => {
            if !flags.is_undefined() {
                return vm.type_error("Cannot supply flags when constructing one RegExp from another");
            }
            let d = data(vm, *po).map(|d| (d.source.clone(), d.flags.clone())).unwrap_or((JsStr::from_str(""), JsStr::from_str("")));
            (Value::Str(d.0), Value::Str(d.1))
        }
        _ => (pattern.clone(), flags.clone()),
    };
    initialize(vm, o, &p, &f)
}

fn get_flags_string(vm: &mut Vm, r: ObjId) -> Res<JsStr> {
    if let Some(f) = plain_flags(vm, r) {
        return Ok(f);
    }
    let f = vm.get(r, &vm.key("flags"))?;
    vm.to_string(&f)
}

const FLAG_NAMES: [(&str, char); 8] = [("hasIndices", 'd'), ("global", 'g'), ("ignoreCase", 'i'), ("multiline", 'm'), ("dotAll", 's'), ("unicode", 'u'), ("unicodeSets", 'v'), ("sticky", 'y')];

/// Is `r` a RegExp of this realm that nothing has changed, as far as `name` goes: no own property with that name (it has
/// only `lastIndex`), its prototype the realm's own, and there `name` still the engine's own accessor or method `f`?
fn untouched(vm: &Vm, r: ObjId, name: &'static str, f: NativeFn, accessor: bool) -> bool {
    let o = vm.obj(r);
    if !matches!(o.kind, Kind::RegExp(_)) || o.props.len() > 1 || o.props.get(&vm.keys.last_index).is_none() && !o.props.is_empty() {
        return false;
    }
    let Some(p) = o.proto.filter(|p| Some(*p) == vm.intr.regexp_proto) else { return false };
    let held = match vm.obj(p).props.get(&vm.key(name)).map(|x| &x.slot) {
        Some(Slot::Accessor { get: Some(g), set: None }) if accessor => *g,
        Some(Slot::Data(Value::Obj(g))) if !accessor => *g,
        _ => return false,
    };
    matches!(vm.obj(held).kind, Kind::Native { f: g, .. } if g as usize == f as usize)
}

/// What the `flags` getter would give, without running the nine getters, when none of them can have been changed
/// (22.2.6.4: each flag getter of an unchanged prototype reads the internal flags; the order is fixed).
fn plain_flags(vm: &Vm, r: ObjId) -> Option<JsStr> {
    let o = vm.obj(r);
    let Kind::RegExp(d) = &o.kind else { return None };
    if o.props.len() > 1 || o.props.get(&vm.keys.last_index).is_none() && !o.props.is_empty() {
        return None;
    }
    let p = o.proto.filter(|p| Some(*p) == vm.intr.regexp_proto)?;
    let proto = &vm.obj(p).props;
    let held = |name: &'static str, i: usize| match proto.get_hinted(&vm.key(name), &vm.flag_places[i]).map(|x| &x.slot) {
        Some(Slot::Accessor { get: Some(g), set: None }) => Some(&vm.obj(*g).kind),
        _ => None,
    };
    if !matches!(held("flags", 0), Some(Kind::Native { f, .. }) if *f as usize == proto_flags as NativeFn as usize) {
        return None;
    }
    let have = &d.flags;
    let mut out = [0u16; 8];
    let mut n = 0;
    for (i, (name, c)) in FLAG_NAMES.into_iter().enumerate() {
        let ok = matches!(held(name, i + 1), Some(Kind::Native { f, data: Value::Num(x), .. }) if *f as usize == proto_flag as NativeFn as usize && *x == c as u32 as f64);
        if !ok {
            return None;
        }
        if let (true, Some(x)) = (flags_has(have, c), out.get_mut(n)) {
            *x = c as u16;
            n += 1;
        }
    }
    Some(JsStr::from_slice(out.get(..n)?))
}

fn set_last_index(vm: &mut Vm, r: ObjId, v: f64) -> Res<()> {
    vm.put(&Value::Obj(r), vm.keys.last_index.clone(), Value::Num(v), true)
}

fn get_last_index(vm: &mut Vm, r: ObjId) -> Res<f64> {
    let v = vm.get(r, &vm.keys.last_index.clone())?;
    vm.to_length(&v)
}

pub fn sym_match(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "[Symbol.match]")?;
    let s = vm.to_string(&arg(args, 0))?;
    let flags = get_flags_string(vm, r)?;
    if !flags_has(&flags, 'g') {
        return regexp_exec(vm, r, &s);
    }
    let full = flags_has(&flags, 'u') || flags_has(&flags, 'v');
    set_last_index(vm, r, 0.0)?;
    let a = vm.new_array(Vec::new());
    let mut n = 0u32;
    loop {
        let res = regexp_exec(vm, r, &s)?;
        let Value::Obj(ro) = res else {
            return Ok(if n == 0 { Value::Null } else { Value::Obj(a) });
        };
        let m = vm.get(ro, &PropKey::index(0))?;
        let ms = vm.to_string(&m)?;
        vm.create_data(a, PropKey::index(n), Value::Str(ms.clone()))?;
        // (Endless with a changed `exec` or `flags`: each kept match costs about 256 bytes, with what it leaves for the collector.)
        if (n as usize + 1).saturating_mul(256) > vm.limits.max_memory_bytes {
            return vm.fatal(crate::JsError::OutOfMemory);
        }
        if ms.is_empty() {
            let li = get_last_index(vm, r)?;
            set_last_index(vm, r, advance(s.units(), li, full))?;
        }
        n += 1;
    }
}

pub fn sym_search(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "[Symbol.search]")?;
    let s = vm.to_string(&arg(args, 0))?;
    let prev = vm.get(r, &vm.keys.last_index.clone())?;
    if !vm.same_value(&prev, &Value::Num(0.0)) {
        set_last_index(vm, r, 0.0)?;
    }
    let res = regexp_exec(vm, r, &s)?;
    let cur = vm.get(r, &vm.keys.last_index.clone())?;
    if !vm.same_value(&cur, &prev) {
        vm.put(&Value::Obj(r), vm.keys.last_index.clone(), prev, true)?;
    }
    match res {
        Value::Obj(ro) => vm.get(ro, &vm.key("index")),
        _ => Ok(Value::Num(-1.0)),
    }
}

pub fn sym_replace(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "[Symbol.replace]")?;
    let s = vm.to_string(&arg(args, 0))?;
    let len = s.len();
    let rv = arg(args, 1);
    let functional = vm.is_callable(&rv);
    let template = if functional { None } else { Some(vm.to_string(&rv)?) };
    let plain = plain_flags(vm, r);
    let flags = match &plain {
        Some(f) => f.clone(),
        None => {
            let f = vm.get(r, &vm.key("flags"))?;
            vm.to_string(&f)?
        }
    };
    let global = flags_has(&flags, 'g');
    let full = flags_has(&flags, 'u') || flags_has(&flags, 'v');
    if plain.is_some() {
        if let Some(v) = replace_direct(vm, r, &s, &rv, template.as_ref(), global)? {
            return Ok(v);
        }
    }
    if global {
        set_last_index(vm, r, 0.0)?;
    }
    let mut results = Vec::new();
    let base = vm.roots.len();
    loop {
        // (A changed `exec` or `flags` can make this loop endless: each kept result costs about 1 KiB.)
        if (results.len() + 1).saturating_mul(1024) > vm.limits.max_memory_bytes {
            vm.roots.truncate(base);
            return vm.fatal(crate::JsError::OutOfMemory);
        }
        let res = match regexp_exec(vm, r, &s) {
            Ok(v) => v,
            Err(e) => {
                vm.roots.truncate(base);
                return Err(e);
            }
        };
        let Value::Obj(ro) = res else { break };
        results.push(ro);
        vm.roots.push(Value::Obj(ro));
        if !global {
            break;
        }
        let step = (|| {
            let m = vm.get(ro, &PropKey::index(0))?;
            let ms = vm.to_string(&m)?;
            if ms.is_empty() {
                let li = get_last_index(vm, r)?;
                set_last_index(vm, r, advance(s.units(), li, full))?;
            }
            Ok(())
        })();
        if let Err(e) = step {
            vm.roots.truncate(base);
            return Err(e);
        }
    }
    let out = (|| {
        let mut acc: Vec<u16> = Vec::new();
        let mut next = 0usize;
        for ro in &results {
            let l = vm.get(*ro, &vm.key("length"))?;
            let rl = vm.to_length(&l)?;
            let ncap = if rl >= 1.0 { rl as usize - 1 } else { 0 };
            let m = vm.get(*ro, &PropKey::index(0))?;
            let matched = vm.to_string(&m)?;
            let idx = vm.get(*ro, &vm.key("index"))?;
            let pos = vm.to_integer_or_infinity(&idx)?.clamp(0.0, len as f64) as usize;
            let mut caps = Vec::with_capacity(ncap);
            for k in 1..=ncap {
                vm.charge()?;
                let c = vm.get(*ro, &PropKey::index(k as u32))?;
                caps.push(if c.is_undefined() { c } else { Value::Str(vm.to_string(&c)?) });
            }
            let named = vm.get(*ro, &vm.key("groups"))?;
            let rep: Vec<u16> = match &template {
                None => {
                    let mut ra = vec![Value::Str(matched.clone())];
                    ra.extend(caps.iter().cloned());
                    ra.push(Value::Num(pos as f64));
                    ra.push(Value::Str(s.clone()));
                    if !named.is_undefined() {
                        ra.push(named.clone());
                    }
                    let v = vm.call(&rv, Value::Undefined, &ra)?;
                    vm.to_string(&v)?.units().to_vec()
                }
                Some(tp) => {
                    let nc = if named.is_undefined() { named } else { Value::Obj(vm.to_object(&named)?) };
                    crate::strings::get_substitution(vm, matched.units(), s.units(), pos, &caps, &nc, tp.units())?
                }
            };
            if pos >= next {
                acc.extend_from_slice(&s.units()[next..pos]);
                acc.extend(rep);
                next = pos + matched.len();
            }
            if acc.len() > (1 << 29) {
                return vm.throw("RangeError", "Invalid string length");
            }
        }
        if next < len {
            acc.extend_from_slice(&s.units()[next..]);
        }
        Ok(Value::Str(JsStr::from_units(acc)))
    })();
    vm.roots.truncate(base);
    out
}

/// @@replace for a RegExp of the engine that nothing has changed (part 313): its flags plain (`plain_flags`), its `exec`
/// the engine's own, `lastIndex` a writable Number, no named groups. Then no code can see the match results nor the
/// writes of `lastIndex` between the matches: the matches are found directly (the steps of RegExpBuiltinExec, without
/// the result arrays), then `lastIndex` and the legacy statics get their final values once, before the first call of
/// the replacer (as in 22.2.6.11: all the matches first, then the replacements). `None`: nothing done, take the steps.
fn replace_direct(vm: &mut Vm, r: ObjId, s: &JsStr, rv: &Value, template: Option<&JsStr>, global: bool) -> Res<Option<Value>> {
    // (`plain_flags` has seen that `r` has only `lastIndex` and the realm's own prototype.)
    let own_exec = vm.obj(r).proto.is_some_and(|p| {
        matches!(vm.obj(p).props.get_hinted(&vm.key("exec"), &vm.flag_places[9]).map(|x| &x.slot),
            Some(Slot::Data(Value::Obj(g))) if matches!(vm.obj(*g).kind, Kind::Native { f, .. } if f as usize == proto_exec as NativeFn as usize))
    });
    if !own_exec {
        return Ok(None);
    }
    let start = match vm.obj(r).props.get(&vm.keys.last_index) {
        Some(Prop { slot: Slot::Data(Value::Num(n)), writable: true, .. }) => *n,
        _ => return Ok(None),
    };
    let Some(d) = data(vm, r) else { return Ok(None) };
    if d.names.iter().any(|x| x.is_some()) {
        return Ok(None);
    }
    let (prog, legacy) = (d.prog.clone(), d.legacy);
    let sticky = flags_has(&d.flags, 'y');
    let full = flags_has(&d.flags, 'u') || flags_has(&d.flags, 'v');
    let u = s.units();
    let len = u.len();
    let none = regex_exec::none();
    let mut last = if !global && sticky { vm.to_length(&Value::Num(start))? } else { 0.0 };
    // (where the match was looked for, its captures)
    let mut found: Vec<(usize, Vec<usize>)> = Vec::new();
    loop {
        let m = loop {
            if last > len as f64 {
                break None;
            }
            let at = last as usize;
            let c = if regex_exec::may_start(&prog, u, at) { regex_exec::match_at(vm, &prog, u, at)? } else { None };
            match c {
                Some(c) => break Some((at, c)),
                None if sticky => break None,
                None => last = advance(u, last, full),
            }
        };
        let Some((at, c)) = m else {
            last = 0.0;
            break;
        };
        let end = c.get(1).copied().unwrap_or(at);
        last = end as f64;
        let empty = c.first().is_none_or(|&b| b >= end);
        found.push((at, c));
        if !global {
            break;
        }
        if empty {
            last = advance(u, last, full);
        }
    }
    if global || sticky {
        set_last_index(vm, r, last)?;
    }
    let ncap = prog.ncap as usize;
    let span = |c: &[usize], i: usize| match (c.get(2 * i), c.get(2 * i + 1)) {
        (Some(&a), Some(&b)) if a != none && b != none => Some((a.min(len), b.min(len))),
        _ => None,
    };
    if let Some((at, c)) = found.last() {
        if legacy {
            let end = c.get(1).copied().unwrap_or(*at);
            let mut spans: Vec<Option<(usize, usize)>> = vec![Some((c.first().copied().unwrap_or(*at), end))];
            spans.extend((1..=ncap.min(9)).map(|i| span(c, i)));
            let last_paren = if ncap >= 1 { span(c, ncap) } else { None };
            *vm.regexp_statics = Statics { subject: Some(s.clone()), input: None, spans, last_paren, invalid: false };
        } else {
            *vm.regexp_statics = Statics { invalid: true, ..Statics::default() };
        }
    }
    let mut acc: Vec<u16> = Vec::new();
    let mut next = 0usize;
    for (at, c) in &found {
        let pos = (*at).min(len);
        let end = c.get(1).copied().unwrap_or(pos).clamp(pos, len);
        let matched = &u[pos..end];
        let mut caps = Vec::with_capacity(ncap);
        for k in 1..=ncap {
            vm.charge()?;
            caps.push(match span(c, k) {
                Some((a, b)) if a <= b => Value::Str(JsStr::from_slice(&u[a..b])),
                Some(_) => Value::Str(JsStr::from_str("")),
                None => Value::Undefined,
            });
        }
        let rep: Vec<u16> = match template {
            None => {
                let mut ra = Vec::with_capacity(ncap + 3);
                ra.push(Value::Str(JsStr::from_slice(matched)));
                ra.extend(caps);
                ra.push(Value::Num(pos as f64));
                ra.push(Value::Str(s.clone()));
                let v = vm.call(rv, Value::Undefined, &ra)?;
                vm.to_string(&v)?.units().to_vec()
            }
            Some(tp) => crate::strings::get_substitution(vm, matched, u, pos, &caps, &Value::Undefined, tp.units())?,
        };
        if pos >= next {
            acc.extend_from_slice(&u[next..pos]);
            acc.extend(rep);
            next = pos + matched.len();
        }
        if acc.len() > (1 << 29) {
            return vm.throw("RangeError", "Invalid string length");
        }
    }
    if next < len {
        acc.extend_from_slice(&u[next..]);
    }
    Ok(Some(Value::Str(JsStr::from_units(acc))))
}

pub fn sym_split(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "[Symbol.split]")?;
    let s = vm.to_string(&arg(args, 0))?;
    let default = vm.intr.regexp_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
    let c = crate::promise::species_constructor(vm, r, default)?;
    let flags = get_flags_string(vm, r)?;
    let unicode = flags_has(&flags, 'u') || flags_has(&flags, 'v');
    let new_flags = if flags_has(&flags, 'y') {
        flags.clone()
    } else {
        flags.concat(&JsStr::from_str("y"))
    };
    let splitter = vm.construct(&c, &[Value::Obj(r), Value::Str(new_flags)], None)?;
    let Value::Obj(sp) = splitter else { return vm.type_error("splitter is not an object") };
    let a = vm.new_array(Vec::new());
    let mut n = 0u32;
    let limit = arg(args, 1);
    let lim = if limit.is_undefined() { u32::MAX } else { to_uint32(vm.to_number(&limit)?) };
    if lim == 0 {
        return Ok(Value::Obj(a));
    }
    let size = s.len();
    if size == 0 {
        let z = regexp_exec(vm, sp, &s)?;
        if !matches!(z, Value::Null) {
            return Ok(Value::Obj(a));
        }
        vm.create_data(a, PropKey::index(0), Value::Str(s))?;
        return Ok(Value::Obj(a));
    }
    // A splitter made by the engine's own RegExp, with the engine's own `exec`, is never seen by any code: setting and
    // reading its `lastIndex` and calling `exec` at each place can be left out, matching directly (the same results).
    let own = matches!(c, Value::Obj(co) if Some(co) == vm.intr.regexp_ctor) && untouched(vm, sp, "exec", proto_exec, false);
    if let (true, Some(prog)) = (own, data(vm, sp).map(|d| d.prog.clone())) {
        return split_direct(vm, &prog, &s, a, lim, unicode);
    }
    let mut p = 0usize;
    let mut q = 0usize;
    while q < size {
        set_last_index(vm, sp, q as f64)?;
        let z = regexp_exec(vm, sp, &s)?;
        let Value::Obj(zo) = z else {
            q = advance(s.units(), q as f64, unicode) as usize;
            continue;
        };
        let e = get_last_index(vm, sp)?.min(size as f64) as usize;
        if e == p {
            q = advance(s.units(), q as f64, unicode) as usize;
            continue;
        }
        vm.create_data(a, PropKey::index(n), substr(&s, p, q))?;
        n += 1;
        if n == lim {
            return Ok(Value::Obj(a));
        }
        p = e;
        let l = vm.get(zo, &vm.key("length"))?;
        let ncap = (vm.to_length(&l)? - 1.0).max(0.0) as u32;
        for i in 1..=ncap {
            let cap = vm.get(zo, &PropKey::index(i))?;
            vm.create_data(a, PropKey::index(n), cap)?;
            n += 1;
            if n == lim {
                return Ok(Value::Obj(a));
            }
        }
        q = p;
    }
    vm.create_data(a, PropKey::index(n), substr(&s, p, size))?;
    Ok(Value::Obj(a))
}

/// The loop of @@split (22.2.6.14, steps 19-21) for a splitter no code can see: at each place q the matcher is tried
/// directly, as the sticky `exec` would, and the pieces and captures are put into `a` as the steps do.
fn split_direct(vm: &mut Vm, prog: &regex_exec::Prog, s: &JsStr, a: ObjId, lim: u32, unicode: bool) -> Res<Value> {
    let size = s.len();
    let none = regex_exec::none();
    let mut n = 0u32;
    let (mut p, mut q) = (0usize, 0usize);
    while q < size {
        let found = if regex_exec::may_start(prog, s.units(), q) { regex_exec::match_at(vm, prog, s.units(), q)? } else { None };
        let Some(caps) = found else {
            q = advance(s.units(), q as f64, unicode) as usize;
            continue;
        };
        let e = caps.get(1).copied().unwrap_or(q).min(size);
        if e == p {
            q = advance(s.units(), q as f64, unicode) as usize;
            continue;
        }
        vm.create_data(a, PropKey::index(n), substr(s, p, q))?;
        n += 1;
        if n == lim {
            return Ok(Value::Obj(a));
        }
        p = e;
        for i in 1..=prog.ncap as usize {
            let cap = match (caps.get(2 * i), caps.get(2 * i + 1)) {
                (Some(&cs), Some(&ce)) if cs != none && ce != none => substr(s, cs, ce),
                _ => Value::Undefined,
            };
            vm.create_data(a, PropKey::index(n), cap)?;
            n += 1;
            if n == lim {
                return Ok(Value::Obj(a));
            }
        }
        q = p;
    }
    vm.create_data(a, PropKey::index(n), substr(s, p, size))?;
    Ok(Value::Obj(a))
}

pub fn sym_match_all(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = this_obj(vm, &t, "[Symbol.matchAll]")?;
    let s = vm.to_string(&arg(args, 0))?;
    let default = vm.intr.regexp_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
    let c = crate::promise::species_constructor(vm, r, default)?;
    let flags = get_flags_string(vm, r)?;
    let matcher = vm.construct(&c, &[Value::Obj(r), Value::Str(flags.clone())], None)?;
    let li = get_last_index(vm, r)?;
    let Value::Obj(mo) = matcher else { return vm.type_error("matcher is not an object") };
    set_last_index(vm, mo, li)?;
    let global = flags_has(&flags, 'g');
    let full = flags_has(&flags, 'u') || flags_has(&flags, 'v');
    let p = vm.intr.regexp_string_iter_proto;
    let it = vm.alloc(Object::new(p, Kind::RegExpStringIter { r: mo, s, global, full, done: false }));
    Ok(Value::Obj(it))
}

/// %RegExpStringIteratorPrototype%.next.
pub fn rsi_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let it = match &t {
        Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::RegExpStringIter { .. }) => *o,
        _ => return vm.type_error("not a RegExp String Iterator"),
    };
    let Kind::RegExpStringIter { r, s, global, full, done } = &vm.obj(it).kind else { return vm.type_error("not a RegExp String Iterator") };
    let (r, s, global, full, done) = (*r, s.clone(), *global, *full, *done);
    if done {
        return Ok(vm.create_iter_result(Value::Undefined, true));
    }
    let m = regexp_exec(vm, r, &s)?;
    let set_done = |vm: &mut Vm| -> Res<()> {
        if let Some(o) = vm.obj_mut(it) {
            if let Kind::RegExpStringIter { done, .. } = &mut o.kind {
                *done = true;
            }
        }
        Ok(())
    };
    let Value::Obj(mo) = m else {
        set_done(vm)?;
        return Ok(vm.create_iter_result(Value::Undefined, true));
    };
    if global {
        let ms = vm.get(mo, &PropKey::index(0))?;
        let ms = vm.to_string(&ms)?;
        if ms.is_empty() {
            let li = get_last_index(vm, r)?;
            set_last_index(vm, r, advance(s.units(), li, full))?;
        }
        return Ok(vm.create_iter_result(m, false));
    }
    set_done(vm)?;
    Ok(vm.create_iter_result(m, false))
}

/// RegExp.escape (22.2.5.1).
pub fn regexp_escape(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Str(s) = arg(args, 0) else { return vm.type_error("RegExp.escape requires a string") };
    let u = s.units();
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    let hex2 = |out: &mut Vec<u16>, c: u32| {
        out.extend(alloc::format!("\\x{:02x}", c).encode_utf16());
    };
    while i < u.len() {
        let a = u[i];
        let (cp, n) = if (0xD800..0xDC00).contains(&a) && i + 1 < u.len() && (0xDC00..0xE000).contains(&u[i + 1]) {
            (0x10000 + (((a as u32) - 0xD800) << 10) + (u[i + 1] as u32 - 0xDC00), 2)
        } else {
            (a as u32, 1)
        };
        let ch = char::from_u32(cp);
        if out.is_empty() && ch.is_some_and(|c| c.is_ascii_alphanumeric()) {
            hex2(&mut out, cp);
        } else if "^$\\.*+?()[]{}|/".chars().any(|x| x as u32 == cp) {
            out.push(b'\\' as u16);
            out.push(cp as u16);
        } else if let Some(e) = match cp {
            0x09 => Some('t'),
            0x0A => Some('n'),
            0x0B => Some('v'),
            0x0C => Some('f'),
            0x0D => Some('r'),
            _ => None,
        } {
            out.push(b'\\' as u16);
            out.push(e as u16);
        } else if ",-=<>#&!%:;@~'`\"".chars().any(|x| x as u32 == cp)
            || ch.is_some_and(|c| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c))
            || (0xD800..0xE000).contains(&cp)
        {
            if cp <= 0xFF {
                hex2(&mut out, cp);
            } else {
                for unit in &u[i..i + n] {
                    out.extend(alloc::format!("\\u{:04x}", unit).encode_utf16());
                }
            }
        } else {
            out.extend_from_slice(&u[i..i + n]);
        }
        i += n;
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

/// GetLegacyRegExpStaticProperty: slot from the getter's data; only %RegExp% itself as receiver.
fn legacy_get(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let slot = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Num(n), .. }) => *n as usize,
        _ => 0,
    };
    if !matches!(t, Value::Obj(o) if Some(o) == vm.intr.regexp_ctor) {
        return vm.type_error("RegExp legacy static property read on another receiver");
    }
    let st = &vm.regexp_statics;
    if st.invalid && !(slot == 0 && st.input.is_some()) {
        return vm.type_error("RegExp legacy static property is not available");
    }
    if let (0, Some(s)) = (slot, &st.input) {
        return Ok(Value::Str(s.clone()));
    }
    let Some(s) = &st.subject else { return Ok(Value::str("")) };
    let whole = st.spans.first().copied().flatten().unwrap_or((0, 0));
    let span = match slot {
        0 => return Ok(Value::Str(s.clone())),
        1 => Some(whole),
        2 => st.last_paren,
        3 => Some((0, whole.0)),
        4 => Some((whole.1, s.len())),
        _ => st.spans.get(slot - 4).copied().flatten(),
    };
    Ok(span.map_or_else(|| Value::str(""), |(a, b)| substr(s, a, b)))
}

/// SetLegacyRegExpStaticProperty for `RegExp.input` / `RegExp.$_`.
fn legacy_set_input(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !matches!(t, Value::Obj(o) if Some(o) == vm.intr.regexp_ctor) {
        return vm.type_error("RegExp legacy static property written on another receiver");
    }
    let s = vm.to_string(&arg(args, 0))?;
    vm.regexp_statics.input = Some(s);
    Ok(Value::Undefined)
}

fn setup_legacy(vm: &mut Vm, rc: ObjId) {
    *vm.regexp_statics = Statics::default();
    let mut list: Vec<(String, usize, bool)> = alloc::vec![
        ("input".into(), 0, true),
        ("$_".into(), 0, true),
        ("lastMatch".into(), 1, false),
        ("$&".into(), 1, false),
        ("lastParen".into(), 2, false),
        ("$+".into(), 2, false),
        ("leftContext".into(), 3, false),
        ("$`".into(), 3, false),
        ("rightContext".into(), 4, false),
        ("$'".into(), 4, false),
    ];
    for i in 1..=9 {
        list.push((alloc::format!("${i}"), 4 + i, false));
    }
    for (name, slot, settable) in list {
        let g = vm.make_native(&alloc::format!("get {name}"), 0, legacy_get, false);
        if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(g) {
            *data = Value::Num(slot as f64);
        }
        let s = if settable { Some(vm.make_native(&alloc::format!("set {name}"), 1, legacy_set_input, false)) } else { None };
        if let Some(o) = vm.obj_mut(rc) {
            o.props.insert(PropKey::from_str(&name), Prop { slot: Slot::Accessor { get: Some(g), set: s }, writable: false, enumerable: false, configurable: true });
        }
    }
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let object_proto = vm.intr.object_proto;
    let rp = vm.new_object(object_proto);
    vm.intr.regexp_proto = Some(rp);
    let rc = vm.make_native("RegExp", 2, regexp_construct, true);
    vm.intr.regexp_ctor = Some(rc);
    setup_legacy(vm, rc);
    if let Some(o) = vm.obj_mut(rc) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(rp), false, false, false));
    }
    if let Some(o) = vm.obj_mut(rp) {
        o.props.insert(PropKey::from_str("constructor"), Prop::data(Value::Obj(rc), true, false, true));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("RegExp"), Prop::data(Value::Obj(rc), true, false, true));
    }
    method(vm, rc, "escape", 1, regexp_escape);
    let sp = vm.wk.species;
    let acc = |vm: &mut Vm, o: ObjId, key: PropKey, name: &str, f: NativeFn, data: Value| {
        let g = vm.make_native(name, 0, f, false);
        if let Some(obj) = vm.obj_mut(g) {
            if let Kind::Native { data: d, .. } = &mut obj.kind {
                *d = data;
            }
        }
        if let Some(obj) = vm.obj_mut(o) {
            obj.props.insert(key, Prop { slot: Slot::Accessor { get: Some(g), set: None }, writable: false, enumerable: false, configurable: true });
        }
    };
    acc(vm, rc, PropKey::Sym(sp), "get [Symbol.species]", species_getter, Value::Undefined);
    for (n, l, f) in [("exec", 1, proto_exec as NativeFn), ("test", 1, proto_test), ("toString", 0, proto_to_string), ("compile", 2, proto_compile)] {
        method(vm, rp, n, l, f);
    }
    for (name, c) in [("dotAll", 's'), ("global", 'g'), ("hasIndices", 'd'), ("ignoreCase", 'i'), ("multiline", 'm'), ("sticky", 'y'), ("unicode", 'u'), ("unicodeSets", 'v')] {
        let gname = alloc::format!("get {name}");
        acc(vm, rp, PropKey::from_str(name), &gname, proto_flag, Value::Num(c as u32 as f64));
    }
    acc(vm, rp, PropKey::from_str("flags"), "get flags", proto_flags, Value::Undefined);
    acc(vm, rp, PropKey::from_str("source"), "get source", proto_source, Value::Undefined);
    for (sym, name, l, f) in [
        (vm.wk.match_, "[Symbol.match]", 1, sym_match as NativeFn),
        (vm.wk.match_all, "[Symbol.matchAll]", 1, sym_match_all),
        (vm.wk.replace, "[Symbol.replace]", 2, sym_replace),
        (vm.wk.search, "[Symbol.search]", 1, sym_search),
        (vm.wk.split, "[Symbol.split]", 2, sym_split),
    ] {
        let m = vm.make_native(name, l, f, false);
        if let Some(o) = vm.obj_mut(rp) {
            o.props.insert(PropKey::Sym(sym), Prop::data(Value::Obj(m), true, false, true));
        }
    }
    // %RegExpStringIteratorPrototype%
    let ip = vm.intr.iterator_proto;
    let rsip = vm.new_object(ip);
    method(vm, rsip, "next", 0, rsi_next);
    let tag = vm.wk.to_string_tag;
    if let Some(o) = vm.obj_mut(rsip) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("RegExp String Iterator"), false, false, true));
    }
    vm.intr.regexp_string_iter_proto = Some(rsip);
}

fn species_getter(_vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(t)
}
