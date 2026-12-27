//! Proxy exotic objects (ECMA-262 10.5) and the Proxy constructor (28.2).
//! Every internal method checks the handler's trap and then the invariants the standard requires.

use crate::builtins::{from_desc, to_desc};
use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

/// Is `o` a Proxy exotic object?
pub fn is_proxy(vm: &Vm, o: ObjId) -> bool {
    matches!(vm.obj(o).kind, Kind::Proxy { .. })
}

/// The (target, handler) of a proxy; TypeError when revoked.
fn parts(vm: &mut Vm, p: ObjId) -> Res<(ObjId, ObjId)> {
    match vm.obj(p).kind {
        // A global object seen from another site (`vm::outer_object`).
        Kind::Proxy { target: Some(t), away: Some(a), .. } if matches!((vm.sites.get(&vm.global), vm.sites.get(&t)), (Some(x), Some(y)) if x != y) => match vm.obj(a).kind {
            Kind::Proxy { target: Some(t), handler: Some(h), .. } => Ok((t, h)),
            _ => vm.type_error("No access to this object"),
        },
        Kind::Proxy { target: Some(t), handler: Some(h), .. } => Ok((t, h)),
        _ => vm.type_error("Cannot perform operation on a revoked proxy"),
    }
}

/// GetMethod(handler, name): undefined when absent.
fn trap(vm: &mut Vm, h: ObjId, name: &str) -> Res<Value> {
    let k = vm.atom_key(name);
    let f = vm.get(h, &k)?;
    if f.is_nullish() {
        return Ok(Value::Undefined);
    }
    if !vm.is_callable(&f) {
        return vm.type_error(&alloc::format!("proxy trap '{name}' is not a function"));
    }
    Ok(f)
}

/// Guards the host stack against long chains of proxies.
fn enter(vm: &mut Vm) -> Res<()> {
    vm.charge()?;
    if vm.native_depth > 400 {
        return vm.throw("RangeError", "Maximum call stack size exceeded");
    }
    vm.native_depth += 1;
    Ok(())
}

fn leave<T>(vm: &mut Vm, r: Res<T>) -> Res<T> {
    vm.native_depth -= 1;
    r
}

/// IsCompatiblePropertyDescriptor (10.1.6.2).
fn compatible(vm: &Vm, extensible: bool, d: &Desc, cur: Option<&Desc>) -> bool {
    match cur {
        None => extensible,
        Some(c) => {
            if c.configurable == Some(false) {
                if d.configurable == Some(true) {
                    return false;
                }
                if d.enumerable.is_some() && d.enumerable != c.enumerable {
                    return false;
                }
                let generic = !d.is_accessor() && !d.is_data();
                if !generic && d.is_accessor() != c.is_accessor() {
                    return false;
                }
                if c.is_accessor() {
                    if d.get.is_some() && d.get != c.get {
                        return false;
                    }
                    if d.set.is_some() && d.set != c.set {
                        return false;
                    }
                } else if !generic && c.writable == Some(false) {
                    if d.writable == Some(true) {
                        return false;
                    }
                    if let (Some(v), Some(cv)) = (&d.value, &c.value) {
                        if !vm.same_value(v, cv) {
                            return false;
                        }
                    }
                }
            }
            true
        }
    }
}

/// CompletePropertyDescriptor (6.2.6.6).
fn complete(d: &mut Desc) {
    if !d.is_accessor() {
        if d.value.is_none() {
            d.value = Some(Value::Undefined);
        }
        if d.writable.is_none() {
            d.writable = Some(false);
        }
    } else {
        if d.get.is_none() {
            d.get = Some(None);
        }
        if d.set.is_none() {
            d.set = Some(None);
        }
    }
    if d.enumerable.is_none() {
        d.enumerable = Some(false);
    }
    if d.configurable.is_none() {
        d.configurable = Some(false);
    }
}

// ---------------------------------------------------------------------- the internal methods (10.5.1 - 10.5.13)

pub fn get_prototype_of(vm: &mut Vm, p: ObjId) -> Res<Option<ObjId>> {
    enter(vm)?;
    let r = get_prototype_of_inner(vm, p);
    leave(vm, r)
}

fn get_prototype_of_inner(vm: &mut Vm, p: ObjId) -> Res<Option<ObjId>> {
    let (t, h) = parts(vm, p)?;
    let f = trap(vm, h, "getPrototypeOf")?;
    if f.is_undefined() {
        return vm.get_proto(t);
    }
    let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t)])?;
    let hp = match r {
        Value::Obj(o) => Some(o),
        Value::Null => None,
        _ => return vm.type_error("'getPrototypeOf' on proxy: trap returned neither object nor null"),
    };
    if vm.is_extensible(t)? {
        return Ok(hp);
    }
    let tp = vm.get_proto(t)?;
    if tp != hp {
        return vm.type_error("'getPrototypeOf' on proxy: proxy target is non-extensible but the trap did not return its actual prototype");
    }
    Ok(hp)
}

pub fn set_prototype_of(vm: &mut Vm, p: ObjId, v: Option<ObjId>) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "setPrototypeOf")?;
        if f.is_undefined() {
            return vm.set_proto(t, v);
        }
        let vv = v.map(Value::Obj).unwrap_or(Value::Null);
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), vv])?;
        if !vm.to_boolean(&r) {
            return Ok(false);
        }
        if vm.is_extensible(t)? {
            return Ok(true);
        }
        if vm.get_proto(t)? != v {
            return vm.type_error("'setPrototypeOf' on proxy: trap returned truish for setting a new prototype on the non-extensible proxy target");
        }
        Ok(true)
    })();
    leave(vm, r)
}

pub fn is_extensible(vm: &mut Vm, p: ObjId) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "isExtensible")?;
        if f.is_undefined() {
            return vm.is_extensible(t);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t)])?;
        let b = vm.to_boolean(&r);
        if b != vm.is_extensible(t)? {
            return vm.type_error("'isExtensible' on proxy: trap result does not reflect extensibility of proxy target");
        }
        Ok(b)
    })();
    leave(vm, r)
}

pub fn prevent_extensions(vm: &mut Vm, p: ObjId) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "preventExtensions")?;
        if f.is_undefined() {
            return vm.prevent_ext(t);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t)])?;
        let b = vm.to_boolean(&r);
        if b && vm.is_extensible(t)? {
            return vm.type_error("'preventExtensions' on proxy: trap returned truish but the proxy target is extensible");
        }
        Ok(b)
    })();
    leave(vm, r)
}

pub fn get_own_property(vm: &mut Vm, p: ObjId, k: &PropKey) -> Res<Option<Desc>> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "getOwnPropertyDescriptor")?;
        if f.is_undefined() {
            return vm.get_own_prop(t, k);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value()])?;
        if !matches!(r, Value::Obj(_) | Value::Undefined) {
            return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap returned neither object nor undefined");
        }
        let td = vm.get_own_prop(t, k)?;
        if r.is_undefined() {
            let Some(td) = td else { return Ok(None) };
            if td.configurable == Some(false) {
                return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap returned undefined for a non-configurable property");
            }
            if !vm.is_extensible(t)? {
                return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap returned undefined for a property of a non-extensible target");
            }
            return Ok(None);
        }
        let ext = vm.is_extensible(t)?;
        let mut rd = to_desc(vm, &r)?;
        complete(&mut rd);
        if !compatible(vm, ext, &rd, td.as_ref()) {
            return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap returned a descriptor incompatible with the target property");
        }
        if rd.configurable == Some(false) {
            match &td {
                None => return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap reported non-configurability for a missing property"),
                Some(d) if d.configurable == Some(true) => {
                    return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap reported non-configurability for a configurable property");
                }
                _ => {}
            }
            if rd.writable == Some(false) {
                if let Some(d) = &td {
                    if d.writable == Some(true) {
                        return vm.type_error("'getOwnPropertyDescriptor' on proxy: trap reported non-writable for a writable property");
                    }
                }
            }
        }
        Ok(Some(rd))
    })();
    leave(vm, r)
}

pub fn define_own_property(vm: &mut Vm, p: ObjId, k: PropKey, d: Desc) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "defineProperty")?;
        if f.is_undefined() {
            return vm.define_own_property(t, k, d);
        }
        let dobj = from_desc(vm, &d);
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value(), dobj])?;
        if !vm.to_boolean(&r) {
            return Ok(false);
        }
        let td = vm.get_own_prop(t, &k)?;
        let ext = vm.is_extensible(t)?;
        let config_false = d.configurable == Some(false);
        match &td {
            None => {
                if !ext {
                    return vm.type_error("'defineProperty' on proxy: trap returned truish for adding a property to a non-extensible target");
                }
                if config_false {
                    return vm.type_error("'defineProperty' on proxy: trap returned truish for defining a non-configurable property missing on the target");
                }
            }
            Some(cur) => {
                if !compatible(vm, ext, &d, Some(cur)) {
                    return vm.type_error("'defineProperty' on proxy: trap returned truish for adding a property incompatible with the target property");
                }
                if config_false && cur.configurable == Some(true) {
                    return vm.type_error("'defineProperty' on proxy: trap returned truish for defining a non-configurable property that is configurable on the target");
                }
                if cur.is_data() && cur.configurable == Some(false) && cur.writable == Some(true) && d.writable == Some(false) {
                    return vm.type_error("'defineProperty' on proxy: trap returned truish for making a non-configurable writable property non-writable");
                }
            }
        }
        Ok(true)
    })();
    leave(vm, r)
}

pub fn has(vm: &mut Vm, p: ObjId, k: &PropKey) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "has")?;
        if f.is_undefined() {
            return vm.has_property(t, k);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value()])?;
        let b = vm.to_boolean(&r);
        if !b {
            if let Some(td) = vm.get_own_prop(t, k)? {
                if td.configurable == Some(false) {
                    return vm.type_error("'has' on proxy: trap returned falsish for a non-configurable property");
                }
                if !vm.is_extensible(t)? {
                    return vm.type_error("'has' on proxy: trap returned falsish for a property of a non-extensible target");
                }
            }
        }
        Ok(b)
    })();
    leave(vm, r)
}

pub fn get(vm: &mut Vm, p: ObjId, k: &PropKey, receiver: Value) -> Res<Value> {
    if let PropKey::Str(s) = k {
        let v = if *k == vm.k_length { vm.quick_list_length(p) } else { s.array_index().and_then(|i| vm.quick_list_item(p, i as f64)) };
        if let Some(v) = v {
            return Ok(v);
        }
    }
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "get")?;
        if f.is_undefined() {
            return vm.get_with_receiver(t, k, receiver);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value(), receiver])?;
        if let Some(td) = vm.get_own_prop(t, k)? {
            if td.configurable == Some(false) {
                if td.is_data() && td.writable == Some(false) {
                    let tv = td.value.clone().unwrap_or(Value::Undefined);
                    if !vm.same_value(&r, &tv) {
                        return vm.type_error("'get' on proxy: trap result differs from a non-writable, non-configurable property");
                    }
                }
                if td.is_accessor() && td.get == Some(None) && !r.is_undefined() {
                    return vm.type_error("'get' on proxy: trap returned a value for a non-configurable accessor without a getter");
                }
            }
        }
        Ok(r)
    })();
    leave(vm, r)
}

pub fn set(vm: &mut Vm, p: ObjId, k: PropKey, v: Value, receiver: Value) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "set")?;
        if f.is_undefined() {
            return vm.set(t, k, v, receiver);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value(), v.clone(), receiver])?;
        if !vm.to_boolean(&r) {
            return Ok(false);
        }
        if let Some(td) = vm.get_own_prop(t, &k)? {
            if td.configurable == Some(false) {
                if td.is_data() && td.writable == Some(false) {
                    let tv = td.value.clone().unwrap_or(Value::Undefined);
                    if !vm.same_value(&v, &tv) {
                        return vm.type_error("'set' on proxy: trap returned truish for a non-writable, non-configurable property with a different value");
                    }
                }
                if td.is_accessor() && td.set == Some(None) {
                    return vm.type_error("'set' on proxy: trap returned truish for a non-configurable accessor without a setter");
                }
            }
        }
        Ok(true)
    })();
    leave(vm, r)
}

pub fn delete(vm: &mut Vm, p: ObjId, k: &PropKey) -> Res<bool> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "deleteProperty")?;
        if f.is_undefined() {
            return vm.delete(t, k);
        }
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), k.to_value()])?;
        if !vm.to_boolean(&r) {
            return Ok(false);
        }
        let Some(td) = vm.get_own_prop(t, k)? else { return Ok(true) };
        if td.configurable == Some(false) {
            return vm.type_error("'deleteProperty' on proxy: trap returned truish for a non-configurable property");
        }
        if !vm.is_extensible(t)? {
            return vm.type_error("'deleteProperty' on proxy: trap returned truish for a property of a non-extensible target");
        }
        Ok(true)
    })();
    leave(vm, r)
}

pub fn own_keys(vm: &mut Vm, p: ObjId) -> Res<Vec<PropKey>> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "ownKeys")?;
        if f.is_undefined() {
            return vm.own_keys(t);
        }
        let arr = vm.call(&f, Value::Obj(h), &[Value::Obj(t)])?;
        // CreateListFromArrayLike(trapResultArray, « String, Symbol »).
        let Value::Obj(ao) = arr else { return vm.type_error("'ownKeys' on proxy: trap returned a non-object") };
        let lv = vm.get(ao, &vm.key("length"))?;
        let len = vm.to_length(&lv)?;
        let mut keys: Vec<PropKey> = Vec::new();
        let mut i = 0.0;
        while i < len {
            vm.charge()?;
            let ik = vm.to_property_key(&Value::Num(i))?;
            let e = vm.get(ao, &ik)?;
            let k = match e {
                Value::Str(s) => PropKey::Str(s),
                Value::Sym(s) => PropKey::Sym(s),
                _ => return vm.type_error("'ownKeys' on proxy: trap result contains a value that is neither a string nor a symbol"),
            };
            if keys.contains(&k) {
                return vm.type_error("'ownKeys' on proxy: trap result contains a duplicate entry");
            }
            keys.push(k);
            i += 1.0;
        }
        let ext = vm.is_extensible(t)?;
        let tkeys = vm.own_keys(t)?;
        let mut conf = Vec::new();
        let mut nonconf = Vec::new();
        for k in tkeys {
            vm.charge()?;
            match vm.get_own_prop(t, &k)? {
                Some(d) if d.configurable == Some(false) => nonconf.push(k),
                _ => conf.push(k),
            }
        }
        if ext && nonconf.is_empty() {
            return Ok(keys);
        }
        let mut unchecked: Vec<Option<PropKey>> = keys.iter().cloned().map(Some).collect();
        for k in &nonconf {
            match unchecked.iter_mut().find(|u| u.as_ref() == Some(k)) {
                Some(u) => *u = None,
                None => return vm.type_error("'ownKeys' on proxy: trap result did not include a non-configurable key of the target"),
            }
        }
        if ext {
            return Ok(keys);
        }
        for k in &conf {
            match unchecked.iter_mut().find(|u| u.as_ref() == Some(k)) {
                Some(u) => *u = None,
                None => return vm.type_error("'ownKeys' on proxy: trap result did not include a key of the non-extensible target"),
            }
        }
        if unchecked.iter().any(|u| u.is_some()) {
            return vm.type_error("'ownKeys' on proxy: trap returned extra keys but the proxy target is non-extensible");
        }
        Ok(keys)
    })();
    leave(vm, r)
}

pub fn call(vm: &mut Vm, p: ObjId, this: Value, args: &[Value]) -> Res<Value> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "apply")?;
        if f.is_undefined() {
            return vm.call(&Value::Obj(t), this, args);
        }
        let a = vm.new_array(args.to_vec());
        vm.call(&f, Value::Obj(h), &[Value::Obj(t), this, Value::Obj(a)])
    })();
    leave(vm, r)
}

pub fn construct(vm: &mut Vm, p: ObjId, args: &[Value], nt: ObjId) -> Res<Value> {
    enter(vm)?;
    let r = (|| {
        let (t, h) = parts(vm, p)?;
        let f = trap(vm, h, "construct")?;
        if f.is_undefined() {
            return vm.construct(&Value::Obj(t), args, Some(nt));
        }
        let a = vm.new_array(args.to_vec());
        let r = vm.call(&f, Value::Obj(h), &[Value::Obj(t), Value::Obj(a), Value::Obj(nt)])?;
        if !matches!(r, Value::Obj(_)) {
            return vm.type_error("'construct' on proxy: trap returned non-object");
        }
        Ok(r)
    })();
    leave(vm, r)
}

/// IsArray (7.2.2) through proxies; TypeError on a revoked proxy.
pub fn is_array(vm: &mut Vm, v: &Value) -> Res<bool> {
    let mut cur = match v {
        Value::Obj(o) => *o,
        _ => return Ok(false),
    };
    loop {
        match vm.obj(cur).kind {
            Kind::Array(_) => return Ok(true),
            Kind::Proxy { target: Some(t), .. } => {
                vm.charge()?;
                cur = t;
            }
            Kind::Proxy { .. } => return vm.type_error("Cannot perform 'IsArray' on a revoked proxy"),
            _ => return Ok(false),
        }
    }
}

// ---------------------------------------------------------------------- the Proxy constructor (28.2)

/// ProxyCreate (10.5.14).
fn proxy_create(vm: &mut Vm, target: &Value, handler: &Value) -> Res<ObjId> {
    let Value::Obj(t) = target else { return vm.type_error("Cannot create proxy with a non-object as target or handler") };
    let Value::Obj(h) = handler else { return vm.type_error("Cannot create proxy with a non-object as target or handler") };
    let call = vm.is_callable(target);
    let ctor = vm.is_constructor(target);
    Ok(vm.alloc(Object::new(None, Kind::Proxy { target: Some(*t), handler: Some(*h), call, ctor, away: None })))
}

fn proxy_ctor(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    if nt.is_none() {
        return vm.type_error("Constructor Proxy requires 'new'");
    }
    Ok(Value::Obj(proxy_create(vm, &arg(args, 0), &arg(args, 1))?))
}

fn proxy_revocable(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let p = proxy_create(vm, &arg(args, 0), &arg(args, 1))?;
    let revoke = vm.make_native("", 0, proxy_revoke, false);
    if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(revoke) {
        *data = Value::Obj(p);
    }
    let o = vm.plain_object();
    vm.create_data(o, vm.key("proxy"), Value::Obj(p))?;
    vm.create_data(o, vm.key("revoke"), Value::Obj(revoke))?;
    Ok(Value::Obj(o))
}

fn proxy_revoke(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(me) = vm.current_native else { return Ok(Value::Undefined) };
    let p = match vm.obj_mut(me) {
        Some(Object { kind: Kind::Native { data, .. }, .. }) => core::mem::replace(data, Value::Null),
        _ => Value::Null,
    };
    if let Value::Obj(p) = p {
        if let Some(Object { kind: Kind::Proxy { target, handler, .. }, .. }) = vm.obj_mut(p) {
            *target = None;
            *handler = None;
        }
    }
    Ok(Value::Undefined)
}

pub fn setup(vm: &mut Vm) {
    let c = vm.make_native("Proxy", 2, proxy_ctor, true);
    crate::builtins::method(vm, c, "revocable", 2, proxy_revocable);
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("Proxy"), Prop::data(Value::Obj(c), true, false, true));
    }
}
