//! ShadowRealm (proposal tested by test262): a separate realm that exchanges only primitives and wrapped
//! functions with its creator. `evaluate` runs a script there; `importValue` imports a module export.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn this_shadow(vm: &mut Vm, t: &Value, name: &str) -> Res<u32> {
    if let Value::Obj(o) = t {
        if let Kind::ShadowRealm(r) = vm.obj(*o).kind {
            return Ok(r);
        }
    }
    let m = alloc::format!("ShadowRealm.prototype.{name} called on incompatible receiver");
    vm.type_error(&m)
}

/// A TypeError made in realm `r`.
fn type_error_in(vm: &mut Vm, r: u32, msg: &str) -> Value {
    let saved = vm.cur_realm;
    vm.switch_realm(r);
    let e = vm.make_error("TypeError", msg);
    vm.switch_realm(saved);
    e
}

/// GetWrappedValue(realm, value): primitives pass, callables are wrapped, other objects are a TypeError.
pub fn wrapped_value(vm: &mut Vm, realm: u32, v: Value) -> Res<Value> {
    match v {
        Value::Obj(o) => {
            if !vm.is_callable(&v) {
                return Err(type_error_in(vm, realm, "ShadowRealm: only primitives and callables cross the boundary"));
            }
            wrap_function(vm, realm, o)
        }
        other => Ok(other),
    }
}

/// WrappedFunctionCreate(realm, target), with CopyNameAndLength.
fn wrap_function(vm: &mut Vm, realm: u32, target: ObjId) -> Res<Value> {
    let saved = vm.cur_realm;
    vm.switch_realm(realm);
    let fp = vm.intr.function_proto;
    let w = vm.alloc(Object::new(fp, Kind::Wrapped { target }));
    vm.switch_realm(saved);
    let r = (|| -> Res<()> {
        let mut l = 0.0;
        if vm.get_own_prop(target, &PropKey::from_str("length"))?.is_some() {
            if let Value::Num(n) = vm.get(target, &PropKey::from_str("length"))? {
                l = if n == f64::INFINITY {
                    f64::INFINITY
                } else if n == f64::NEG_INFINITY {
                    0.0
                } else {
                    let i = vm.to_integer_or_infinity(&Value::Num(n))?;
                    i.max(0.0)
                };
            }
        }
        let name = match vm.get(target, &PropKey::from_str("name"))? {
            Value::Str(s) => s,
            _ => JsStr::from_str(""),
        };
        if let Some(o) = vm.obj_mut(w) {
            o.props.insert(PropKey::from_str("length"), Prop::data(Value::Num(l), false, false, true));
            o.props.insert(PropKey::from_str("name"), Prop::data(Value::Str(name), false, false, true));
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(Value::Obj(w)),
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            Err(type_error_in(vm, realm, "ShadowRealm: cannot copy the name and length of the wrapped function"))
        }
    }
}

/// [[Call]] of a wrapped function exotic object.
pub fn call_wrapped(vm: &mut Vm, f: ObjId, this: Value, args: &[Value]) -> Res<Value> {
    let Kind::Wrapped { target } = vm.obj(f).kind else { return vm.type_error("not a wrapped function") };
    let caller = vm.fn_realm(f);
    let r = (|| -> Res<Value> {
        let target_realm = vm.get_function_realm(target)?;
        let mut wargs = Vec::with_capacity(args.len());
        for a in args {
            wargs.push(wrapped_value(vm, target_realm, a.clone())?);
        }
        let wthis = wrapped_value(vm, target_realm, this)?;
        vm.call(&Value::Obj(target), wthis, &wargs)
    })();
    match r {
        Ok(v) => wrapped_value(vm, caller, v),
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            Err(type_error_in(vm, caller, "ShadowRealm: the wrapped function threw"))
        }
    }
}

fn shadow_construct(vm: &mut Vm, _t: Value, _a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor ShadowRealm requires 'new'") };
    let d = vm.intr.shadow_realm_proto;
    let p = vm.proto_from_ctor(nt, d)?;
    if vm.realms.len() > 64 {
        return vm.fatal(crate::JsError::OutOfMemory);
    }
    let _g = vm.create_realm_inner(false);
    let r = (vm.realms.len() - 1) as u32;
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::ShadowRealm(r)))))
}

fn shadow_evaluate(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let realm = this_shadow(vm, &t, "evaluate")?;
    let Value::Str(src) = arg(args, 0) else { return vm.type_error("ShadowRealm.prototype.evaluate: the source must be a string") };
    let caller = vm.cur_realm;
    let text = src.to_rust();
    // Early errors are a SyntaxError of the caller's realm.
    if let Err(e) = crate::parser::parse_program(&text, false, vm.limits.max_nesting) {
        if e.unsupported {
            return vm.fatal(crate::JsError::Unsupported(e.msg));
        }
        return vm.throw("SyntaxError", &e.msg);
    }
    vm.switch_realm(realm);
    // As an indirect eval: `let` / `const` stay local to each call.
    let r = vm.eval_global(&text, false);
    vm.switch_realm(caller);
    match r {
        Ok(v) => wrapped_value(vm, caller, v),
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            vm.type_error("ShadowRealm.prototype.evaluate: the evaluation threw")
        }
    }
}

fn shadow_import_value(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let realm = this_shadow(vm, &t, "importValue")?;
    let spec = vm.to_string(&arg(args, 0))?;
    let Value::Str(name) = arg(args, 1) else { return vm.type_error("ShadowRealm.prototype.importValue: the export name must be a string") };
    let caller = vm.cur_realm;
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    let referrer = vm.script_name.clone();
    vm.switch_realm(realm);
    let r = crate::module::import_namespace(vm, &spec.to_rust(), &referrer);
    vm.switch_realm(caller);
    let r = r.and_then(|ns| {
        let k = PropKey::Str(name.clone());
        if !vm.has_property(ns, &k)? {
            return vm.type_error("ShadowRealm.prototype.importValue: the module has no such export");
        }
        let v = vm.get(ns, &k)?;
        wrapped_value(vm, caller, v)
    });
    match r {
        Ok(v) => crate::promise::fulfill_promise(vm, p, v),
        Err(_) if vm.fatal.is_some() => return Err(Value::Empty),
        Err(_) => {
            let e = vm.make_error("TypeError", "ShadowRealm.prototype.importValue: the import failed");
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(Value::Obj(p))
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let op = vm.intr.object_proto;
    let p = vm.new_object(op);
    vm.intr.shadow_realm_proto = Some(p);
    let c = vm.make_native("ShadowRealm", 0, shadow_construct, true);
    if let Some(o) = vm.obj_mut(c) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(p), false, false, false));
    }
    method(vm, p, "evaluate", 1, shadow_evaluate);
    method(vm, p, "importValue", 2, shadow_import_value);
    let tag = vm.wk.to_string_tag;
    if let Some(o) = vm.obj_mut(p) {
        o.props.insert(PropKey::from_str("constructor"), Prop::data(Value::Obj(c), true, false, true));
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("ShadowRealm"), false, false, true));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("ShadowRealm"), Prop::data(Value::Obj(c), true, false, true));
    }
}
