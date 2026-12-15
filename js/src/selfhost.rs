//! Built-ins written in JavaScript (our own code), for algorithms that await: `Array.fromAsync` (proposal
//! tested by test262). The script gets the intrinsics it needs through a helper object made here, so later
//! changes to globals by user code do not reach it; the native wrapper is what scripts see.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

const FROM_ASYNC: &str = r#"(function (h) {
  "use strict";
  var TypeErrorCtor = h.TypeError;
  function isObject(x) { return (typeof x === "object" && x !== null) || typeof x === "function"; }
  async function closeThrow(iter, err) {
    try {
      var ret = h.getMethod(iter, "return");
      if (ret !== undefined) await h.call(ret, iter);
    } catch (e) {}
    throw err;
  }
  return async function (C, asyncItems, mapfn, thisArg) {
    var mapping = false;
    if (mapfn !== undefined) {
      if (!h.isCallable(mapfn)) throw new TypeErrorCtor("Array.fromAsync: the mapper is not a function");
      mapping = true;
    }
    var usingAsync = h.getMethod(asyncItems, h.asyncIterator);
    var usingSync = undefined;
    if (usingAsync === undefined) usingSync = h.getMethod(asyncItems, h.iterator);
    var iter = undefined;
    if (usingAsync !== undefined) {
      iter = h.call(usingAsync, asyncItems);
      if (!isObject(iter)) throw new TypeErrorCtor("Result of the Symbol.asyncIterator method is not an object");
    } else if (usingSync !== undefined) {
      iter = h.asyncFromSync(asyncItems, usingSync);
    }
    if (iter !== undefined) {
      var next = iter.next;
      var A = h.isConstructor(C) ? new C() : h.arrayCreate(0);
      var k = 0;
      while (true) {
        var r = await h.call(next, iter);
        if (!isObject(r)) throw new TypeErrorCtor("Iterator result is not an object");
        if (r.done) {
          A.length = k;
          return A;
        }
        var v = r.value;
        if (mapping) {
          try {
            v = await h.call(mapfn, thisArg, v, k);
          } catch (e) {
            return await closeThrow(iter, e);
          }
        }
        try {
          h.defineData(A, k, v);
        } catch (e) {
          return await closeThrow(iter, e);
        }
        k++;
      }
    }
    var arrayLike = h.toObject(asyncItems);
    var len = h.toLength(arrayLike.length);
    var B = h.isConstructor(C) ? new C(len) : h.arrayCreate(len);
    for (var j = 0; j < len; j++) {
      var kv = await arrayLike[j];
      if (mapping) kv = await h.call(mapfn, thisArg, kv, j);
      h.defineData(B, j, kv);
    }
    B.length = len;
    return B;
  };
})"#;

fn h_get_method(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = arg(args, 0);
    let k = vm.to_property_key(&arg(args, 1))?;
    let m = vm.get_v(&v, &k)?;
    if m.is_nullish() {
        return Ok(Value::Undefined);
    }
    if !vm.is_callable(&m) {
        return vm.type_error("method is not a function");
    }
    Ok(m)
}

fn h_call(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    let rest: Vec<Value> = args.iter().skip(2).cloned().collect();
    vm.call(&f, arg(args, 1), &rest)
}

fn h_is_callable(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.is_callable(&arg(args, 0))))
}

fn h_is_constructor(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.is_constructor(&arg(args, 0))))
}

fn h_async_from_sync(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let obj = arg(args, 0);
    let it = vm.call(&arg(args, 1), obj, &[])?;
    if !matches!(it, Value::Obj(_)) {
        return vm.type_error("Result of the Symbol.iterator method is not an object");
    }
    let next = vm.get_v(&it, &PropKey::from_str("next"))?;
    let p = vm.intr.async_from_sync_proto;
    let o = vm.new_object(p);
    if let Some(x) = vm.obj_mut(o) {
        x.props.insert(PropKey::from_str("%iter"), Prop::data(it, false, false, false));
        x.props.insert(PropKey::from_str("%next"), Prop::data(next, false, false, false));
    }
    Ok(Value::Obj(o))
}

fn h_array_create(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let n = vm.to_number(&arg(args, 0))?;
    if n > 4294967295.0 {
        return vm.throw("RangeError", "Invalid array length");
    }
    let a = vm.new_array(Vec::new());
    if n > 0.0 {
        vm.set(a, PropKey::from_str("length"), Value::Num(n), Value::Obj(a))?;
    }
    Ok(Value::Obj(a))
}

fn h_define_data(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("not an object") };
    let k = vm.to_property_key(&arg(args, 1))?;
    if !vm.create_data(o, k, arg(args, 2))? {
        return vm.type_error("Cannot define property");
    }
    Ok(Value::Undefined)
}

fn h_to_object(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Obj(vm.to_object(&arg(args, 0))?))
}

fn h_to_length(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(vm.to_length(&arg(args, 0))?))
}

/// Array.fromAsync(asyncItems [, mapfn [, thisArg]]): the JavaScript body runs as an async function.
fn array_from_async(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data, .. }) => data.clone(),
        _ => Value::Undefined,
    };
    vm.call(&f, Value::Undefined, &[t, arg(args, 0), arg(args, 1), arg(args, 2)])
}

pub fn setup(vm: &mut Vm) {
    let Ok(factory) = vm.eval_global(FROM_ASYNC, true) else { return };
    let op = vm.intr.object_proto;
    let h = vm.new_object(op);
    let natives: [(&str, u32, NativeFn); 9] = [
        ("getMethod", 2, h_get_method),
        ("call", 2, h_call),
        ("isCallable", 1, h_is_callable),
        ("isConstructor", 1, h_is_constructor),
        ("asyncFromSync", 2, h_async_from_sync),
        ("arrayCreate", 1, h_array_create),
        ("defineData", 3, h_define_data),
        ("toObject", 1, h_to_object),
        ("toLength", 1, h_to_length),
    ];
    for (n, l, f) in natives {
        crate::builtins::method(vm, h, n, l, f);
    }
    let te = vm.intr.errors.iter().find(|(n, _, _)| n == "TypeError").map(|(_, c, _)| *c);
    let ai = vm.wk.async_iterator;
    let it = vm.wk.iterator;
    if let Some(o) = vm.obj_mut(h) {
        o.props.insert(PropKey::from_str("TypeError"), Prop::data(te.map(Value::Obj).unwrap_or(Value::Undefined), false, false, false));
        o.props.insert(PropKey::from_str("asyncIterator"), Prop::data(Value::Sym(ai), false, false, false));
        o.props.insert(PropKey::from_str("iterator"), Prop::data(Value::Sym(it), false, false, false));
    }
    let Ok(impl_fn) = vm.call(&factory, Value::Undefined, &[Value::Obj(h)]) else { return };
    let w = vm.make_native("fromAsync", 1, array_from_async, false);
    if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(w) {
        *data = impl_fn;
    }
    let g = vm.global;
    let ac = vm.get(g, &PropKey::from_str("Array")).ok();
    if let Some(Value::Obj(ac)) = ac {
        if let Some(o) = vm.obj_mut(ac) {
            o.props.insert(PropKey::from_str("fromAsync"), Prop::data(Value::Obj(w), true, false, true));
        }
    }
}
