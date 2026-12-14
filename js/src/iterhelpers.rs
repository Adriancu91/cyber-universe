//! Iterator helpers (ECMA-262 27.1.2 - 27.1.4): the Iterator constructor, Iterator.from / Iterator.concat,
//! %WrapForValidIteratorPrototype%, the lazy helpers (map, filter, take, drop, flatMap; the proposals chunks and
//! windows tested by test262) as state machines in place of the standard's closures, and the eager methods
//! (reduce, toArray, forEach, some, every, find; the proposals includes and join).

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

#[derive(Clone)]
pub enum HKind {
    Map(Value),
    Filter(Value),
    Take(f64),
    Drop(f64),
    FlatMap(Value, Option<(Value, Value)>),
    Concat { items: Vec<(Value, Value)>, idx: usize, inner: Option<(Value, Value)> },
    Chunks(usize, Vec<Value>),
    Windows { size: usize, partial: bool, buf: Vec<Value> },
    /// Iterator.zip / zipKeyed: the iterator records (None = finished, padded), the indices still open, the
    /// mode (0 shortest, 1 longest, 2 strict), the padding and, for zipKeyed, the keys.
    Zip { iters: Vec<Option<(Value, Value)>>, open: Vec<usize>, mode: u8, padding: Vec<Value>, keys: Option<Vec<PropKey>> },
}

/// An Iterator Helper: what it does, the underlying iterator record, the counter and the generator state
/// (0 suspended-start, 1 suspended-yield, 2 running, 3 completed).
#[derive(Clone)]
pub struct Helper {
    pub kind: HKind,
    pub it: Value,
    pub next: Value,
    pub counter: f64,
    pub state: u8,
}

impl Helper {
    pub fn trace(&self, out: &mut Vec<Value>) {
        out.push(self.it.clone());
        out.push(self.next.clone());
        match &self.kind {
            HKind::Map(f) | HKind::Filter(f) => out.push(f.clone()),
            HKind::FlatMap(f, inner) => {
                out.push(f.clone());
                if let Some((a, b)) = inner {
                    out.push(a.clone());
                    out.push(b.clone());
                }
            }
            HKind::Concat { items, inner, .. } => {
                for (a, b) in items {
                    out.push(a.clone());
                    out.push(b.clone());
                }
                if let Some((a, b)) = inner {
                    out.push(a.clone());
                    out.push(b.clone());
                }
            }
            HKind::Chunks(_, v) | HKind::Windows { buf: v, .. } => out.extend(v.iter().cloned()),
            HKind::Zip { iters, padding, .. } => {
                for (a, b) in iters.iter().flatten() {
                    out.push(a.clone());
                    out.push(b.clone());
                }
                out.extend(padding.iter().cloned());
            }
            _ => {}
        }
    }
}

/// IteratorClose with a throw completion: the error wins, the return method's own errors are dropped.
fn close_throw(vm: &mut Vm, it: &Value, e: Value) -> Value {
    if vm.fatal.is_none() {
        let _ = vm.iter_close(it);
    }
    e
}

/// GetIteratorDirect.
fn direct(vm: &mut Vm, o: &Value) -> Res<(Value, Value)> {
    let next = vm.get_v(o, &PropKey::from_str("next"))?;
    Ok((o.clone(), next))
}

fn this_iter(vm: &mut Vm, t: &Value, name: &str) -> Res<Value> {
    if !matches!(t, Value::Obj(_)) {
        let m = alloc::format!("Iterator.prototype.{name} called on non-object");
        return vm.type_error(&m);
    }
    Ok(t.clone())
}

/// Throws `kind` after closing the iterator (argument validation of the methods).
fn reject<T>(vm: &mut Vm, it: &Value, kind: &str, msg: &str) -> Res<T> {
    let e = vm.make_error(kind, msg);
    Err(close_throw(vm, it, e))
}

fn callable_arg(vm: &mut Vm, it: &Value, f: &Value, name: &str) -> Res<()> {
    if !vm.is_callable(f) {
        let m = alloc::format!("Iterator.prototype.{name}: argument is not a function");
        return reject(vm, it, "TypeError", &m);
    }
    Ok(())
}

/// The limit of take / drop.
fn limit_arg(vm: &mut Vm, it: &Value, v: &Value) -> Res<f64> {
    let n = match vm.to_number(v) {
        Ok(n) => n,
        Err(e) => return Err(close_throw(vm, it, e)),
    };
    if n.is_nan() || (n.is_finite() && n > 9007199254740991.0) {
        return reject(vm, it, "RangeError", "limit out of range");
    }
    let i = if n.is_finite() { crate::math::FloatExt::trunc(n) } else { n };
    if i < 0.0 {
        return reject(vm, it, "RangeError", "limit out of range");
    }
    Ok(i)
}

fn make_helper(vm: &mut Vm, kind: HKind, it: Value, next: Value) -> Value {
    let p = vm.intr.iter_helper_proto;
    let h = Helper { kind, it, next, counter: 0.0, state: 0 };
    Value::Obj(vm.alloc(Object::new(p, Kind::IterHelper(Box::new(h)))))
}

pub fn proto_map(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 0)
}
pub fn proto_filter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 1)
}
pub fn proto_take(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 2)
}
pub fn proto_drop(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 3)
}
pub fn proto_flat_map(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 4)
}
pub fn proto_chunks(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 5)
}
pub fn proto_windows(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    lazy(vm, t, args, 6)
}

fn size_arg(vm: &mut Vm, it: &Value, v: &Value) -> Res<usize> {
    let n = match v {
        Value::Num(n) if n.is_finite() && crate::math::FloatExt::trunc(*n) == *n => *n,
        _ => return reject(vm, it, "TypeError", "size must be an integral Number"),
    };
    if !(1.0..=4294967295.0).contains(&n) {
        return reject(vm, it, "RangeError", "size out of range");
    }
    Ok(n as usize)
}

fn lazy(vm: &mut Vm, t: Value, args: &[Value], which: u8) -> Res<Value> {
    let names = ["map", "filter", "take", "drop", "flatMap", "chunks", "windows"];
    let o = this_iter(vm, &t, names[which as usize])?;
    let a0 = arg(args, 0);
    let kind = match which {
        0 => {
            callable_arg(vm, &o, &a0, "map")?;
            HKind::Map(a0)
        }
        1 => {
            callable_arg(vm, &o, &a0, "filter")?;
            HKind::Filter(a0)
        }
        2 => HKind::Take(limit_arg(vm, &o, &a0)?),
        3 => HKind::Drop(limit_arg(vm, &o, &a0)?),
        4 => {
            callable_arg(vm, &o, &a0, "flatMap")?;
            HKind::FlatMap(a0, None)
        }
        5 => HKind::Chunks(size_arg(vm, &o, &a0)?, Vec::new()),
        _ => {
            let size = size_arg(vm, &o, &a0)?;
            let u = arg(args, 1);
            let partial = match &u {
                Value::Undefined => false,
                Value::Str(s) if s.eq_str("only-full") => false,
                Value::Str(s) if s.eq_str("allow-partial") => true,
                _ => return reject(vm, &o, "TypeError", "undersized must be \"only-full\" or \"allow-partial\""),
            };
            HKind::Windows { size, partial, buf: Vec::new() }
        }
    };
    let (it, next) = direct(vm, &o)?;
    Ok(make_helper(vm, kind, it, next))
}

fn helper_of(vm: &mut Vm, t: &Value) -> Res<(ObjId, Helper)> {
    if let Value::Obj(o) = t {
        if let Kind::IterHelper(h) = &vm.obj(*o).kind {
            return Ok((*o, (**h).clone()));
        }
    }
    vm.type_error("not an Iterator Helper")
}

fn store(vm: &mut Vm, o: ObjId, h: Helper) {
    if let Some(obj) = vm.obj_mut(o) {
        obj.kind = Kind::IterHelper(Box::new(h));
    }
}

fn set_state(vm: &mut Vm, o: ObjId, s: u8) {
    if let Some(Object { kind: Kind::IterHelper(h), .. }) = vm.obj_mut(o) {
        h.state = s;
    }
}

/// One step of the closure: Some(value) = yield, None = finished.
fn step(vm: &mut Vm, h: &mut Helper) -> Res<Option<Value>> {
    let (it, next) = (h.it.clone(), h.next.clone());
    match &mut h.kind {
        HKind::Map(f) => {
            let f = f.clone();
            let Some(v) = vm.iter_step(&it, &next)? else { return Ok(None) };
            let r = match vm.call(&f, Value::Undefined, &[v, Value::Num(h.counter)]) {
                Ok(r) => r,
                Err(e) => return Err(close_throw(vm, &it, e)),
            };
            h.counter += 1.0;
            Ok(Some(r))
        }
        HKind::Filter(f) => {
            let f = f.clone();
            loop {
                let Some(v) = vm.iter_step(&it, &next)? else { return Ok(None) };
                let r = match vm.call(&f, Value::Undefined, &[v.clone(), Value::Num(h.counter)]) {
                    Ok(r) => r,
                    Err(e) => return Err(close_throw(vm, &it, e)),
                };
                h.counter += 1.0;
                if vm.to_boolean(&r) {
                    return Ok(Some(v));
                }
            }
        }
        HKind::Take(rem) => {
            if *rem == 0.0 {
                vm.iter_close(&it)?;
                return Ok(None);
            }
            *rem -= 1.0;
            vm.iter_step(&it, &next)
        }
        HKind::Drop(rem) => {
            while *rem > 0.0 {
                *rem -= 1.0;
                if !step_no_value(vm, &it, &next)? {
                    return Ok(None);
                }
            }
            vm.iter_step(&it, &next)
        }
        HKind::FlatMap(f, inner) => loop {
            if let Some((ii, inext)) = inner.clone() {
                match vm.iter_step(&ii, &inext) {
                    Ok(Some(v)) => return Ok(Some(v)),
                    Ok(None) => *inner = None,
                    Err(e) => return Err(close_throw(vm, &it, e)),
                }
                continue;
            }
            let Some(v) = vm.iter_step(&it, &next)? else { return Ok(None) };
            let f = f.clone();
            let mapped = match vm.call(&f, Value::Undefined, &[v, Value::Num(h.counter)]) {
                Ok(r) => r,
                Err(e) => return Err(close_throw(vm, &it, e)),
            };
            match flattenable(vm, &mapped, false) {
                Ok(rec) => *inner = Some(rec),
                Err(e) => return Err(close_throw(vm, &it, e)),
            }
            h.counter += 1.0;
        },
        HKind::Concat { items, idx, inner } => loop {
            if let Some((ii, inext)) = inner.clone() {
                match vm.iter_step(&ii, &inext)? {
                    Some(v) => return Ok(Some(v)),
                    None => *inner = None,
                }
                continue;
            }
            let Some((m, iterable)) = items.get(*idx).cloned() else { return Ok(None) };
            *idx += 1;
            let i = vm.call(&m, iterable, &[])?;
            if !matches!(i, Value::Obj(_)) {
                return vm.type_error("Iterator.concat: the iterator is not an object");
            }
            *inner = Some(direct(vm, &i)?);
        },
        HKind::Chunks(size, buf) => loop {
            match vm.iter_step(&it, &next)? {
                None => {
                    if buf.is_empty() {
                        return Ok(None);
                    }
                    let b = core::mem::take(buf);
                    return Ok(Some(Value::Obj(vm.new_array(b))));
                }
                Some(v) => {
                    buf.push(v);
                    if buf.len() == *size {
                        let b = core::mem::take(buf);
                        return Ok(Some(Value::Obj(vm.new_array(b))));
                    }
                }
            }
        },
        HKind::Zip { iters, open, mode, padding, keys } => {
            let count = iters.len();
            if count == 0 {
                return Ok(None);
            }
            let mut results = Vec::with_capacity(count);
            for i in 0..count {
                let r = match iters[i].clone() {
                    None => padding.get(i).cloned().unwrap_or(Value::Undefined),
                    Some((ii, inext)) => match vm.iter_step(&ii, &inext) {
                        Err(e) => {
                            open.retain(|x| *x != i);
                            let list = open_list(iters, open);
                            close_all(vm, &list, Err(e))?;
                            return Ok(None);
                        }
                        Ok(Some(v)) => v,
                        Ok(None) => {
                            open.retain(|x| *x != i);
                            match *mode {
                                0 => {
                                    let list = open_list(iters, open);
                                    close_all(vm, &list, Ok(()))?;
                                    return Ok(None);
                                }
                                2 => {
                                    if i != 0 {
                                        let e = vm.make_error("TypeError", "Iterator.zip: iterators of different lengths");
                                        let list = open_list(iters, open);
                                        close_all(vm, &list, Err(e))?;
                                        return Ok(None);
                                    }
                                    for k in 1..count {
                                        let Some((ki, kn)) = iters[k].clone() else { continue };
                                        match step_no_value(vm, &ki, &kn) {
                                            Err(e) => {
                                                open.retain(|x| *x != k);
                                                let list = open_list(iters, open);
                                                close_all(vm, &list, Err(e))?;
                                                return Ok(None);
                                            }
                                            Ok(false) => open.retain(|x| *x != k),
                                            Ok(true) => {
                                                let e = vm.make_error("TypeError", "Iterator.zip: iterators of different lengths");
                                                let list = open_list(iters, open);
                                                close_all(vm, &list, Err(e))?;
                                                return Ok(None);
                                            }
                                        }
                                    }
                                    return Ok(None);
                                }
                                _ => {
                                    if open.is_empty() {
                                        return Ok(None);
                                    }
                                    iters[i] = None;
                                    padding.get(i).cloned().unwrap_or(Value::Undefined)
                                }
                            }
                        }
                    },
                };
                results.push(r);
            }
            Ok(Some(match keys {
                None => Value::Obj(vm.new_array(results)),
                Some(ks) => {
                    let o = vm.new_object(None);
                    for (k, v) in ks.iter().zip(results) {
                        vm.create_data(o, k.clone(), v)?;
                    }
                    Value::Obj(o)
                }
            }))
        }
        HKind::Windows { size, partial, buf } => loop {
            match vm.iter_step(&it, &next)? {
                None => {
                    if *partial && !buf.is_empty() && buf.len() < *size {
                        let b = core::mem::take(buf);
                        // Mark finished: the next step must end.
                        *size = usize::MAX;
                        return Ok(Some(Value::Obj(vm.new_array(b))));
                    }
                    return Ok(None);
                }
                Some(v) => {
                    if buf.len() == *size {
                        buf.remove(0);
                    }
                    buf.push(v);
                    if buf.len() == *size {
                        let b = buf.clone();
                        return Ok(Some(Value::Obj(vm.new_array(b))));
                    }
                }
            }
        },
    }
}

/// %IteratorHelperPrototype%.next.
pub fn helper_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, mut h) = helper_of(vm, &t)?;
    match h.state {
        2 => return vm.type_error("Iterator Helper is already running"),
        3 => return Ok(vm.create_iter_result(Value::Undefined, true)),
        _ => {}
    }
    set_state(vm, o, 2);
    vm.roots.push(t.clone());
    let r = step(vm, &mut h);
    vm.roots.pop();
    match r {
        Ok(Some(v)) => {
            h.state = 1;
            store(vm, o, h);
            Ok(vm.create_iter_result(v, false))
        }
        Ok(None) => {
            h.state = 3;
            store(vm, o, h);
            Ok(vm.create_iter_result(Value::Undefined, true))
        }
        Err(e) => {
            h.state = 3;
            store(vm, o, h);
            Err(e)
        }
    }
}

/// %IteratorHelperPrototype%.return.
pub fn helper_return(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (o, h) = helper_of(vm, &t)?;
    match h.state {
        2 => return vm.type_error("Iterator Helper is already running"),
        3 => return Ok(vm.create_iter_result(Value::Undefined, true)),
        _ => {}
    }
    let started = h.state == 1;
    set_state(vm, o, if started { 2 } else { 3 });
    let r: Res<()> = (|| {
        match &h.kind {
            HKind::Zip { iters, open, .. } => {
                let list = open_list(iters, open);
                close_all(vm, &list, Ok(()))?;
            }
            HKind::Concat { inner, .. } => {
                if let Some((ii, _)) = inner {
                    vm.iter_close(ii)?;
                }
            }
            HKind::FlatMap(_, Some((ii, _))) if started => {
                if let Err(e) = vm.iter_close(ii) {
                    return Err(close_throw(vm, &h.it, e));
                }
                vm.iter_close(&h.it)?;
            }
            _ => vm.iter_close(&h.it)?,
        }
        Ok(())
    })();
    set_state(vm, o, 3);
    r?;
    Ok(vm.create_iter_result(Value::Undefined, true))
}

/// IteratorStep without reading `value`: true = a result, false = done.
fn step_no_value(vm: &mut Vm, it: &Value, next: &Value) -> Res<bool> {
    let r = vm.call(next, it.clone(), &[])?;
    let Value::Obj(ro) = r else { return vm.type_error("Iterator result is not an object") };
    let done = vm.get(ro, &PropKey::from_str("done"))?;
    Ok(!vm.to_boolean(&done))
}

/// IteratorClose (7.4.11) with a completion: Err = a throw completion.
fn iterator_close(vm: &mut Vm, it: &Value, c: Result<(), Value>) -> Result<(), Value> {
    let m = vm.get_method(it, "return");
    let f = match m {
        Err(e) => return if c.is_err() { c } else { Err(e) },
        Ok(Value::Undefined) => return c,
        Ok(f) => f,
    };
    let r = vm.call(&f, it.clone(), &[]);
    if c.is_err() {
        return c;
    }
    match r {
        Err(e) => Err(e),
        Ok(Value::Obj(_)) => c,
        Ok(_) => vm.type_error("iterator result is not an object"),
    }
}

/// IteratorCloseAll: in reverse order, threading the completion.
fn close_all(vm: &mut Vm, its: &[Value], c: Result<(), Value>) -> Result<(), Value> {
    let mut c = c;
    for it in its.iter().rev() {
        c = iterator_close(vm, it, c);
    }
    c
}

fn open_list(iters: &[Option<(Value, Value)>], open: &[usize]) -> Vec<Value> {
    open.iter().filter_map(|i| iters.get(*i).cloned().flatten().map(|(a, _)| a)).collect()
}

/// Iterator.zip (0) / Iterator.zipKeyed (1).
fn zip_impl(vm: &mut Vm, args: &[Value], keyed: bool) -> Res<Value> {
    let iterables = arg(args, 0);
    let Value::Obj(io) = iterables else { return vm.type_error("Iterator.zip: iterables is not an object") };
    let options = match arg(args, 1) {
        Value::Undefined => Value::Obj(vm.new_object(None)),
        o @ Value::Obj(_) => o,
        _ => return vm.type_error("Iterator.zip: options is not an object"),
    };
    let mv = vm.get_v(&options, &PropKey::from_str("mode"))?;
    let mode = match &mv {
        Value::Undefined => 0,
        Value::Str(s) if s.eq_str("shortest") => 0,
        Value::Str(s) if s.eq_str("longest") => 1,
        Value::Str(s) if s.eq_str("strict") => 2,
        _ => return vm.type_error("Iterator.zip: invalid mode"),
    };
    let mut padding_opt = Value::Undefined;
    if mode == 1 {
        padding_opt = vm.get_v(&options, &PropKey::from_str("padding"))?;
        if !padding_opt.is_undefined() && !matches!(padding_opt, Value::Obj(_)) {
            return vm.type_error("Iterator.zip: padding is not an object");
        }
    }
    let mut iters: Vec<(Value, Value)> = Vec::new();
    let mut keys: Vec<PropKey> = Vec::new();
    let closing = |vm: &mut Vm, iters: &[(Value, Value)], e: Value| -> Value {
        let list: Vec<Value> = iters.iter().map(|(a, _)| a.clone()).collect();
        match close_all(vm, &list, Err(e)) {
            Err(e) => e,
            Ok(()) => Value::Undefined,
        }
    };
    if keyed {
        let all = vm.own_keys(io)?;
        for k in all {
            let d = match vm.get_own_prop(io, &k) {
                Ok(d) => d,
                Err(e) => return Err(closing(vm, &iters, e)),
            };
            if d.is_some_and(|d| d.enumerable == Some(true)) {
                let v = match vm.get(io, &k) {
                    Ok(v) => v,
                    Err(e) => return Err(closing(vm, &iters, e)),
                };
                if !v.is_undefined() {
                    keys.push(k);
                    match flattenable(vm, &v, false) {
                        Ok(r) => iters.push(r),
                        Err(e) => return Err(closing(vm, &iters, e)),
                    }
                }
            }
        }
    } else {
        let (input, inext) = vm.get_iterator(&iterables)?;
        loop {
            let v = match vm.iter_step(&input, &inext) {
                Ok(Some(v)) => v,
                Ok(None) => break,
                Err(e) => return Err(closing(vm, &iters, e)),
            };
            match flattenable(vm, &v, false) {
                Ok(r) => iters.push(r),
                Err(e) => {
                    let mut all = vec![(input.clone(), inext.clone())];
                    all.extend(iters.iter().cloned());
                    return Err(closing(vm, &all, e));
                }
            }
        }
    }
    let count = iters.len();
    let mut padding = Vec::new();
    if mode == 1 {
        if padding_opt.is_undefined() {
            padding = vec![Value::Undefined; count];
        } else if keyed {
            for k in &keys {
                match vm.get_v(&padding_opt, k) {
                    Ok(v) => padding.push(v),
                    Err(e) => return Err(closing(vm, &iters, e)),
                }
            }
        } else {
            let (pi, pn) = match vm.get_iterator(&padding_opt) {
                Ok(r) => r,
                Err(e) => return Err(closing(vm, &iters, e)),
            };
            let mut using = true;
            for _ in 0..count {
                if using {
                    match vm.iter_step(&pi, &pn) {
                        Ok(Some(v)) => padding.push(v),
                        Ok(None) => using = false,
                        Err(e) => return Err(closing(vm, &iters, e)),
                    }
                }
                if !using {
                    padding.push(Value::Undefined);
                }
            }
            if using {
                if let Err(e) = iterator_close(vm, &pi, Ok(())) {
                    return Err(closing(vm, &iters, e));
                }
            }
        }
    }
    let open: Vec<usize> = (0..count).collect();
    let kind = HKind::Zip { iters: iters.into_iter().map(Some).collect(), open, mode, padding, keys: if keyed { Some(keys) } else { None } };
    Ok(make_helper(vm, kind, Value::Undefined, Value::Undefined))
}

pub fn iterator_zip(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    zip_impl(vm, args, false)
}

pub fn iterator_zip_keyed(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    zip_impl(vm, args, true)
}

/// GetIteratorFlattenable (iterate-string-primitives when `strings`).
fn flattenable(vm: &mut Vm, v: &Value, strings: bool) -> Res<(Value, Value)> {
    match v {
        Value::Obj(_) => {}
        Value::Str(_) if strings => {}
        _ => return vm.type_error("value is not an object"),
    }
    let sym = vm.wk.iterator;
    let m = vm.get_method_sym(v, sym)?;
    let it = if m.is_undefined() { v.clone() } else { vm.call(&m, v.clone(), &[])? };
    if !matches!(it, Value::Obj(_)) {
        return vm.type_error("iterator is not an object");
    }
    direct(vm, &it)
}

pub fn iterator_construct(vm: &mut Vm, _t: Value, _a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let me = vm.intr.iterator_ctor;
    let Some(nt) = nt else { return vm.type_error("Constructor Iterator requires 'new'") };
    if Some(nt) == me {
        return vm.type_error("Abstract class Iterator not directly constructable");
    }
    let d = vm.intr.iterator_proto;
    let p = vm.proto_from_ctor(nt, d)?;
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Ordinary))))
}

pub fn iterator_from(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (it, next) = flattenable(vm, &arg(args, 0), true)?;
    let ctor = vm.intr.iterator_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
    if vm.ordinary_has_instance(&ctor, &it)? {
        return Ok(it);
    }
    let p = vm.intr.wrap_valid_proto;
    Ok(Value::Obj(vm.alloc(Object::new(p, Kind::IterWrap { it, next }))))
}

fn wrap_of(vm: &mut Vm, t: &Value) -> Res<(Value, Value)> {
    if let Value::Obj(o) = t {
        if let Kind::IterWrap { it, next } = &vm.obj(*o).kind {
            return Ok((it.clone(), next.clone()));
        }
    }
    vm.type_error("not a wrapped iterator")
}

pub fn wrap_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (it, next) = wrap_of(vm, &t)?;
    vm.call(&next, it, &[])
}

pub fn wrap_return(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (it, _) = wrap_of(vm, &t)?;
    let m = vm.get_method(&it, "return")?;
    if m.is_undefined() {
        return Ok(vm.create_iter_result(Value::Undefined, true));
    }
    vm.call(&m, it, &[])
}

pub fn iterator_concat(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut items = Vec::new();
    let sym = vm.wk.iterator;
    for a in args {
        if !matches!(a, Value::Obj(_)) {
            return vm.type_error("Iterator.concat: argument is not an object");
        }
        let m = vm.get_method_sym(a, sym)?;
        if m.is_undefined() {
            return vm.type_error("Iterator.concat: argument is not iterable");
        }
        items.push((m, a.clone()));
    }
    Ok(make_helper(vm, HKind::Concat { items, idx: 0, inner: None }, Value::Undefined, Value::Undefined))
}

/// The eager methods: reduce (0), toArray (1), forEach (2), some (3), every (4), find (5), includes (6), join (7).
fn eager(vm: &mut Vm, t: Value, args: &[Value], which: u8) -> Res<Value> {
    let names = ["reduce", "toArray", "forEach", "some", "every", "find", "includes", "join"];
    let o = this_iter(vm, &t, names[which as usize])?;
    let f = arg(args, 0);
    let mut to_skip = 0.0;
    let mut sep = JsStr::from_str(",");
    match which {
        0 | 2..=5 => callable_arg(vm, &o, &f, names[which as usize])?,
        6 => {
            let s = arg(args, 1);
            if !s.is_undefined() {
                let ok = matches!(s, Value::Num(n) if n.is_infinite() || (!n.is_nan() && crate::math::FloatExt::trunc(n) == n));
                if !ok {
                    return reject(vm, &o, "TypeError", "skippedElements must be an integral Number");
                }
                let Value::Num(n) = s else { return Ok(Value::Undefined) };
                if n < 0.0 || (n.is_finite() && n > 9007199254740991.0) {
                    return reject(vm, &o, "RangeError", "skippedElements out of range");
                }
                to_skip = n;
            }
        }
        7 => {
            if !f.is_undefined() {
                sep = match vm.to_string(&f) {
                    Ok(s) => s,
                    Err(e) => return Err(close_throw(vm, &o, e)),
                };
            }
        }
        _ => {}
    }
    let (it, next) = direct(vm, &o)?;
    let mut counter = 0.0;
    let mut acc = Value::Undefined;
    let mut items = Vec::new();
    let mut out: Vec<u16> = Vec::new();
    let mut first = true;
    if which == 0 {
        if args.len() < 2 {
            match vm.iter_step(&it, &next)? {
                Some(v) => acc = v,
                None => return vm.type_error("Reduce of empty iterator with no initial value"),
            }
            counter = 1.0;
        } else {
            acc = args[1].clone();
        }
    }
    loop {
        vm.charge()?;
        let Some(v) = vm.iter_step(&it, &next)? else {
            return Ok(match which {
                0 => acc,
                1 => Value::Obj(vm.new_array(items)),
                3 | 6 => Value::Bool(false),
                4 => Value::Bool(true),
                7 => Value::Str(JsStr::from_units(out)),
                _ => Value::Undefined,
            });
        };
        match which {
            1 => items.push(v),
            6 => {
                if to_skip > 0.0 {
                    to_skip -= 1.0;
                } else if same_value_zero(vm, &v, &arg(args, 0)) {
                    vm.iter_close(&it)?;
                    return Ok(Value::Bool(true));
                }
            }
            7 => {
                if !first {
                    out.extend_from_slice(sep.units());
                }
                first = false;
                if !v.is_nullish() {
                    match vm.to_string(&v) {
                        Ok(s) => out.extend_from_slice(s.units()),
                        Err(e) => return Err(close_throw(vm, &it, e)),
                    }
                }
            }
            _ => {
                let call_args = if which == 0 { vec![acc.clone(), v.clone(), Value::Num(counter)] } else { vec![v.clone(), Value::Num(counter)] };
                let r = match vm.call(&f, Value::Undefined, &call_args) {
                    Ok(r) => r,
                    Err(e) => return Err(close_throw(vm, &it, e)),
                };
                match which {
                    0 => acc = r,
                    3 if vm.to_boolean(&r) => {
                        vm.iter_close(&it)?;
                        return Ok(Value::Bool(true));
                    }
                    4 if !vm.to_boolean(&r) => {
                        vm.iter_close(&it)?;
                        return Ok(Value::Bool(false));
                    }
                    5 if vm.to_boolean(&r) => {
                        vm.iter_close(&it)?;
                        return Ok(v);
                    }
                    _ => {}
                }
                counter += 1.0;
            }
        }
    }
}

fn same_value_zero(vm: &Vm, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) if x.is_nan() && y.is_nan() => true,
        _ => vm.strict_equals(a, b),
    }
}

macro_rules! eager_fn {
    ($name:ident, $w:expr) => {
        pub fn $name(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
            eager(vm, t, args, $w)
        }
    };
}

eager_fn!(proto_reduce, 0);
eager_fn!(proto_to_array, 1);
eager_fn!(proto_for_each, 2);
eager_fn!(proto_some, 3);
eager_fn!(proto_every, 4);
eager_fn!(proto_find, 5);
eager_fn!(proto_includes, 6);
eager_fn!(proto_join, 7);

/// SetterThatIgnoresPrototypeProperties for Iterator.prototype.constructor / [@@toStringTag].
fn ignoring_setter(vm: &mut Vm, t: Value, args: &[Value], key: PropKey) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("setter called on non-object") };
    if Some(o) == vm.intr.iterator_proto {
        return vm.type_error("Cannot assign to read only property of Iterator.prototype");
    }
    let v = arg(args, 0);
    if vm.get_own_prop(o, &key)?.is_none() {
        if !vm.create_data(o, key, v)? {
            return vm.type_error("Cannot define property");
        }
    } else {
        vm.put(&Value::Obj(o), key, v, true)?;
    }
    Ok(Value::Undefined)
}

fn ctor_get(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(vm.intr.iterator_ctor.map(Value::Obj).unwrap_or(Value::Undefined))
}
fn ctor_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    ignoring_setter(vm, t, args, PropKey::from_str("constructor"))
}
fn tag_get(_vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::str("Iterator"))
}
fn tag_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tag = vm.wk.to_string_tag;
    ignoring_setter(vm, t, args, PropKey::Sym(tag))
}

/// %Iterator.prototype%[@@dispose].
fn proto_dispose(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let m = vm.get_method(&t, "return")?;
    if !m.is_undefined() {
        vm.call(&m, t, &[])?;
    }
    Ok(Value::Undefined)
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let Some(ip) = vm.intr.iterator_proto else { return };
    let c = vm.make_native("Iterator", 0, iterator_construct, true);
    vm.intr.iterator_ctor = Some(c);
    if let Some(o) = vm.obj_mut(c) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(ip), false, false, false));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("Iterator"), Prop::data(Value::Obj(c), true, false, true));
    }
    method(vm, c, "from", 1, iterator_from);
    method(vm, c, "concat", 0, iterator_concat);
    method(vm, c, "zip", 1, iterator_zip);
    method(vm, c, "zipKeyed", 1, iterator_zip_keyed);
    let accessor = |vm: &mut Vm, key: PropKey, gn: &str, gf: NativeFn, sn: &str, sf: NativeFn| {
        let gfo = vm.make_native(gn, 0, gf, false);
        let sfo = vm.make_native(sn, 1, sf, false);
        if let Some(o) = vm.obj_mut(ip) {
            o.props.insert(key, Prop { slot: Slot::Accessor { get: Some(gfo), set: Some(sfo) }, writable: false, enumerable: false, configurable: true });
        }
    };
    accessor(vm, PropKey::from_str("constructor"), "get constructor", ctor_get, "set constructor", ctor_set);
    let tag = vm.wk.to_string_tag;
    accessor(vm, PropKey::Sym(tag), "get [Symbol.toStringTag]", tag_get, "set [Symbol.toStringTag]", tag_set);
    for (n, l, f) in [
        ("map", 1, proto_map as NativeFn),
        ("filter", 1, proto_filter),
        ("take", 1, proto_take),
        ("drop", 1, proto_drop),
        ("flatMap", 1, proto_flat_map),
        ("chunks", 1, proto_chunks),
        ("windows", 1, proto_windows),
        ("reduce", 1, proto_reduce),
        ("toArray", 0, proto_to_array),
        ("forEach", 1, proto_for_each),
        ("some", 1, proto_some),
        ("every", 1, proto_every),
        ("find", 1, proto_find),
        ("includes", 1, proto_includes),
        ("join", 1, proto_join),
    ] {
        method(vm, ip, n, l, f);
    }
    let dsym = vm.wk.dispose;
    if vm.obj(ip).props.get(&PropKey::Sym(dsym)).is_none() {
        let m = vm.make_native("[Symbol.dispose]", 0, proto_dispose, false);
        if let Some(o) = vm.obj_mut(ip) {
            o.props.insert(PropKey::Sym(dsym), Prop::data(Value::Obj(m), true, false, true));
        }
    }
    // %IteratorHelperPrototype%
    let hp = vm.new_object(Some(ip));
    method(vm, hp, "next", 0, helper_next);
    method(vm, hp, "return", 0, helper_return);
    if let Some(o) = vm.obj_mut(hp) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Iterator Helper"), false, false, true));
    }
    vm.intr.iter_helper_proto = Some(hp);
    // %WrapForValidIteratorPrototype%
    let wp = vm.new_object(Some(ip));
    method(vm, wp, "next", 0, wrap_next);
    method(vm, wp, "return", 0, wrap_return);
    vm.intr.wrap_valid_proto = Some(wp);
}
