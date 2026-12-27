//! Promises and the job queue (ECMA-262 27.2, 9.5): promise states and reactions, the resolving functions,
//! NewPromiseCapability, the `Promise` constructor and its methods, and the jobs the host runs afterwards.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::vec::Vec;

/// A PromiseCapability Record.
#[derive(Clone)]
pub struct Capability {
    pub promise: Value,
    pub resolve: Value,
    pub reject: Value,
}

/// What a reaction runs: a JavaScript handler (or undefined = pass through), or the resumption of a
/// suspended `async` function (Await).
#[derive(Clone)]
pub enum Handler {
    Js(Value),
    Await(ObjId),
    /// AsyncGeneratorAwaitReturn of an async generator.
    AgReturn(ObjId),
}

/// A PromiseReaction Record.
#[derive(Clone)]
pub struct Reaction {
    pub cap: Option<Capability>,
    pub reject: bool,
    pub handler: Handler,
}

/// A queued job (HostEnqueuePromiseJob).
pub enum Job {
    Reaction(Reaction, Value),
    Thenable { promise: ObjId, thenable: Value, then: Value },
    /// Something that a FinalizationRegistry watched is gone.
    Cleanup { cleanup: Value, held: Value },
}

pub struct PromiseState {
    /// 0 pending, 1 fulfilled, 2 rejected.
    pub state: u8,
    pub value: Value,
    pub fulfill: Vec<Reaction>,
    pub reject: Vec<Reaction>,
    pub handled: bool,
}

impl Capability {
    fn trace(&self, out: &mut Vec<Value>) {
        out.push(self.promise.clone());
        out.push(self.resolve.clone());
        out.push(self.reject.clone());
    }
}

impl Reaction {
    fn trace(&self, out: &mut Vec<Value>) {
        if let Some(c) = &self.cap {
            c.trace(out);
        }
        match &self.handler {
            Handler::Js(v) => out.push(v.clone()),
            Handler::Await(o) | Handler::AgReturn(o) => out.push(Value::Obj(*o)),
        }
    }
}

impl Job {
    pub fn trace(&self, out: &mut Vec<Value>) {
        match self {
            Job::Reaction(r, v) => {
                r.trace(out);
                out.push(v.clone());
            }
            Job::Thenable { promise, thenable, then } => {
                out.push(Value::Obj(*promise));
                out.push(thenable.clone());
                out.push(then.clone());
            }
            Job::Cleanup { cleanup, held } => {
                out.push(cleanup.clone());
                out.push(held.clone());
            }
        }
    }
}

impl PromiseState {
    pub fn trace(&self, out: &mut Vec<Value>) {
        out.push(self.value.clone());
        for r in self.fulfill.iter().chain(self.reject.iter()) {
            r.trace(out);
        }
    }
}

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn state_mut(vm: &mut Vm, p: ObjId) -> Option<&mut PromiseState> {
    match vm.obj_mut(p) {
        Some(Object { kind: Kind::Promise(s), .. }) => Some(s),
        _ => None,
    }
}

/// IsPromise.
pub fn is_promise(vm: &Vm, v: &Value) -> Option<ObjId> {
    match v {
        Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::Promise(_)) => Some(*o),
        _ => None,
    }
}

pub fn new_promise(vm: &mut Vm, proto: Option<ObjId>) -> ObjId {
    let st = PromiseState { state: 0, value: Value::Undefined, fulfill: Vec::new(), reject: Vec::new(), handled: false };
    vm.alloc(Object::new(proto, Kind::Promise(alloc::boxed::Box::new(st))))
}

// Internal records: objects never given to scripts, with plain data properties.
fn record(vm: &mut Vm) -> ObjId {
    vm.new_object(None)
}

fn rec_get(vm: &Vm, r: ObjId, k: &'static str) -> Value {
    match vm.obj(r).props.get(&vm.key(k)).map(|p| &p.slot) {
        Some(Slot::Data(v)) => v.clone(),
        _ => Value::Undefined,
    }
}

fn rec_set(vm: &mut Vm, r: ObjId, k: &str, v: Value) {
    let k = vm.atom_key(k);
    if let Some(o) = vm.obj_mut(r) {
        o.props.insert(k, Prop::data(v, true, true, true));
    }
}

/// The data of the native function being run.
fn native_data(vm: &Vm) -> Value {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data, .. }) => data.clone(),
        _ => Value::Undefined,
    }
}

fn data_record(vm: &Vm) -> Option<ObjId> {
    match native_data(vm) {
        Value::Obj(o) => Some(o),
        _ => None,
    }
}

fn native_with(vm: &mut Vm, len: u32, f: NativeFn, data: Value) -> Value {
    let o = vm.make_native("", len, f, false);
    if let Some(Object { kind: Kind::Native { data: d, .. }, .. }) = vm.obj_mut(o) {
        *d = data;
    }
    Value::Obj(o)
}

/// Whether an error may be caught (not a fatal stop of the engine).
fn catchable(vm: &Vm) -> bool {
    vm.fatal.is_none()
}

/// CreateResolvingFunctions(promise).
pub fn create_resolving_functions(vm: &mut Vm, p: ObjId) -> (Value, Value) {
    let r = record(vm);
    rec_set(vm, r, "p", Value::Obj(p));
    rec_set(vm, r, "done", Value::Bool(false));
    let res = native_with(vm, 1, resolve_fn, Value::Obj(r));
    let rej = native_with(vm, 1, reject_fn, Value::Obj(r));
    (res, rej)
}

fn resolve_fn(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(r) = data_record(vm) else { return Ok(Value::Undefined) };
    if matches!(rec_get(vm, r, "done"), Value::Bool(true)) {
        return Ok(Value::Undefined);
    }
    rec_set(vm, r, "done", Value::Bool(true));
    if let Value::Obj(p) = rec_get(vm, r, "p") {
        resolve_promise(vm, p, arg(args, 0))?;
    }
    Ok(Value::Undefined)
}

fn reject_fn(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(r) = data_record(vm) else { return Ok(Value::Undefined) };
    if matches!(rec_get(vm, r, "done"), Value::Bool(true)) {
        return Ok(Value::Undefined);
    }
    rec_set(vm, r, "done", Value::Bool(true));
    if let Value::Obj(p) = rec_get(vm, r, "p") {
        reject_promise(vm, p, arg(args, 0));
    }
    Ok(Value::Undefined)
}

/// Promise Resolve Functions, steps 7-16.
pub fn resolve_promise(vm: &mut Vm, p: ObjId, resolution: Value) -> Res<()> {
    let Value::Obj(ro) = resolution else {
        fulfill_promise(vm, p, resolution);
        return Ok(());
    };
    if ro == p {
        let e = vm.make_error("TypeError", "Chaining cycle detected for promise");
        reject_promise(vm, p, e);
        return Ok(());
    }
    let then = match vm.get(ro, &vm.key("then")) {
        Ok(t) => t,
        Err(e) => {
            if !catchable(vm) {
                return Err(e);
            }
            reject_promise(vm, p, e);
            return Ok(());
        }
    };
    if !vm.is_callable(&then) {
        fulfill_promise(vm, p, resolution);
        return Ok(());
    }
    vm.jobs.push_back(Job::Thenable { promise: p, thenable: resolution, then });
    Ok(())
}

fn settle(vm: &mut Vm, p: ObjId, v: Value, state: u8) {
    let Some(st) = state_mut(vm, p) else { return };
    if st.state != 0 {
        return;
    }
    let fulfill = core::mem::take(&mut st.fulfill);
    let reject = core::mem::take(&mut st.reject);
    st.state = state;
    st.value = v.clone();
    // HostPromiseRejectionTracker: a rejection that nobody waits for (yet).
    let alone = state == 2 && !st.handled;
    let list = if state == 1 { fulfill } else { reject };
    for r in list {
        vm.jobs.push_back(Job::Reaction(r, v.clone()));
    }
    if alone && vm.tracks_rejections && vm.rejected.len() < 10_000 {
        let (realm, name) = (vm.cur_realm, vm.running_name());
        vm.rejected.push((p, realm, name));
    }
}

pub fn fulfill_promise(vm: &mut Vm, p: ObjId, v: Value) {
    settle(vm, p, v, 1);
}

pub fn reject_promise(vm: &mut Vm, p: ObjId, v: Value) {
    settle(vm, p, v, 2);
}

/// PerformPromiseThen.
pub fn perform_then(vm: &mut Vm, p: ObjId, on_f: Handler, on_r: Handler, cap: Option<Capability>) {
    let fix = |vm: &Vm, h: Handler| match h {
        Handler::Js(v) if !vm.is_callable(&v) => Handler::Js(Value::Undefined),
        other => other,
    };
    let on_f = fix(vm, on_f);
    let on_r = fix(vm, on_r);
    let fr = Reaction { cap: cap.clone(), reject: false, handler: on_f };
    let rr = Reaction { cap, reject: true, handler: on_r };
    let Some(st) = state_mut(vm, p) else { return };
    let late = st.state == 2 && !st.handled;
    st.handled = true;
    if late && vm.tracks_rejections {
        match vm.rejected.iter().position(|r| r.0 == p) {
            Some(i) => {
                vm.rejected.remove(i);
            }
            None => vm.handled_late.push((p, vm.cur_realm)),
        }
    }
    let Some(st) = state_mut(vm, p) else { return };
    match st.state {
        0 => {
            st.fulfill.push(fr);
            st.reject.push(rr);
        }
        1 => {
            let v = st.value.clone();
            vm.jobs.push_back(Job::Reaction(fr, v));
        }
        _ => {
            let v = st.value.clone();
            vm.jobs.push_back(Job::Reaction(rr, v));
        }
    }
}

fn cap_executor(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(r) = data_record(vm) else { return Ok(Value::Undefined) };
    if !rec_get(vm, r, "resolve").is_undefined() || !rec_get(vm, r, "reject").is_undefined() {
        return vm.type_error("Promise executor has already been invoked");
    }
    rec_set(vm, r, "resolve", arg(args, 0));
    rec_set(vm, r, "reject", arg(args, 1));
    Ok(Value::Undefined)
}

/// NewPromiseCapability(C).
pub fn new_capability(vm: &mut Vm, c: &Value) -> Res<Capability> {
    if !vm.is_constructor(c) {
        return vm.type_error("Promise capability constructor is not a constructor");
    }
    let r = record(vm);
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(r));
    let exec = native_with(vm, 2, cap_executor, Value::Obj(r));
    let promise = vm.construct(c, &[exec], None);
    vm.roots.truncate(base);
    let promise = promise?;
    let resolve = rec_get(vm, r, "resolve");
    let reject = rec_get(vm, r, "reject");
    if !vm.is_callable(&resolve) || !vm.is_callable(&reject) {
        return vm.type_error("Promise resolve or reject function is not callable");
    }
    Ok(Capability { promise, resolve, reject })
}

/// PromiseResolve(C, x).
pub fn promise_resolve(vm: &mut Vm, c: &Value, x: Value) -> Res<Value> {
    if let Some(xo) = is_promise(vm, &x) {
        let xc = vm.get(xo, &vm.key("constructor"))?;
        if vm.same_value(&xc, c) {
            return Ok(x);
        }
    }
    let cap = new_capability(vm, c)?;
    vm.call(&cap.resolve, Value::Undefined, &[x])?;
    Ok(cap.promise)
}

/// Runs one job.
pub fn run_job(vm: &mut Vm, job: Job) -> Res<()> {
    let base = vm.roots.len();
    job.trace(&mut vm.roots);
    let r = run_job_inner(vm, job);
    vm.roots.truncate(base);
    r
}

fn run_job_inner(vm: &mut Vm, job: Job) -> Res<()> {
    match job {
        // (Nobody is there for what it throws.)
        Job::Cleanup { cleanup, held } => match vm.call(&cleanup, Value::Undefined, &[held]) {
            Err(e) if vm.fatal.is_some() => Err(e),
            _ => Ok(()),
        },
        Job::Reaction(r, argument) => match r.handler {
            Handler::Await(a) => vm.async_resume(a, argument, if r.reject { 1 } else { 0 }),
            Handler::AgReturn(g) => {
                vm.ag_complete_step(g, if r.reject { 1 } else { 0 }, argument, true)?;
                vm.ag_drain_queue(g)
            }
            Handler::Js(h) => {
                let res = if h.is_undefined() {
                    if r.reject { Err(argument) } else { Ok(argument) }
                } else {
                    vm.call(&h, Value::Undefined, &[argument])
                };
                if !catchable(vm) {
                    return res.map(|_| ());
                }
                let Some(cap) = r.cap else { return Ok(()) };
                match res {
                    Ok(v) => vm.call(&cap.resolve, Value::Undefined, &[v])?,
                    Err(e) => vm.call(&cap.reject, Value::Undefined, &[e])?,
                };
                Ok(())
            }
        },
        Job::Thenable { promise, thenable, then } => {
            let (res, rej) = create_resolving_functions(vm, promise);
            if let Err(e) = vm.call(&then, thenable, &[res, rej.clone()]) {
                if !catchable(vm) {
                    return Err(e);
                }
                vm.call(&rej, Value::Undefined, &[e])?;
            }
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------- the Promise constructor

fn promise_ctor_value(vm: &Vm) -> Value {
    vm.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined)
}

pub fn promise_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Promise constructor cannot be invoked without 'new'") };
    let executor = arg(args, 0);
    if !vm.is_callable(&executor) {
        let m = alloc::format!("Promise resolver {} is not a function", vm.shown(&executor));
        return vm.type_error(&m);
    }
    let default = vm.intr.promise_proto;
    let proto = vm.proto_from_ctor(nt, default)?;
    let p = new_promise(vm, proto);
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(p));
    let (res, rej) = create_resolving_functions(vm, p);
    let r = vm.call(&executor, Value::Undefined, &[res, rej.clone()]);
    let out = match r {
        Ok(_) => Ok(Value::Obj(p)),
        Err(e) if catchable(vm) => vm.call(&rej, Value::Undefined, &[e]).map(|_| Value::Obj(p)),
        Err(e) => Err(e),
    };
    vm.roots.truncate(base);
    out
}

pub(crate) fn species_constructor(vm: &mut Vm, o: ObjId, default: Value) -> Res<Value> {
    let c = vm.get(o, &vm.key("constructor"))?;
    if c.is_undefined() {
        return Ok(default);
    }
    let Value::Obj(co) = c else { return vm.type_error("object.constructor is not an object") };
    let sp = vm.wk.species;
    let s = vm.get(co, &PropKey::Sym(sp))?;
    if s.is_nullish() {
        return Ok(default);
    }
    if vm.is_constructor(&s) {
        return Ok(s);
    }
    vm.type_error("object.constructor[Symbol.species] is not a constructor")
}

fn invoke(vm: &mut Vm, v: &Value, name: &str, args: &[Value]) -> Res<Value> {
    let f = vm.get_v(v, &PropKey::from_str(name))?;
    vm.call(&f, v.clone(), args)
}

pub fn promise_then(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(p) = is_promise(vm, &t) else { return vm.type_error("Promise.prototype.then called on incompatible receiver") };
    let d = promise_ctor_value(vm);
    let c = species_constructor(vm, p, d)?;
    let cap = new_capability(vm, &c)?;
    let promise = cap.promise.clone();
    perform_then(vm, p, Handler::Js(arg(args, 0)), Handler::Js(arg(args, 1)), Some(cap));
    Ok(promise)
}

pub fn promise_catch(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    invoke(vm, &t, "then", &[Value::Undefined, arg(args, 0)])
}

pub fn promise_finally(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(p) = t else { return vm.type_error("Promise.prototype.finally called on a non-object") };
    let d = promise_ctor_value(vm);
    let c = species_constructor(vm, p, d)?;
    let on_finally = arg(args, 0);
    let (tf, cf) = if !vm.is_callable(&on_finally) {
        (on_finally.clone(), on_finally)
    } else {
        let r = record(vm);
        rec_set(vm, r, "c", c);
        rec_set(vm, r, "f", on_finally);
        (native_with(vm, 1, then_finally, Value::Obj(r)), native_with(vm, 1, catch_finally, Value::Obj(r)))
    };
    invoke(vm, &t, "then", &[tf, cf])
}

fn finally_common(vm: &mut Vm, v: Value, thrower: bool) -> Res<Value> {
    let Some(r) = data_record(vm) else { return Ok(Value::Undefined) };
    let f = rec_get(vm, r, "f");
    let c = rec_get(vm, r, "c");
    let result = vm.call(&f, Value::Undefined, &[])?;
    let p = promise_resolve(vm, &c, result)?;
    let thunk = native_with(vm, 0, if thrower { throw_data } else { return_data }, v);
    invoke(vm, &p, "then", &[thunk])
}

fn then_finally(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    finally_common(vm, arg(args, 0), false)
}

fn catch_finally(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    finally_common(vm, arg(args, 0), true)
}

fn return_data(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(native_data(vm))
}

fn throw_data(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Err(native_data(vm))
}

pub fn promise_resolve_static(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !matches!(t, Value::Obj(_)) {
        return vm.type_error("Promise.resolve called on non-object");
    }
    promise_resolve(vm, &t, arg(args, 0))
}

pub fn promise_reject_static(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let cap = new_capability(vm, &t)?;
    vm.call(&cap.reject, Value::Undefined, &[arg(args, 0)])?;
    Ok(cap.promise)
}

pub fn promise_with_resolvers(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let cap = new_capability(vm, &t)?;
    let o = vm.plain_object();
    vm.create_data(o, vm.key("promise"), cap.promise)?;
    vm.create_data(o, vm.key("resolve"), cap.resolve)?;
    vm.create_data(o, vm.key("reject"), cap.reject)?;
    Ok(Value::Obj(o))
}

pub fn promise_try(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !matches!(t, Value::Obj(_)) {
        return vm.type_error("Promise.try called on non-object");
    }
    // A returned promise of the same constructor is not wrapped (PromiseResolve).
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match vm.call(&arg(args, 0), Value::Undefined, rest) {
        Ok(v) => promise_resolve(vm, &t, v),
        Err(e) if catchable(vm) => {
            let cap = new_capability(vm, &t)?;
            vm.call(&cap.reject, Value::Undefined, &[e])?;
            Ok(cap.promise)
        }
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------- combinators (27.2.4.1-5)

#[derive(Clone, Copy, PartialEq)]
enum Comb {
    All,
    AllSettled,
    Any,
    Race,
}

pub fn promise_all(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    combinator(vm, t, arg(args, 0), Comb::All)
}

pub fn promise_all_settled(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    combinator(vm, t, arg(args, 0), Comb::AllSettled)
}

pub fn promise_all_keyed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    keyed(vm, t, arg(args, 0), Comb::All)
}

pub fn promise_all_settled_keyed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    keyed(vm, t, arg(args, 0), Comb::AllSettled)
}

/// Promise.allKeyed / Promise.allSettledKeyed (await-dictionary proposal): PerformPromiseAllKeyed.
fn keyed(vm: &mut Vm, c: Value, promises: Value, which: Comb) -> Res<Value> {
    let cap = new_capability(vm, &c)?;
    let base = vm.roots.len();
    cap.trace(&mut vm.roots);
    let r = (|| -> Res<Value> {
        let resolve_fn = vm.get_v(&c, &vm.key("resolve"))?;
        if !vm.is_callable(&resolve_fn) {
            return vm.type_error("Promise resolve is not a function");
        }
        let Value::Obj(po) = promises else { return vm.type_error("Promise.allKeyed requires an object") };
        let keys = vm.own_keys(po)?;
        let values = Value::Obj(vm.new_array(Vec::new()));
        let key_list = vm.new_array(Vec::new());
        let shared = record(vm);
        rec_set(vm, shared, "n", Value::Num(1.0));
        rec_set(vm, shared, "values", values.clone());
        rec_set(vm, shared, "keys", Value::Obj(key_list));
        rec_set(vm, shared, "resolve", cap.resolve.clone());
        vm.roots.push(Value::Obj(shared));
        let mut index = 0u32;
        for key in keys {
            vm.charge()?;
            let Some(d) = vm.get_own_prop(po, &key)? else { continue };
            if d.enumerable != Some(true) {
                continue;
            }
            let v = vm.get(po, &key)?;
            if let Value::Obj(a) = values {
                vm.create_data(a, PropKey::from_str(&alloc::format!("{index}")), Value::Undefined)?;
            }
            vm.create_data(key_list, PropKey::from_str(&alloc::format!("{index}")), key.to_value())?;
            let np = vm.call(&resolve_fn, c.clone(), &[v])?;
            let called = record(vm);
            rec_set(vm, called, "called", Value::Bool(false));
            let mk = |vm: &mut Vm, status: u8| {
                let e = record(vm);
                rec_set(vm, e, "shared", Value::Obj(shared));
                rec_set(vm, e, "called", Value::Obj(called));
                rec_set(vm, e, "index", Value::Num(index as f64));
                rec_set(vm, e, "status", Value::Num(status as f64));
                native_with(vm, 1, element_fn, Value::Obj(e))
            };
            let (on_f, on_r) = match which {
                Comb::AllSettled => (mk(vm, 1), mk(vm, 2)),
                _ => (mk(vm, 0), cap.reject.clone()),
            };
            let n = match rec_get(vm, shared, "n") {
                Value::Num(n) => n,
                _ => 0.0,
            };
            rec_set(vm, shared, "n", Value::Num(n + 1.0));
            invoke(vm, &np, "then", &[on_f, on_r])?;
            index += 1;
        }
        finish_one(vm, shared, which)?;
        Ok(cap.promise.clone())
    })();
    vm.roots.truncate(base);
    match r {
        Ok(v) => Ok(v),
        Err(e) if catchable(vm) => {
            vm.call(&cap.reject, Value::Undefined, &[e])?;
            Ok(cap.promise)
        }
        Err(e) => Err(e),
    }
}

pub fn promise_any(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    combinator(vm, t, arg(args, 0), Comb::Any)
}

pub fn promise_race(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    combinator(vm, t, arg(args, 0), Comb::Race)
}

fn combinator(vm: &mut Vm, c: Value, iterable: Value, which: Comb) -> Res<Value> {
    let cap = new_capability(vm, &c)?;
    let base = vm.roots.len();
    cap.trace(&mut vm.roots);
    let r = combinator_inner(vm, &c, iterable, which, &cap);
    vm.roots.truncate(base);
    match r {
        Ok(v) => Ok(v),
        Err(e) if catchable(vm) => {
            vm.call(&cap.reject, Value::Undefined, &[e])?;
            Ok(cap.promise)
        }
        Err(e) => Err(e),
    }
}

fn combinator_inner(vm: &mut Vm, c: &Value, iterable: Value, which: Comb, cap: &Capability) -> Res<Value> {
    let resolve_fn = vm.get_v(c, &vm.key("resolve"))?;
    if !vm.is_callable(&resolve_fn) {
        return vm.type_error("Promise resolve is not a function");
    }
    let (iter, next) = vm.get_iterator(&iterable)?;
    let base = vm.roots.len();
    vm.roots.push(iter.clone());
    vm.roots.push(next.clone());
    let mut done = false;
    let r = perform(vm, c, &resolve_fn, &iter, &next, which, cap, &mut done);
    vm.roots.truncate(base);
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            if !done && catchable(vm) {
                let _ = vm.iter_close(&iter);
                if !catchable(vm) {
                    return Err(Value::Empty);
                }
            }
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn perform(vm: &mut Vm, c: &Value, resolve_fn: &Value, iter: &Value, next: &Value, which: Comb, cap: &Capability, done: &mut bool) -> Res<Value> {
    let values = Value::Obj(vm.new_array(Vec::new()));
    let shared = record(vm);
    rec_set(vm, shared, "n", Value::Num(1.0));
    rec_set(vm, shared, "values", values.clone());
    rec_set(vm, shared, "resolve", if which == Comb::Any { cap.reject.clone() } else { cap.resolve.clone() });
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(shared));
    let mut index = 0u32;
    let out = loop {
        *done = true;
        let item = match vm.iter_step(iter, next) {
            Ok(v) => v,
            Err(e) => break Err(e),
        };
        *done = false;
        let Some(v) = item else {
            *done = true;
            if which == Comb::Race {
                break Ok(cap.promise.clone());
            }
            if let Err(e) = finish_one(vm, shared, which) {
                break Err(e);
            }
            break Ok(cap.promise.clone());
        };
        let r: Res<()> = (|| {
            if which != Comb::Race {
                if let Value::Obj(a) = values {
                    vm.create_data(a, PropKey::from_str(&alloc::format!("{index}")), Value::Undefined)?;
                }
            }
            let np = vm.call(resolve_fn, c.clone(), &[v])?;
            let (on_f, on_r) = match which {
                Comb::Race => (cap.resolve.clone(), cap.reject.clone()),
                _ => {
                    let called = record(vm);
                    rec_set(vm, called, "called", Value::Bool(false));
                    let mk = |vm: &mut Vm, status: u8| {
                        let e = record(vm);
                        rec_set(vm, e, "shared", Value::Obj(shared));
                        rec_set(vm, e, "called", Value::Obj(called));
                        rec_set(vm, e, "index", Value::Num(index as f64));
                        rec_set(vm, e, "status", Value::Num(status as f64));
                        native_with(vm, 1, element_fn, Value::Obj(e))
                    };
                    match which {
                        Comb::All => (mk(vm, 0), cap.reject.clone()),
                        Comb::AllSettled => (mk(vm, 1), mk(vm, 2)),
                        _ => (cap.resolve.clone(), mk(vm, 3)),
                    }
                }
            };
            if which != Comb::Race {
                let n = match rec_get(vm, shared, "n") {
                    Value::Num(n) => n,
                    _ => 0.0,
                };
                rec_set(vm, shared, "n", Value::Num(n + 1.0));
            }
            invoke(vm, &np, "then", &[on_f, on_r])?;
            Ok(())
        })();
        if let Err(e) = r {
            break Err(e);
        }
        index += 1;
    };
    vm.roots.truncate(base);
    out
}

/// One fewer pending element; when none is left, resolve (or reject with an AggregateError for `any`).
fn finish_one(vm: &mut Vm, shared: ObjId, which: Comb) -> Res<()> {
    let n = match rec_get(vm, shared, "n") {
        Value::Num(n) => n - 1.0,
        _ => 0.0,
    };
    rec_set(vm, shared, "n", Value::Num(n));
    if n != 0.0 {
        return Ok(());
    }
    let values = rec_get(vm, shared, "values");
    let f = rec_get(vm, shared, "resolve");
    // Promise.allKeyed / allSettledKeyed: CreateKeyedPromiseCombinatorResultObject.
    if let (Value::Obj(keys), Value::Obj(vals)) = (rec_get(vm, shared, "keys"), &values) {
        let vals = *vals;
        let o = vm.new_object(None);
        let n = vm.array_len(keys);
        let mut i = 0.0;
        while i < n {
            let ik = PropKey::from_str(&crate::value::number_to_string(i));
            let k = vm.get(keys, &ik)?;
            let v = vm.get(vals, &ik)?;
            let k = vm.to_property_key(&k)?;
            vm.create_data(o, k, v)?;
            i += 1.0;
        }
        vm.call(&f, Value::Undefined, &[Value::Obj(o)])?;
        return Ok(());
    }
    let v = if which == Comb::Any {
        let e = vm.make_error("AggregateError", "All promises were rejected");
        if let (Value::Obj(eo), Value::Obj(_)) = (&e, &values) {
            vm.define_or_throw(*eo, vm.key("errors"), Desc::data(values, true, false, true))?;
        }
        e
    } else {
        values
    };
    vm.call(&f, Value::Undefined, &[v])?;
    Ok(())
}

/// Promise.all / allSettled / any element functions (status 0 all, 1 fulfilled, 2 rejected, 3 any).
fn element_fn(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(e) = data_record(vm) else { return Ok(Value::Undefined) };
    let Value::Obj(called) = rec_get(vm, e, "called") else { return Ok(Value::Undefined) };
    if matches!(rec_get(vm, called, "called"), Value::Bool(true)) {
        return Ok(Value::Undefined);
    }
    rec_set(vm, called, "called", Value::Bool(true));
    let Value::Obj(shared) = rec_get(vm, e, "shared") else { return Ok(Value::Undefined) };
    let index = match rec_get(vm, e, "index") {
        Value::Num(n) => n as u32,
        _ => 0,
    };
    let status = match rec_get(vm, e, "status") {
        Value::Num(n) => n as u8,
        _ => 0,
    };
    let x = arg(args, 0);
    let v = match status {
        1 | 2 => {
            let o = vm.plain_object();
            let st = if status == 1 { "fulfilled" } else { "rejected" };
            vm.create_data(o, vm.key("status"), Value::str(st))?;
            vm.create_data(o, PropKey::from_str(if status == 1 { "value" } else { "reason" }), x)?;
            Value::Obj(o)
        }
        _ => x,
    };
    if let Value::Obj(a) = rec_get(vm, shared, "values") {
        vm.create_data(a, PropKey::from_str(&alloc::format!("{index}")), v)?;
    }
    let which = if status == 3 { Comb::Any } else { Comb::All };
    finish_one(vm, shared, which)?;
    Ok(Value::Undefined)
}

// ---------------------------------------------------------------------- %AsyncFromSyncIteratorPrototype% (27.1.6)

fn afs_record(vm: &Vm, t: &Value) -> (Value, Value) {
    match t {
        Value::Obj(o) => (rec_get(vm, *o, "%iter"), rec_get(vm, *o, "%next")),
        _ => (Value::Undefined, Value::Undefined),
    }
}

fn reject_with(vm: &mut Vm, cap: &Capability, e: Value) -> Res<Value> {
    if !catchable(vm) {
        return Err(e);
    }
    vm.call(&cap.reject, Value::Undefined, &[e])?;
    Ok(cap.promise.clone())
}

fn intrinsic_capability(vm: &mut Vm) -> Res<Capability> {
    let pc = promise_ctor_value(vm);
    new_capability(vm, &pc)
}

pub fn afs_next(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let cap = intrinsic_capability(vm)?;
    let (si, sn) = afs_record(vm, &t);
    let r = if args.is_empty() { vm.call(&sn, si.clone(), &[]) } else { vm.call(&sn, si.clone(), &args[..1]) };
    let r = match r {
        Ok(Value::Obj(o)) => Value::Obj(o),
        Ok(_) => {
            let e = vm.make_error("TypeError", "iterator result is not an object");
            return reject_with(vm, &cap, e);
        }
        Err(e) => return reject_with(vm, &cap, e),
    };
    afs_continuation(vm, r, cap, si, true)
}

pub fn afs_return(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let cap = intrinsic_capability(vm)?;
    let (si, _) = afs_record(vm, &t);
    let m = match vm.get_method(&si, "return") {
        Ok(m) => m,
        Err(e) => return reject_with(vm, &cap, e),
    };
    if m.is_undefined() {
        let r = vm.create_iter_result(arg(args, 0), true);
        vm.call(&cap.resolve, Value::Undefined, &[r])?;
        return Ok(cap.promise);
    }
    let r = if args.is_empty() { vm.call(&m, si.clone(), &[]) } else { vm.call(&m, si.clone(), &args[..1]) };
    let r = match r {
        Ok(Value::Obj(o)) => Value::Obj(o),
        Ok(_) => {
            let e = vm.make_error("TypeError", "iterator result is not an object");
            return reject_with(vm, &cap, e);
        }
        Err(e) => return reject_with(vm, &cap, e),
    };
    afs_continuation(vm, r, cap, si, false)
}

pub fn afs_throw(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let cap = intrinsic_capability(vm)?;
    let (si, _) = afs_record(vm, &t);
    let m = match vm.get_method(&si, "throw") {
        Ok(m) => m,
        Err(e) => return reject_with(vm, &cap, e),
    };
    if m.is_undefined() {
        if let Err(e) = vm.iter_close(&si) {
            return reject_with(vm, &cap, e);
        }
        let e = vm.make_error("TypeError", "The iterator does not provide a 'throw' method");
        return reject_with(vm, &cap, e);
    }
    let r = match vm.call(&m, si.clone(), &[arg(args, 0)]) {
        Ok(Value::Obj(o)) => Value::Obj(o),
        Ok(_) => {
            let e = vm.make_error("TypeError", "iterator result is not an object");
            return reject_with(vm, &cap, e);
        }
        Err(e) => return reject_with(vm, &cap, e),
    };
    afs_continuation(vm, r, cap, si, true)
}

fn afs_continuation(vm: &mut Vm, result: Value, cap: Capability, si: Value, close_on_rejection: bool) -> Res<Value> {
    let Value::Obj(ro) = result else { return Ok(cap.promise) };
    let done = match vm.get(ro, &vm.key("done")) {
        Ok(d) => vm.to_boolean(&d),
        Err(e) => return reject_with(vm, &cap, e),
    };
    let value = match vm.get(ro, &vm.key("value")) {
        Ok(v) => v,
        Err(e) => return reject_with(vm, &cap, e),
    };
    let pc = promise_ctor_value(vm);
    let vw = match promise_resolve(vm, &pc, value) {
        Ok(v) => v,
        Err(e) => {
            if !done && close_on_rejection && catchable(vm) {
                let _ = vm.iter_close(&si);
            }
            return reject_with(vm, &cap, e);
        }
    };
    let Value::Obj(vwo) = vw else { return Ok(cap.promise) };
    let on_f = native_with(vm, 1, afs_unwrap, Value::Bool(done));
    let on_r = if done || !close_on_rejection { Value::Undefined } else { native_with(vm, 1, afs_close_rethrow, si) };
    let promise = cap.promise.clone();
    perform_then(vm, vwo, Handler::Js(on_f), Handler::Js(on_r), Some(cap));
    Ok(promise)
}

fn afs_unwrap(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let done = matches!(native_data(vm), Value::Bool(true));
    Ok(vm.create_iter_result(arg(args, 0), done))
}

fn afs_close_rethrow(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let si = native_data(vm);
    let _ = vm.iter_close(&si);
    if !catchable(vm) {
        return Err(Value::Empty);
    }
    Err(arg(args, 0))
}

// ---------------------------------------------------------------------- %AsyncGeneratorPrototype% (27.6.1)

pub fn async_gen_next(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.ag_enqueue(&t, arg(args, 0), 0)
}

pub fn async_gen_throw(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.ag_enqueue(&t, arg(args, 0), 1)
}

pub fn async_gen_return(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.ag_enqueue(&t, arg(args, 0), 2)
}
