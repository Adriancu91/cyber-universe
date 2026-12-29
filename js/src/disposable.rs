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
        list.push((v, m, false));
    }
}

fn push_async(vm: &mut Vm, st: ObjId, v: Value, m: Value) {
    if let Some(Object { kind: Kind::DisposeStack(list), .. }) = vm.obj_mut(st) {
        list.push((v, m, true));
    }
}

fn new_stack(vm: &mut Vm, proto: Option<ObjId>, list: Vec<(Value, Value, bool)>) -> ObjId {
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
    let bound = vm.alloc(Object::new(p, Kind::Bound { target: fo, this: Value::Undefined, args: keep_bound_args(vec![value.clone()]) }));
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

// ---------------------------------------------------------------------- AsyncDisposableStack (27.4)

fn native_data(vm: &Vm) -> Value {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data, .. }) => data.clone(),
        _ => Value::Undefined,
    }
}

fn native_with(vm: &mut Vm, name: &str, len: u32, f: NativeFn, data: Value) -> ObjId {
    let n = vm.make_native(name, len, f, false);
    if let Some(Object { kind: Kind::Native { data: d, .. }, .. }) = vm.obj_mut(n) {
        *d = data;
    }
    n
}

fn this_astack(vm: &mut Vm, t: &Value, name: &str) -> Res<(ObjId, bool, ObjId)> {
    if let Value::Obj(o) = t {
        if let Kind::AsyncDisposableStack { disposed, stack } = &vm.obj(*o).kind {
            return Ok((*o, *disposed, *stack));
        }
    }
    let m = alloc::format!("AsyncDisposableStack.prototype.{name} called on incompatible receiver");
    vm.type_error(&m)
}

fn apending(vm: &mut Vm, t: &Value, name: &str) -> Res<(ObjId, ObjId)> {
    let (o, disposed, st) = this_astack(vm, t, name)?;
    if disposed {
        return vm.throw("ReferenceError", "AsyncDisposableStack already disposed");
    }
    Ok((o, st))
}

fn new_astack(vm: &mut Vm, proto: Option<ObjId>, list: Vec<(Value, Value, bool)>) -> ObjId {
    let st = vm.alloc(Object::new(None, Kind::DisposeStack(list)));
    vm.alloc(Object::new(proto, Kind::AsyncDisposableStack { disposed: false, stack: st }))
}

pub fn aconstruct(vm: &mut Vm, _t: Value, _a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor AsyncDisposableStack requires 'new'") };
    let d = vm.intr.async_disposable_stack_proto;
    let p = vm.proto_from_ctor(nt, d)?;
    Ok(Value::Obj(new_astack(vm, p, Vec::new())))
}

pub fn aadopt(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = apending(vm, &t, "adopt")?;
    let value = arg(args, 0);
    let f = arg(args, 1);
    let Value::Obj(fo) = f else { return vm.type_error("onDisposeAsync is not a function") };
    if !vm.is_callable(&f) {
        return vm.type_error("onDisposeAsync is not a function");
    }
    let p = vm.intr.function_proto;
    let bound = vm.alloc(Object::new(p, Kind::Bound { target: fo, this: Value::Undefined, args: keep_bound_args(vec![value.clone()]) }));
    push_async(vm, st, Value::Undefined, Value::Obj(bound));
    Ok(value)
}

pub fn adefer(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = apending(vm, &t, "defer")?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("onDisposeAsync is not a function");
    }
    push_async(vm, st, Value::Undefined, f);
    Ok(Value::Undefined)
}

pub fn adisposed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, d, _) = this_astack(vm, &t, "disposed")?;
    Ok(Value::Bool(d))
}

pub fn amove(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, st) = apending(vm, &t, "move")?;
    let list = match vm.obj_mut(st) {
        Some(Object { kind: Kind::DisposeStack(list), .. }) => core::mem::take(list),
        _ => Vec::new(),
    };
    if let Some(Object { kind: Kind::AsyncDisposableStack { disposed, .. }, .. }) = vm.obj_mut(o) {
        *disposed = true;
    }
    let p = vm.intr.async_disposable_stack_proto;
    Ok(Value::Obj(new_astack(vm, p, list)))
}

/// The wrapper GetDisposeMethod makes around a sync `[Symbol.dispose]` for async disposal: a promise of undefined.
fn sync_dispose_wrapper(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let m = native_data(vm);
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    match vm.call(&m, t, &[]) {
        Ok(_) => crate::promise::fulfill_promise(vm, p, Value::Undefined),
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(Value::Obj(p))
}

/// GetDisposeMethod(V, async-dispose).
pub fn async_dispose_method(vm: &mut Vm, o: ObjId) -> Res<Value> {
    let ad = vm.wk.async_dispose;
    let m = vm.get(o, &PropKey::Sym(ad))?;
    if !m.is_nullish() {
        if !vm.is_callable(&m) {
            return vm.type_error("[Symbol.asyncDispose] is not a function");
        }
        return Ok(m);
    }
    let sd = vm.wk.dispose;
    let m = vm.get(o, &PropKey::Sym(sd))?;
    if m.is_nullish() {
        return Ok(Value::Undefined);
    }
    if !vm.is_callable(&m) {
        return vm.type_error("[Symbol.dispose] is not a function");
    }
    Ok(Value::Obj(native_with(vm, "", 0, sync_dispose_wrapper, m)))
}

pub fn ause(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (_, st) = apending(vm, &t, "use")?;
    let v = arg(args, 0);
    if v.is_nullish() {
        push_async(vm, st, Value::Undefined, Value::Undefined);
        return Ok(v);
    }
    let Value::Obj(o) = v else { return vm.type_error("AsyncDisposableStack.prototype.use: value is not an object") };
    let m = async_dispose_method(vm, o)?;
    if m.is_undefined() {
        return vm.type_error("AsyncDisposableStack.prototype.use: value has no [Symbol.asyncDispose] or [Symbol.dispose] method");
    }
    push_async(vm, st, v.clone(), m);
    Ok(v)
}

pub fn dispose_async(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    let (o, disposed, st) = match &t {
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::AsyncDisposableStack { disposed, stack } => (*o, *disposed, *stack),
            _ => (*o, true, *o),
        },
        _ => (p, true, p),
    };
    if !matches!(&t, Value::Obj(x) if matches!(vm.obj(*x).kind, Kind::AsyncDisposableStack { .. })) {
        let e = vm.make_error("TypeError", "AsyncDisposableStack.prototype.disposeAsync called on incompatible receiver");
        crate::promise::reject_promise(vm, p, e);
        return Ok(Value::Obj(p));
    }
    if disposed {
        crate::promise::fulfill_promise(vm, p, Value::Undefined);
        return Ok(Value::Obj(p));
    }
    if let Some(Object { kind: Kind::AsyncDisposableStack { disposed, .. }, .. }) = vm.obj_mut(o) {
        *disposed = true;
    }
    let state = vm.alloc(Object::new(None, Kind::AsyncDispose { stack: st, completion: None, needs_await: false, has_awaited: false, promise: p }));
    async_dispose_run(vm, state)?;
    Ok(Value::Obj(p))
}

fn state_completion(vm: &mut Vm, state: ObjId, e: Value) {
    let old = match &vm.obj(state).kind {
        Kind::AsyncDispose { completion, .. } => completion.clone(),
        _ => None,
    };
    let c = match old {
        Some(old) => vm.suppressed_error(e, old),
        None => e,
    };
    if let Some(Object { kind: Kind::AsyncDispose { completion, .. }, .. }) = vm.obj_mut(state) {
        *completion = Some(c);
    }
}

fn async_dispose_resumed(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(state) = native_data(vm) {
        async_dispose_run(vm, state)?;
    }
    Ok(Value::Undefined)
}

fn async_dispose_rejected(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(state) = native_data(vm) {
        state_completion(vm, state, arg(args, 0));
        async_dispose_run(vm, state)?;
    }
    Ok(Value::Undefined)
}

/// Await(v), then go on with the disposal (DisposeResources with async-dispose resources, 7.5.6).
fn await_then(vm: &mut Vm, state: ObjId, v: Value) -> Res<bool> {
    let pc = vm.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
    match crate::promise::promise_resolve(vm, &pc, v) {
        Ok(Value::Obj(pr)) => {
            let f = native_with(vm, "", 1, async_dispose_resumed, Value::Obj(state));
            let r = native_with(vm, "", 1, async_dispose_rejected, Value::Obj(state));
            crate::promise::perform_then(vm, pr, crate::promise::Handler::Js(Value::Obj(f)), crate::promise::Handler::Js(Value::Obj(r)), None);
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            state_completion(vm, state, e);
            Ok(false)
        }
    }
}

/// Runs the disposal until the next await or the end (then settles the promise).
fn async_dispose_run(vm: &mut Vm, state: ObjId) -> Res<()> {
    let (stack, promise) = match &vm.obj(state).kind {
        Kind::AsyncDispose { stack, promise, .. } => (*stack, *promise),
        _ => return Ok(()),
    };
    loop {
        vm.charge()?;
        let next = match vm.obj_mut(stack) {
            Some(Object { kind: Kind::DisposeStack(list), .. }) => list.pop(),
            _ => None,
        };
        let Some((value, method, _)) = next else { break };
        if method.is_undefined() {
            if let Some(Object { kind: Kind::AsyncDispose { needs_await, .. }, .. }) = vm.obj_mut(state) {
                *needs_await = true;
            }
            continue;
        }
        match vm.call(&method, value, &[]) {
            Ok(r) => {
                if let Some(Object { kind: Kind::AsyncDispose { has_awaited, .. }, .. }) = vm.obj_mut(state) {
                    *has_awaited = true;
                }
                if await_then(vm, state, r)? {
                    return Ok(());
                }
            }
            Err(e) => {
                if vm.fatal.is_some() {
                    return Err(e);
                }
                state_completion(vm, state, e);
            }
        }
    }
    let (needs, has) = match &vm.obj(state).kind {
        Kind::AsyncDispose { needs_await, has_awaited, .. } => (*needs_await, *has_awaited),
        _ => (false, true),
    };
    if needs && !has {
        if let Some(Object { kind: Kind::AsyncDispose { has_awaited, .. }, .. }) = vm.obj_mut(state) {
            *has_awaited = true;
        }
        if await_then(vm, state, Value::Undefined)? {
            return Ok(());
        }
    }
    let c = match &vm.obj(state).kind {
        Kind::AsyncDispose { completion, .. } => completion.clone(),
        _ => None,
    };
    match c {
        Some(e) => crate::promise::reject_promise(vm, promise, e),
        None => crate::promise::fulfill_promise(vm, promise, Value::Undefined),
    }
    Ok(())
}

pub fn setup_async(vm: &mut Vm) {
    use crate::builtins::method;
    let op = vm.intr.object_proto;
    let p = vm.new_object(op);
    vm.intr.async_disposable_stack_proto = Some(p);
    let c = vm.make_native("AsyncDisposableStack", 0, aconstruct, true);
    if let Some(o) = vm.obj_mut(c) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(p), false, false, false));
    }
    if let Some(o) = vm.obj_mut(p) {
        o.props.insert(PropKey::from_str("constructor"), Prop::data(Value::Obj(c), true, false, true));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("AsyncDisposableStack"), Prop::data(Value::Obj(c), true, false, true));
    }
    for (n, l, f) in [("adopt", 2, aadopt as NativeFn), ("defer", 1, adefer), ("move", 0, amove), ("use", 1, ause)] {
        method(vm, p, n, l, f);
    }
    let d = method(vm, p, "disposeAsync", 0, dispose_async);
    let g = vm.make_native("get disposed", 0, adisposed, false);
    let ds = vm.wk.async_dispose;
    let tag = vm.wk.to_string_tag;
    if let Some(o) = vm.obj_mut(p) {
        o.props.insert(PropKey::from_str("disposed"), Prop { slot: Slot::Accessor { get: Some(g), set: None }, writable: false, enumerable: false, configurable: true });
        o.props.insert(PropKey::Sym(ds), Prop::data(Value::Obj(d), true, false, true));
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("AsyncDisposableStack"), false, false, true));
    }
}

// ---------------------------------------------------------------------- `await using` scopes (DisposeResources, async)

const K_COMPLETION: &str = "%completion";
const K_NEEDS: &str = "%needsAwait";
const K_HAS: &str = "%hasAwaited";

fn flag(vm: &Vm, st: ObjId, k: &str) -> bool {
    vm.obj(st).props.get(&PropKey::from_str(k)).is_some_and(|p| matches!(p.slot, Slot::Data(Value::Bool(true))))
}

fn set_flag(vm: &mut Vm, st: ObjId, k: &str, v: Value) {
    if let Some(o) = vm.obj_mut(st) {
        o.props.insert(PropKey::from_str(k), Prop::data(v, true, false, true));
    }
}

/// One step of the asynchronous DisposeResources of an `await using` scope. Pushes the value to await and
/// returns false, or returns true when every resource is disposed (and no await is left to do).
pub fn async_step(vm: &mut Vm, st: Option<ObjId>) -> Res<bool> {
    let Some(st) = st else { return Ok(true) };
    loop {
        vm.charge()?;
        let next = match vm.obj_mut(st) {
            Some(Object { kind: Kind::DisposeStack(list), .. }) => list.pop(),
            _ => None,
        };
        let Some((value, method, is_async)) = next else { break };
        if !is_async && flag(vm, st, K_NEEDS) && !flag(vm, st, K_HAS) {
            // A sync resource after `await using x = null`: await once before disposing it.
            if let Some(Object { kind: Kind::DisposeStack(list), .. }) = vm.obj_mut(st) {
                list.push((value, method, is_async));
            }
            set_flag(vm, st, K_NEEDS, Value::Bool(false));
            vm.push_value(Value::Undefined);
            return Ok(false);
        }
        if method.is_undefined() {
            set_flag(vm, st, K_NEEDS, Value::Bool(true));
            continue;
        }
        match vm.call(&method, value, &[]) {
            Ok(r) => {
                if is_async {
                    set_flag(vm, st, K_HAS, Value::Bool(true));
                    vm.push_value(r);
                    return Ok(false);
                }
            }
            Err(e) => {
                if vm.fatal.is_some() {
                    return Err(e);
                }
                async_error(vm, Some(st), e);
            }
        }
    }
    if flag(vm, st, K_NEEDS) && !flag(vm, st, K_HAS) {
        set_flag(vm, st, K_HAS, Value::Bool(true));
        vm.push_value(Value::Undefined);
        return Ok(false);
    }
    Ok(true)
}

/// An error from a dispose method (or a rejected await) joins the completion of the scope.
pub fn async_error(vm: &mut Vm, st: Option<ObjId>, e: Value) {
    let Some(st) = st else { return };
    let k = PropKey::from_str(K_COMPLETION);
    let old = vm.obj(st).props.get(&k).and_then(|p| match &p.slot {
        Slot::Data(v) => Some(v.clone()),
        _ => None,
    });
    let c = match old {
        Some(old) => vm.suppressed_error(e, old),
        None => e,
    };
    set_flag(vm, st, K_COMPLETION, c);
}

/// The completion of the scope after disposal: the error to throw, if any.
pub fn async_end(vm: &mut Vm, st: Option<ObjId>) -> Option<Value> {
    let st = st?;
    let k = PropKey::from_str(K_COMPLETION);
    let c = vm.obj(st).props.get(&k).and_then(|p| match &p.slot {
        Slot::Data(v) => Some(v.clone()),
        _ => None,
    });
    if let Some(o) = vm.obj_mut(st) {
        o.props.remove(&k);
        o.props.remove(&PropKey::from_str(K_NEEDS));
        o.props.remove(&PropKey::from_str(K_HAS));
    }
    c
}
