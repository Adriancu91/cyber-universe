//! Keyed collections (ECMA-262 24): Map, Set, WeakMap, WeakSet, their iterators, Map.groupBy, the Set
//! methods (union, intersection …), and WeakRef / FinalizationRegistry (26).
//!
//! Entries are kept in insertion order with holes for deleted ones, so iterators that walk by index see
//! entries added during the walk and skip removed ones. What weak collections and references hold does not stay
//! alive because of them: the collector takes it out (`Vm::forget_weak`).

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn same_value_zero(vm: &Vm, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) if x.is_nan() && y.is_nan() => true,
        _ => vm.strict_equals(a, b),
    }
}

/// -0 becomes +0 (keys of Map / values of Set).
fn canon(v: Value) -> Value {
    match v {
        Value::Num(n) if n == 0.0 => Value::Num(0.0),
        other => other,
    }
}

/// CanBeHeldWeakly: objects and symbols not in the global registry.
pub fn can_be_held_weakly(vm: &Vm, v: &Value) -> bool {
    match v {
        Value::Obj(_) => true,
        Value::Sym(s) => !vm.symbol_registry.iter().any(|(_, r)| r == s),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum C {
    Map,
    Set,
    WeakMap,
    WeakSet,
}

fn this_coll(vm: &mut Vm, t: &Value, want: C, name: &str) -> Res<ObjId> {
    if let Value::Obj(o) = t {
        let ok = matches!(
            (&vm.obj(*o).kind, want),
            (Kind::Map(_), C::Map) | (Kind::Set(_), C::Set) | (Kind::WeakMap(_), C::WeakMap) | (Kind::WeakSet(_), C::WeakSet)
        );
        if ok {
            return Ok(*o);
        }
    }
    let m = alloc::format!("Method {name} called on incompatible receiver {}", vm.shown(t));
    vm.type_error(&m)
}

// Entry access (key / value pairs for maps, values for sets).

/// Equal keys (SameValueZero) have equal hashes.
pub(crate) fn hash_key(v: &Value) -> u32 {
    use crate::hashindex::mix;
    match v {
        Value::Undefined | Value::Empty => 1,
        Value::Null => 2,
        Value::Bool(b) => 3 + *b as u32,
        Value::Num(n) if n.is_nan() => 5,
        Value::Num(n) if *n == 0.0 => 6,
        Value::Num(n) => mix(n.to_bits() ^ (n.to_bits() >> 32)),
        Value::Str(s) => s.hash(),
        Value::Sym(s) => mix(s.0 as u64 + (1 << 33)),
        Value::BigInt(b) => b.mag.iter().fold(b.neg as u32 + 7, |h, d| mix(h as u64 ^ ((*d as u64) << 8))),
        Value::Obj(o) => mix(o.0 as u64 + (1 << 34)),
    }
}

fn find(vm: &Vm, o: ObjId, k: &Value) -> Option<usize> {
    let h = hash_key(k);
    match &vm.obj(o).kind {
        Kind::Map(m) | Kind::WeakMap(m) => m.index.find(h, |i| m.get(i).is_some_and(|(ek, _)| same_value_zero(vm, ek, k))),
        Kind::Set(s) | Kind::WeakSet(s) => s.index.find(h, |i| s.get(i).is_some_and(|ev| same_value_zero(vm, ev, k))),
        _ => None,
    }
}

fn map_get_at(vm: &Vm, o: ObjId, i: usize) -> Value {
    match &vm.obj(o).kind {
        Kind::Map(m) | Kind::WeakMap(m) => m.get(i).map(|(_, v)| v.clone()).unwrap_or(Value::Undefined),
        _ => Value::Undefined,
    }
}

fn map_set(vm: &mut Vm, o: ObjId, k: Value, v: Value) {
    let k = canon(k);
    let at = find(vm, o, &k);
    if let Some(obj) = vm.obj_mut(o) {
        if let Kind::Map(m) | Kind::WeakMap(m) = &mut obj.kind {
            match at {
                Some(i) => {
                    if let Some(Some(e)) = m.list.get_mut(i) {
                        e.1 = v;
                    }
                }
                None => m.push(hash_key(&k), (k, v)),
            }
        }
    }
}

fn set_add(vm: &mut Vm, o: ObjId, v: Value) {
    let v = canon(v);
    if find(vm, o, &v).is_some() {
        return;
    }
    if let Some(obj) = vm.obj_mut(o) {
        if let Kind::Set(s) | Kind::WeakSet(s) = &mut obj.kind {
            s.push(hash_key(&v), v);
        }
    }
}

fn remove_at(vm: &mut Vm, o: ObjId, i: usize) {
    if let Some(obj) = vm.obj_mut(o) {
        match &mut obj.kind {
            Kind::Map(m) | Kind::WeakMap(m) => {
                if let Some(h) = m.get(i).map(|(k, _)| hash_key(k)) {
                    m.remove(h, i, |(k, _)| hash_key(k));
                }
            }
            Kind::Set(s) | Kind::WeakSet(s) => {
                if let Some(h) = s.get(i).map(hash_key) {
                    s.remove(h, i, hash_key);
                }
            }
            _ => {}
        }
    }
}

fn size(vm: &Vm, o: ObjId) -> usize {
    match &vm.obj(o).kind {
        Kind::Map(m) | Kind::WeakMap(m) => m.live,
        Kind::Set(s) | Kind::WeakSet(s) => s.live,
        _ => 0,
    }
}

/// The first entry at or after `cursor`, with the cursor to go on from: (key, value) for maps, (value, value) for
/// sets. A walk sees the entries added on the way and skips the removed ones, as the standard asks.
fn next_entry(vm: &Vm, o: ObjId, cursor: u64) -> Option<(u64, Value, Value)> {
    match &vm.obj(o).kind {
        Kind::Map(m) | Kind::WeakMap(m) => m.next_from(cursor).map(|(c, (k, v))| (c, k.clone(), v.clone())),
        Kind::Set(s) | Kind::WeakSet(s) => s.next_from(cursor).map(|(c, v)| (c, v.clone(), v.clone())),
        _ => None,
    }
}

fn clear(vm: &mut Vm, o: ObjId) {
    if let Some(obj) = vm.obj_mut(o) {
        match &mut obj.kind {
            Kind::Map(m) | Kind::WeakMap(m) => m.clear(),
            Kind::Set(s) | Kind::WeakSet(s) => s.clear(),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------- constructors

fn create(vm: &mut Vm, nt: Option<ObjId>, which: C, name: &str) -> Res<ObjId> {
    let Some(nt) = nt else {
        let m = alloc::format!("Constructor {name} requires 'new'");
        return vm.type_error(&m);
    };
    let default = match which {
        C::Map => vm.intr.map_proto,
        C::Set => vm.intr.set_proto,
        C::WeakMap => vm.intr.weakmap_proto,
        C::WeakSet => vm.intr.weakset_proto,
    };
    let proto = vm.proto_from_ctor(nt, default)?;
    let kind = match which {
        C::Map => Kind::Map(Box::default()),
        C::Set => Kind::Set(Box::default()),
        C::WeakMap => Kind::WeakMap(Box::default()),
        C::WeakSet => Kind::WeakSet(Box::default()),
    };
    Ok(vm.alloc(Object::new(proto, kind)))
}

/// Fills a new collection from an iterable through its `set` / `add` method (AddEntriesFromIterable).
fn fill(vm: &mut Vm, o: ObjId, iterable: Value, pairs: bool) -> Res<()> {
    if iterable.is_nullish() {
        return Ok(());
    }
    let adder = vm.get(o, &PropKey::from_str(if pairs { "set" } else { "add" }))?;
    if !vm.is_callable(&adder) {
        return vm.type_error("adder is not a function");
    }
    let (it, next) = vm.get_iterator(&iterable)?;
    // The engine's own `add` / `set` on the new collection only puts the entry in: it is done here, without the call
    // (part 292), when the call would not fail for depth.
    let own = |f: NativeFn| matches!(&adder, Value::Obj(a) if matches!(vm.obj(*a).kind, Kind::Native { f: g, .. } if core::ptr::fn_addr_eq(f, g)));
    let direct = if pairs { own(map_set_m) && matches!(vm.obj(o).kind, Kind::Map(_)) } else { own(set_add_m) && matches!(vm.obj(o).kind, Kind::Set(_)) };
    let direct = direct && vm.native_depth <= 400 && (vm.frames.len() as u32) < vm.limits.max_call_depth;
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(o));
    vm.roots.push(it.clone());
    vm.roots.push(next.clone());
    vm.roots.push(adder.clone());
    let r = fill_loop(vm, o, &it, &next, &adder, pairs, direct);
    vm.roots.truncate(base);
    r
}

fn fill_loop(vm: &mut Vm, o: ObjId, it: &Value, next: &Value, adder: &Value, pairs: bool, direct: bool) -> Res<()> {
    // A Set from an array with the engine's own iterator (part 317): room made first, then the steps that need only a
    // look at the array (the iterator moves on as it would); a hole, the end or anything else goes on below.
    if direct && !pairs {
        if let Some((io, src, len)) = crate::builtins::own_array_iter(vm, it, next) {
            // (No code runs here: the array and its length stay as they are.)
            let n = if len > 0.0 { len.min((1u32 << 20) as f64) as usize } else { 0 };
            if let Some(Object { kind: Kind::Set(s), .. }) = vm.obj_mut(o) {
                s.reserve(n);
            }
            let mut idx = 0usize;
            while (idx as f64) < len {
                let item = match &vm.obj(src).kind {
                    Kind::Array(e) => match e.get(idx) {
                        Some(Value::Empty) | None => break,
                        Some(v) => v.clone(),
                    },
                    _ => break,
                };
                set_add(vm, o, item);
                idx += 1;
            }
            if let Some(Object { kind: Kind::ArrayIter { next, .. }, .. }) = vm.obj_mut(io) {
                *next = idx as u32;
            }
        }
    }
    loop {
        let Some(item) = vm.iter_step(it, next)? else { return Ok(()) };
        let r: Res<()> = (|| {
            if pairs {
                let Value::Obj(io) = item else { return vm.type_error("Iterator value is not an entry object") };
                let k = vm.get(io, &vm.key("0"))?;
                let v = vm.get(io, &vm.key("1"))?;
                if direct {
                    map_set(vm, o, k, v);
                } else {
                    vm.call(adder, Value::Obj(o), &[k, v])?;
                }
            } else if direct {
                set_add(vm, o, item);
            } else {
                vm.call(adder, Value::Obj(o), &[item])?;
            }
            Ok(())
        })();
        if let Err(e) = r {
            if vm.fatal.is_none() {
                let _ = vm.iter_close(it);
                if vm.fatal.is_some() {
                    return Err(Value::Empty);
                }
            }
            return Err(e);
        }
    }
}

pub fn map_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let o = create(vm, nt, C::Map, "Map")?;
    fill(vm, o, arg(args, 0), true)?;
    Ok(Value::Obj(o))
}

pub fn set_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let o = create(vm, nt, C::Set, "Set")?;
    fill(vm, o, arg(args, 0), false)?;
    Ok(Value::Obj(o))
}

pub fn weakmap_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let o = create(vm, nt, C::WeakMap, "WeakMap")?;
    fill(vm, o, arg(args, 0), true)?;
    Ok(Value::Obj(o))
}

pub fn weakset_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let o = create(vm, nt, C::WeakSet, "WeakSet")?;
    fill(vm, o, arg(args, 0), false)?;
    Ok(Value::Obj(o))
}

// ---------------------------------------------------------------------- Map.prototype

pub fn map_get(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.get")?;
    Ok(match find(vm, o, &arg(args, 0)) {
        Some(i) => map_get_at(vm, o, i),
        None => Value::Undefined,
    })
}

pub fn map_set_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.set")?;
    map_set(vm, o, arg(args, 0), arg(args, 1));
    Ok(t)
}

pub fn map_has(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.has")?;
    Ok(Value::Bool(find(vm, o, &arg(args, 0)).is_some()))
}

pub fn map_delete(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.delete")?;
    Ok(Value::Bool(match find(vm, o, &arg(args, 0)) {
        Some(i) => {
            remove_at(vm, o, i);
            true
        }
        None => false,
    }))
}

pub fn map_clear(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.clear")?;
    clear(vm, o);
    Ok(Value::Undefined)
}

pub fn map_size(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "get Map.prototype.size")?;
    Ok(Value::Num(size(vm, o) as f64))
}

fn for_each(vm: &mut Vm, t: Value, args: &[Value], which: C, name: &str) -> Res<Value> {
    let o = this_coll(vm, &t, which, name)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.not_a_function(&f);
    }
    let this_arg = arg(args, 1);
    let mut i = 0;
    while let Some((next, k, v)) = next_entry(vm, o, i) {
        i = next;
        vm.call(&f, this_arg.clone(), &[v, k, t.clone()])?;
    }
    Ok(Value::Undefined)
}

pub fn map_for_each(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    for_each(vm, t, args, C::Map, "Map.prototype.forEach")
}

fn make_iter(vm: &mut Vm, o: ObjId, kind: u8, set: bool) -> Value {
    let p = if set { vm.intr.set_iter_proto } else { vm.intr.map_iter_proto };
    Value::Obj(vm.alloc(Object::new(p, Kind::CollIter { obj: Some(o), next: 0, kind, set })))
}

pub fn map_keys(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.keys")?;
    Ok(make_iter(vm, o, 0, false))
}

pub fn map_values(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.values")?;
    Ok(make_iter(vm, o, 1, false))
}

pub fn map_entries(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Map, "Map.prototype.entries")?;
    Ok(make_iter(vm, o, 2, false))
}

fn iter_next(vm: &mut Vm, t: Value, set: bool) -> Res<Value> {
    let Value::Obj(it) = t else { return vm.type_error("not a collection iterator") };
    let v = iter_step(vm, it, set)?;
    let done = v.is_none();
    Ok(vm.create_iter_result(v.unwrap_or(Value::Undefined), done))
}

/// The next value of a collection iterator; None = done.
pub fn iter_step(vm: &mut Vm, it: ObjId, set: bool) -> Res<Option<Value>> {
    let (obj, idx, kind) = match &vm.obj(it).kind {
        Kind::CollIter { obj, next, kind, set: s } if *s == set => (*obj, *next, *kind),
        _ => return vm.type_error("next method called on incompatible receiver"),
    };
    let Some(o) = obj else { return Ok(None) };
    if let Some((after, k, v)) = next_entry(vm, o, idx) {
        if let Some(Object { kind: Kind::CollIter { next, .. }, .. }) = vm.obj_mut(it) {
            *next = after;
        }
        return Ok(Some(match kind {
            0 => k,
            1 => v,
            _ => Value::Obj(vm.new_array(alloc::vec![k, v])),
        }));
    }
    if let Some(Object { kind: Kind::CollIter { obj, .. }, .. }) = vm.obj_mut(it) {
        *obj = None;
    }
    Ok(None)
}

pub fn map_iter_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    iter_next(vm, t, false)
}

pub fn set_iter_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    iter_next(vm, t, true)
}

/// Map.groupBy(items, callback).
pub fn map_group_by(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let items = arg(args, 0);
    let cb = arg(args, 1);
    if items.is_nullish() {
        return vm.type_error("Map.groupBy called on null or undefined");
    }
    if !vm.is_callable(&cb) {
        return vm.type_error("callback is not a function");
    }
    let mp = vm.intr.map_proto;
    let m = vm.alloc(Object::new(mp, Kind::Map(Box::default())));
    let (it, next) = vm.get_iterator(&items)?;
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(m));
    vm.roots.push(it.clone());
    vm.roots.push(next.clone());
    let r: Res<()> = (|| {
        let mut k = 0.0;
        loop {
            let Some(v) = vm.iter_step(&it, &next)? else { return Ok(()) };
            let key = match vm.call(&cb, Value::Undefined, &[v.clone(), Value::Num(k)]) {
                Ok(x) => canon(x),
                Err(e) => {
                    if vm.fatal.is_none() {
                        let _ = vm.iter_close(&it);
                    }
                    return Err(e);
                }
            };
            let group = match find(vm, m, &key) {
                Some(i) => map_get_at(vm, m, i),
                None => {
                    let a = Value::Obj(vm.new_array(Vec::new()));
                    map_set(vm, m, key, a.clone());
                    a
                }
            };
            if let Value::Obj(a) = group {
                let n = vm.array_len(a);
                vm.create_data(a, PropKey::from_str(&crate::value::number_to_string(n)), v)?;
            }
            k += 1.0;
        }
    })();
    vm.roots.truncate(base);
    r?;
    Ok(Value::Obj(m))
}

// ---------------------------------------------------------------------- Set.prototype

pub fn set_add_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.add")?;
    set_add(vm, o, arg(args, 0));
    Ok(t)
}

pub fn set_has(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.has")?;
    Ok(Value::Bool(find(vm, o, &arg(args, 0)).is_some()))
}

pub fn set_delete(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.delete")?;
    Ok(Value::Bool(match find(vm, o, &arg(args, 0)) {
        Some(i) => {
            remove_at(vm, o, i);
            true
        }
        None => false,
    }))
}

pub fn set_clear(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.clear")?;
    clear(vm, o);
    Ok(Value::Undefined)
}

pub fn set_size(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "get Set.prototype.size")?;
    Ok(Value::Num(size(vm, o) as f64))
}

pub fn set_for_each(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    for_each(vm, t, args, C::Set, "Set.prototype.forEach")
}

pub fn set_values(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.values")?;
    Ok(make_iter(vm, o, 1, true))
}

pub fn set_entries(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.entries")?;
    Ok(make_iter(vm, o, 2, true))
}

/// A Set Record (GetSetRecord): size, has, keys of a set-like object.
struct SetRec {
    obj: Value,
    size: f64,
    has: Value,
    keys: Value,
}

fn get_set_record(vm: &mut Vm, v: &Value) -> Res<SetRec> {
    let Value::Obj(o) = v else { return vm.type_error("set-like argument is not an object") };
    let raw = vm.get(*o, &vm.key("size"))?;
    let num = vm.to_number(&raw)?;
    if num.is_nan() {
        return vm.type_error("set-like size is NaN");
    }
    let size = vm.to_integer_or_infinity(&Value::Num(num))?;
    if size < 0.0 {
        return vm.throw("RangeError", "set-like size is negative");
    }
    let has = vm.get(*o, &vm.key("has"))?;
    if !vm.is_callable(&has) {
        return vm.type_error("set-like has is not a function");
    }
    let keys = vm.get(*o, &vm.key("keys"))?;
    if !vm.is_callable(&keys) {
        return vm.type_error("set-like keys is not a function");
    }
    Ok(SetRec { obj: v.clone(), size, has, keys })
}

fn rec_has(vm: &mut Vm, r: &SetRec, v: &Value) -> Res<bool> {
    let x = vm.call(&r.has, r.obj.clone(), &[v.clone()])?;
    Ok(vm.to_boolean(&x))
}

/// GetIteratorFromMethod(obj, keys) as a (iterator, next) pair.
fn rec_keys(vm: &mut Vm, r: &SetRec) -> Res<(Value, Value)> {
    let it = vm.call(&r.keys, r.obj.clone(), &[])?;
    let Value::Obj(io) = it else { return vm.type_error("keys() result is not an object") };
    let next = vm.get(io, &vm.key("next"))?;
    Ok((it, next))
}

/// IteratorStepValue without the `done` caching of the language-level loops.
fn step(vm: &mut Vm, it: &Value, next: &Value) -> Res<Option<Value>> {
    let r = vm.call(next, it.clone(), &[])?;
    let Value::Obj(ro) = r else { return vm.type_error("iterator result is not an object") };
    let done = vm.get(ro, &vm.key("done"))?;
    if vm.to_boolean(&done) {
        return Ok(None);
    }
    Ok(Some(vm.get(ro, &vm.key("value"))?))
}

fn new_set_from(vm: &mut Vm, items: Coll<Value>) -> Value {
    let sp = vm.intr.set_proto;
    Value::Obj(vm.alloc(Object::new(sp, Kind::Set(Box::new(items)))))
}

/// A copy of a Set's values, without holes.
fn set_items(vm: &Vm, o: ObjId) -> Coll<Value> {
    let mut out = Coll::default();
    if let Kind::Set(s) = &vm.obj(o).kind {
        for v in s.iter() {
            out.push(hash_key(v), v.clone());
        }
    }
    out
}

/// Adds a (canonical) value to a list of values unless it is there.
fn add_new(vm: &Vm, c: &mut Coll<Value>, v: Value) {
    let h = hash_key(&v);
    if c.index.find(h, |i| c.get(i).is_some_and(|x| same_value_zero(vm, x, &v))).is_none() {
        c.push(h, v);
    }
}

fn with_roots<T>(vm: &mut Vm, vals: &[Value], f: impl FnOnce(&mut Vm) -> Res<T>) -> Res<T> {
    let base = vm.roots.len();
    vm.roots.extend(vals.iter().cloned());
    let r = f(vm);
    vm.roots.truncate(base);
    r
}

pub fn set_union(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.union")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    let (it, next) = rec_keys(vm, &r)?;
    let mut items = set_items(vm, o);
    with_roots(vm, &[it.clone(), next.clone(), r.obj.clone()], |vm| {
        while let Some(v) = step(vm, &it, &next)? {
            add_new(vm, &mut items, canon(v));
        }
        Ok(())
    })?;
    Ok(new_set_from(vm, items))
}

pub fn set_intersection(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.intersection")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    let mut out: Coll<Value> = Coll::default();
    with_roots(vm, &[r.obj.clone(), t.clone()], |vm| {
        if size(vm, o) as f64 <= r.size {
            let mut i = 0;
            while let Some((next, e, _)) = next_entry(vm, o, i) {
                i = next;
                if rec_has(vm, &r, &e)? {
                    add_new(vm, &mut out, e);
                }
            }
        } else {
            let (it, next) = rec_keys(vm, &r)?;
            vm.roots.push(it.clone());
            vm.roots.push(next.clone());
            while let Some(v) = step(vm, &it, &next)? {
                let v = canon(v);
                if find(vm, o, &v).is_some() {
                    add_new(vm, &mut out, v);
                }
            }
        }
        Ok(())
    })?;
    Ok(new_set_from(vm, out))
}

pub fn set_difference(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.difference")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    let result = new_set_from(vm, set_items(vm, o));
    let Value::Obj(ro) = result else { return Ok(result) };
    with_roots(vm, &[r.obj.clone(), result.clone()], |vm| {
        if size(vm, o) as f64 <= r.size {
            // (Over the copy: `has` may change the set itself.)
            let mut i = 0;
            while let Some((next, e, _)) = next_entry(vm, ro, i) {
                i = next;
                if rec_has(vm, &r, &e)? {
                    if let Some(j) = find(vm, ro, &e) {
                        remove_at(vm, ro, j);
                    }
                }
            }
        } else {
            let (it, next) = rec_keys(vm, &r)?;
            vm.roots.push(it.clone());
            vm.roots.push(next.clone());
            while let Some(v) = step(vm, &it, &next)? {
                if let Some(j) = find(vm, ro, &canon(v)) {
                    remove_at(vm, ro, j);
                }
            }
        }
        Ok(())
    })?;
    compact(vm, ro);
    Ok(result)
}

fn compact(vm: &mut Vm, o: ObjId) {
    let items = set_items(vm, o);
    if let Some(Object { kind: Kind::Set(s), .. }) = vm.obj_mut(o) {
        **s = items;
    }
}

pub fn set_symmetric_difference(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.symmetricDifference")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    let (it, next) = rec_keys(vm, &r)?;
    let result = new_set_from(vm, set_items(vm, o));
    let Value::Obj(ro) = result else { return Ok(result) };
    with_roots(vm, &[it.clone(), next.clone(), result.clone()], |vm| {
        while let Some(v) = step(vm, &it, &next)? {
            let v = canon(v);
            let in_this = find(vm, o, &v).is_some();
            match find(vm, ro, &v) {
                Some(j) if in_this => remove_at(vm, ro, j),
                None if !in_this => set_add(vm, ro, v),
                _ => {}
            }
        }
        Ok(())
    })?;
    compact(vm, ro);
    Ok(result)
}

pub fn set_is_subset_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.isSubsetOf")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    if size(vm, o) as f64 > r.size {
        return Ok(Value::Bool(false));
    }
    with_roots(vm, &[r.obj.clone()], |vm| {
        let mut i = 0;
        while let Some((next, e, _)) = next_entry(vm, o, i) {
            i = next;
            if !rec_has(vm, &r, &e)? {
                return Ok(Value::Bool(false));
            }
        }
        Ok(Value::Bool(true))
    })
}

pub fn set_is_superset_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.isSupersetOf")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    if (size(vm, o) as f64) < r.size {
        return Ok(Value::Bool(false));
    }
    let (it, next) = rec_keys(vm, &r)?;
    with_roots(vm, &[it.clone(), next.clone()], |vm| {
        while let Some(v) = step(vm, &it, &next)? {
            if find(vm, o, &v).is_none() {
                vm.iter_close(&it)?;
                return Ok(Value::Bool(false));
            }
        }
        Ok(Value::Bool(true))
    })
}

pub fn set_is_disjoint_from(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::Set, "Set.prototype.isDisjointFrom")?;
    let r = get_set_record(vm, &arg(args, 0))?;
    with_roots(vm, &[r.obj.clone()], |vm| {
        if size(vm, o) as f64 <= r.size {
            let mut i = 0;
            while let Some((next, e, _)) = next_entry(vm, o, i) {
                i = next;
                if rec_has(vm, &r, &e)? {
                    return Ok(Value::Bool(false));
                }
            }
        } else {
            let (it, next) = rec_keys(vm, &r)?;
            vm.roots.push(it.clone());
            vm.roots.push(next.clone());
            while let Some(v) = step(vm, &it, &next)? {
                if find(vm, o, &v).is_some() {
                    vm.iter_close(&it)?;
                    return Ok(Value::Bool(false));
                }
            }
        }
        Ok(Value::Bool(true))
    })
}

// ---------------------------------------------------------------------- WeakMap / WeakSet

pub fn weakmap_get(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakMap, "WeakMap.prototype.get")?;
    Ok(match find(vm, o, &arg(args, 0)) {
        Some(i) => map_get_at(vm, o, i),
        None => Value::Undefined,
    })
}

pub fn weakmap_set(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakMap, "WeakMap.prototype.set")?;
    let k = arg(args, 0);
    if !can_be_held_weakly(vm, &k) {
        return vm.type_error("Invalid value used as weak map key");
    }
    map_set(vm, o, k, arg(args, 1));
    Ok(t)
}

pub fn weakmap_has(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakMap, "WeakMap.prototype.has")?;
    Ok(Value::Bool(find(vm, o, &arg(args, 0)).is_some()))
}

pub fn weakmap_delete(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakMap, "WeakMap.prototype.delete")?;
    Ok(Value::Bool(match find(vm, o, &arg(args, 0)) {
        Some(i) => {
            remove_at(vm, o, i);
            true
        }
        None => false,
    }))
}

pub fn weakset_add(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakSet, "WeakSet.prototype.add")?;
    let v = arg(args, 0);
    if !can_be_held_weakly(vm, &v) {
        return vm.type_error("Invalid value used in weak set");
    }
    set_add(vm, o, v);
    Ok(t)
}

pub fn weakset_has(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakSet, "WeakSet.prototype.has")?;
    Ok(Value::Bool(find(vm, o, &arg(args, 0)).is_some()))
}

pub fn weakset_delete(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_coll(vm, &t, C::WeakSet, "WeakSet.prototype.delete")?;
    Ok(Value::Bool(match find(vm, o, &arg(args, 0)) {
        Some(i) => {
            remove_at(vm, o, i);
            true
        }
        None => false,
    }))
}

// ---------------------------------------------------------------------- WeakRef / FinalizationRegistry (26)

pub fn weakref_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor WeakRef requires 'new'") };
    let target = arg(args, 0);
    if !can_be_held_weakly(vm, &target) {
        return vm.type_error("WeakRef: invalid target");
    }
    if let Value::Obj(o) = &target {
        vm.kept.insert(*o);
    }
    let d = vm.intr.weakref_proto;
    let proto = vm.proto_from_ctor(nt, d)?;
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::WeakRef(target)))))
}

pub fn weakref_deref(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(o) = t {
        if let Kind::WeakRef(v) = &vm.obj(o).kind {
            let v = v.clone();
            if let Value::Obj(o) = &v {
                vm.kept.insert(*o);
            }
            return Ok(v);
        }
    }
    vm.type_error("WeakRef.prototype.deref called on incompatible receiver")
}

pub fn finreg_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else { return vm.type_error("Constructor FinalizationRegistry requires 'new'") };
    let cleanup = arg(args, 0);
    if !vm.is_callable(&cleanup) {
        return vm.type_error("FinalizationRegistry: cleanup must be callable");
    }
    let d = vm.intr.finreg_proto;
    let proto = vm.proto_from_ctor(nt, d)?;
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::FinReg { cleanup, cells: Box::default() }))))
}

fn this_finreg(vm: &mut Vm, t: &Value, name: &str) -> Res<ObjId> {
    if let Value::Obj(o) = t {
        if matches!(vm.obj(*o).kind, Kind::FinReg { .. }) {
            return Ok(*o);
        }
    }
    let m = alloc::format!("Method {name} called on incompatible receiver {}", vm.shown(t));
    vm.type_error(&m)
}

pub fn finreg_register(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_finreg(vm, &t, "FinalizationRegistry.prototype.register")?;
    let target = arg(args, 0);
    let held = arg(args, 1);
    let token = arg(args, 2);
    if !can_be_held_weakly(vm, &target) {
        return vm.type_error("FinalizationRegistry.prototype.register: invalid target");
    }
    if vm.same_value(&target, &held) {
        return vm.type_error("FinalizationRegistry.prototype.register: target and holdings must not be same");
    }
    if !can_be_held_weakly(vm, &token) && !token.is_undefined() {
        return vm.type_error("FinalizationRegistry.prototype.register: invalid unregister token");
    }
    if let Some(Object { kind: Kind::FinReg { cells, .. }, .. }) = vm.obj_mut(o) {
        cells.push((target, held, token));
    }
    Ok(Value::Undefined)
}

pub fn finreg_unregister(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = this_finreg(vm, &t, "FinalizationRegistry.prototype.unregister")?;
    let token = arg(args, 0);
    if !can_be_held_weakly(vm, &token) {
        return vm.type_error("FinalizationRegistry.prototype.unregister: invalid unregister token");
    }
    let cells = match &vm.obj(o).kind {
        Kind::FinReg { cells, .. } => cells.to_vec(),
        _ => Vec::new(),
    };
    let keep: Vec<(Value, Value, Value)> = cells.iter().filter(|c| !vm.same_value(&c.2, &token)).cloned().collect();
    let removed = keep.len() != cells.len();
    if let Some(Object { kind: Kind::FinReg { cells, .. }, .. }) = vm.obj_mut(o) {
        **cells = keep;
    }
    Ok(Value::Bool(removed))
}

// ---------------------------------------------------------------------- getOrInsert (proposal "upsert", tested by test262)

fn get_or_insert(vm: &mut Vm, t: Value, args: &[Value], which: C, computed: bool, name: &str) -> Res<Value> {
    let o = this_coll(vm, &t, which, name)?;
    let key = arg(args, 0);
    if which == C::WeakMap && !can_be_held_weakly(vm, &key) {
        return vm.type_error("Invalid value used as weak map key");
    }
    let cb = arg(args, 1);
    if computed && !vm.is_callable(&cb) {
        return vm.type_error("callback is not a function");
    }
    let key = canon(key);
    if let Some(i) = find(vm, o, &key) {
        return Ok(map_get_at(vm, o, i));
    }
    let v = if computed { vm.call(&cb, Value::Undefined, &[key.clone()])? } else { cb };
    map_set(vm, o, key, v.clone());
    Ok(v)
}

pub fn map_get_or_insert(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    get_or_insert(vm, t, args, C::Map, false, "Map.prototype.getOrInsert")
}

pub fn map_get_or_insert_computed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    get_or_insert(vm, t, args, C::Map, true, "Map.prototype.getOrInsertComputed")
}

pub fn weakmap_get_or_insert(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    get_or_insert(vm, t, args, C::WeakMap, false, "WeakMap.prototype.getOrInsert")
}

pub fn weakmap_get_or_insert_computed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    get_or_insert(vm, t, args, C::WeakMap, true, "WeakMap.prototype.getOrInsertComputed")
}
