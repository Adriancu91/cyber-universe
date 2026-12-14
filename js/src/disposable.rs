//! DisposableStack (ECMA-262 27.3 of the explicit resource management clauses): a stack of resources
//! disposed together, on the same DisposeResources as `using` declarations (`Kind::DisposeStack`).

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn this_stack(vm: &mut Vm, t: &Value, name: &str) -> Res<(ObjId, bool, ObjId)> {
    if let Value::Obj(o) = t {
        if let Kind::DisposableStack { disposed, stack } = &vm.obj(*o).kind {
            return Ok((*o, *disposed, *stack));
        }
    }
    let m = alloc::format!("DisposableStack.prototype.{name} called on incompatible receiver");
    vm.type_error(&m)
}

fn pending(vm: &mut Vm, t: &Value, name: &str) -> Res<(ObjId, ObjId)> {
    let (o, disposed, st) = this_stack(vm, t, name)?;
    if disposed {
        return vm.throw("ReferenceError", "DisposableStack already disposed");
    }
    Ok((o, st))
}

fn push(vm: &mut Vm, st: ObjId, v: Value, m: Value) {
    if let Some(Object { kind: Kind::DisposeStack(list), .. }) = vm.obj_mut(st) {
        list.push((v, m));
    }
}

fn new_stack(vm: &mut Vm, proto: Option<ObjId>, list: Vec<(Value, Value)>) -> ObjId {
    let st = vm.alloc(Object::new(None, Kind::DisposeStack(list)));
    vm.alloc(Object::new(proto, Kind::DisposableStack { disposed: false, stack: st }))
}

pub fn construct(vm: &mut Vm, _t: Value, _a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor DisposableStack requires 'new'") };
    let d = vm.intr.disposable_stack_proto;
    let p = vm.proto_from_ctor(nt, d)?;
    Ok(Value::Obj(new_stack(vm, p, Vec::new())))
}

pub fn adopt(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = pending(vm, &t, "adopt")?;
    let value = arg(args, 0);
    let f = arg(args, 1);
    let Value::Obj(fo) = f else { return vm.type_error("onDispose is not a function") };
    if !vm.is_callable(&f) {
        return vm.type_error("onDispose is not a function");
    }
    // The closure of the standard: onDispose(value), with this undefined.
    let p = vm.intr.function_proto;
    let bound = vm.alloc(Object::new(p, Kind::Bound { target: fo, this: Value::Undefined, args: vec![value.clone()] }));
    push(vm, st, Value::Undefined, Value::Obj(bound));
    Ok(value)
}

pub fn defer(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = pending(vm, &t, "defer")?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("onDispose is not a function");
    }
    push(vm, st, Value::Undefined, f);
    Ok(Value::Undefined)
}

pub fn dispose(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, disposed, st) = this_stack(vm, &t, "dispose")?;
    if disposed {
        return Ok(Value::Undefined);
    }
    if let Some(Object { kind: Kind::DisposableStack { disposed, .. }, .. }) = vm.obj_mut(o) {
        *disposed = true;
    }
    vm.dispose_resources(&Value::Obj(st), None)?;
    Ok(Value::Undefined)
}

pub fn disposed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, d, _) = this_stack(vm, &t, "disposed")?;
    Ok(Value::Bool(d))
}

pub fn move_(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, st) = pending(vm, &t, "move")?;
    let list = match vm.obj_mut(st) {
        Some(Object { kind: Kind::DisposeStack(list), .. }) => core::mem::take(list),
        _ => Vec::new(),
    };
    if let Some(Object { kind: Kind::DisposableStack { disposed, .. }, .. }) = vm.obj_mut(o) {
        *disposed = true;
    }
    let p = vm.intr.disposable_stack_proto;
    Ok(Value::Obj(new_stack(vm, p, list)))
}

pub fn use_(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = pending(vm, &t, "use")?;
    let v = arg(args, 0);
    if v.is_nullish() {
        return Ok(v);
    }
    let Value::Obj(o) = v else { return vm.type_error("DisposableStack.prototype.use: value is not an object") };
    let sym = vm.wk.dispose;
    let m = vm.get(o, &PropKey::Sym(sym))?;
    if !vm.is_callable(&m) {
        return vm.type_error("[Symbol.dispose] is not a function");
    }
    push(vm, st, v.clone(), m);
    Ok(v)
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let op = vm.intr.object_proto;
    let p = vm.new_object(op);
    vm.intr.disposable_stack_proto = Some(p);
    let c = vm.make_native("DisposableStack", 0, construct, true);
    if let Some(o) = vm.obj_mut(c) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(p), false, false, false));
    }
    if let Some(o) = vm.obj_mut(p) {
        o.props.insert(PropKey::from_str("constructor"), Prop::data(Value::Obj(c), true, false, true));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("DisposableStack"), Prop::data(Value::Obj(c), true, false, true));
    }
    for (n, l, f) in [("adopt", 2, adopt as NativeFn), ("defer", 1, defer), ("move", 0, move_), ("use", 1, use_)] {
        method(vm, p, n, l, f);
    }
    let d = method(vm, p, "dispose", 0, dispose);
    let g = vm.make_native("get disposed", 0, disposed, false);
    let ds = vm.wk.dispose;
    let tag = vm.wk.to_string_tag;
    if let Some(o) = vm.obj_mut(p) {
        o.props.insert(PropKey::from_str("disposed"), Prop { slot: Slot::Accessor { get: Some(g), set: None }, writable: false, enumerable: false, configurable: true });
        o.props.insert(PropKey::Sym(ds), Prop::data(Value::Obj(d), true, false, true));
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("DisposableStack"), false, false, true));
    }
}
