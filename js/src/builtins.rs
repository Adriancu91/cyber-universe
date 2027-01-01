//! The standard built-in objects (ECMA-262 clauses 19-28), part 1: the global object, Object, Function, the
//! error constructors, Array, String, Number, Boolean, Symbol, Math (in part), and the iterator prototypes.

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use crate::math::FloatExt;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

pub fn method(vm: &mut Vm, o: ObjId, name: &'static str, len: u32, f: NativeFn) -> ObjId {
    // The name found by its address, once for the function and its key (part 305).
    let s = vm.static_atom(name);
    let m = vm.make_native_named(s.clone(), len, f, false);
    let k = PropKey::Str(s);
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(k, Prop::data(Value::Obj(m), true, false, true));
    }
    m
}

/// `method`, for a name made at run time.
pub fn method_dyn(vm: &mut Vm, o: ObjId, name: &str, len: u32, f: NativeFn) -> ObjId {
    let m = vm.make_native(name, len, f, false);
    let k = vm.atom_key(name);
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(k, Prop::data(Value::Obj(m), true, false, true));
    }
    m
}

fn sym_method(vm: &mut Vm, o: ObjId, sym: SymId, name: &str, len: u32, f: NativeFn) -> ObjId {
    let m = vm.make_native(name, len, f, false);
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(PropKey::Sym(sym), Prop::data(Value::Obj(m), true, false, true));
    }
    m
}

fn value_prop(vm: &mut Vm, o: ObjId, name: &'static str, v: Value, w: bool, e: bool, c: bool) {
    let k = PropKey::Str(vm.static_atom(name));
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(k, Prop::data(v, w, e, c));
    }
}

fn value_prop_sym(vm: &mut Vm, o: ObjId, sym: SymId, v: Value) {
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(PropKey::Sym(sym), Prop::data(v, true, false, true));
    }
}

fn getter(vm: &mut Vm, o: ObjId, key: PropKey, name: &str, f: NativeFn) {
    let g = vm.make_native(name, 0, f, false);
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(key, Prop { slot: Slot::Accessor { get: Some(g), set: None }, writable: false, enumerable: false, configurable: true });
    }
}

/// A constructor function with its prototype object linked both ways.
fn ctor(vm: &mut Vm, name: &'static str, len: u32, f: NativeFn, proto: ObjId) -> ObjId {
    let c = vm.make_native(name, len, f, true);
    value_prop(vm, c, "prototype", Value::Obj(proto), false, false, false);
    value_prop(vm, proto, "constructor", Value::Obj(c), true, false, true);
    let g = vm.global;
    value_prop(vm, g, name, Value::Obj(c), true, false, true);
    c
}

pub fn setup(vm: &mut Vm) {
    let object_proto = vm.alloc(Object::new(None, Kind::Ordinary));
    vm.intr.object_proto = Some(object_proto);
    let function_proto = vm.alloc(Object::new(Some(object_proto), Kind::Native { f: fn_proto_call, ctor: false, data: Value::Undefined, name: None, length: 0 }));
    vm.intr.function_proto = Some(function_proto);
    value_prop(vm, function_proto, "length", Value::Num(0.0), false, false, true);
    value_prop(vm, function_proto, "name", Value::str(""), false, false, true);
    let global = vm.alloc(Object::new(Some(object_proto), Kind::Ordinary));
    vm.global = global;

    // Global values.
    value_prop(vm, global, "globalThis", Value::Obj(global), true, false, true);
    value_prop(vm, global, "NaN", Value::Num(f64::NAN), false, false, false);
    value_prop(vm, global, "Infinity", Value::Num(f64::INFINITY), false, false, false);
    value_prop(vm, global, "undefined", Value::Undefined, false, false, false);
    method(vm, global, "print", 1, global_print);
    method(vm, global, "isNaN", 1, global_is_nan);
    method(vm, global, "isFinite", 1, global_is_finite);
    method(vm, global, "parseFloat", 1, global_parse_float);
    method(vm, global, "parseInt", 2, global_parse_int);
    let ev = method(vm, global, "eval", 1, global_eval);
    vm.intr.eval = Some(ev);

    // %ThrowTypeError%
    let tte = vm.make_native("", 0, throw_type_error, false);
    vm.unbare(tte);
    if let Some(o) = vm.obj_mut(tte) {
        o.extensible = false;
        if let Some(p) = o.props.get_mut(&PropKey::from_str("length")) {
            p.configurable = false;
        }
        if let Some(p) = o.props.get_mut(&PropKey::from_str("name")) {
            p.configurable = false;
        }
    }
    vm.intr.throw_type_error = Some(tte);

    // Object
    let object_ctor = ctor(vm, "Object", 1, object_construct, object_proto);
    for (n, l, f) in [
        ("hasOwnProperty", 1, obj_has_own as NativeFn),
        ("isPrototypeOf", 1, obj_is_prototype_of),
        ("propertyIsEnumerable", 1, obj_property_is_enumerable),
        ("toString", 0, obj_to_string),
        ("toLocaleString", 0, obj_to_locale_string),
        ("valueOf", 0, obj_value_of),
    ] {
        method(vm, object_proto, n, l, f);
    }
    for (n, l, f) in [
        ("getPrototypeOf", 1, object_get_prototype_of as NativeFn),
        ("setPrototypeOf", 2, object_set_prototype_of),
        ("create", 2, object_create),
        ("defineProperty", 3, object_define_property),
        ("defineProperties", 2, object_define_properties),
        ("getOwnPropertyDescriptor", 2, object_get_own_property_descriptor),
        ("getOwnPropertyDescriptors", 1, object_get_own_property_descriptors),
        ("getOwnPropertyNames", 1, object_get_own_property_names),
        ("getOwnPropertySymbols", 1, object_get_own_property_symbols),
        ("keys", 1, object_keys),
        ("values", 1, object_values),
        ("entries", 1, object_entries),
        ("freeze", 1, object_freeze),
        ("isFrozen", 1, object_is_frozen),
        ("seal", 1, object_seal),
        ("isSealed", 1, object_is_sealed),
        ("preventExtensions", 1, object_prevent_extensions),
        ("isExtensible", 1, object_is_extensible),
        ("is", 2, object_is),
        ("assign", 2, object_assign),
        ("hasOwn", 2, object_has_own),
        ("fromEntries", 1, object_from_entries),
    ] {
        method(vm, object_ctor, n, l, f);
    }
    getter_setter_proto(vm, object_proto);

    // Function
    ctor(vm, "Function", 1, function_construct, function_proto);
    method(vm, function_proto, "call", 1, fn_call);
    method(vm, function_proto, "apply", 2, fn_apply);
    method(vm, function_proto, "bind", 1, fn_bind);
    method(vm, function_proto, "toString", 0, fn_to_string);
    let hi = vm.wk.has_instance;
    let m = sym_method(vm, function_proto, hi, "[Symbol.hasInstance]", 1, fn_has_instance);
    if let Some(o) = vm.obj_mut(function_proto) {
        if let Some(p) = o.props.get_mut(&PropKey::Sym(hi)) {
            p.writable = false;
            p.configurable = false;
        }
    }
    let _ = m;
    // Restricted `caller` / `arguments` accessors.
    for n in ["caller", "arguments"] {
        if let Some(o) = vm.obj_mut(function_proto) {
            o.props.insert(PropKey::from_str(n), Prop { slot: Slot::Accessor { get: Some(tte), set: Some(tte) }, writable: false, enumerable: false, configurable: true });
        }
    }

    // Errors
    let error_proto = vm.new_object(Some(object_proto));
    vm.intr.error_proto = Some(error_proto);
    let error_ctor = ctor(vm, "Error", 1, error_construct, error_proto);
    value_prop(vm, error_proto, "name", Value::str("Error"), true, false, true);
    value_prop(vm, error_proto, "message", Value::str(""), true, false, true);
    method(vm, error_proto, "toString", 0, error_to_string);
    vm.intr.errors.push(("Error".into(), error_ctor, error_proto));
    for name in ["TypeError", "RangeError", "ReferenceError", "SyntaxError", "EvalError", "URIError"] {
        let p = vm.new_object(Some(error_proto));
        let c = ctor(vm, name, 1, error_construct, p);
        if let Some(o) = vm.obj_mut(c) {
            o.proto = Some(error_ctor);
        }
        value_prop(vm, p, "name", Value::str(name), true, false, true);
        value_prop(vm, p, "message", Value::str(""), true, false, true);
        vm.intr.errors.push((name.into(), c, p));
    }

    // SuppressedError (explicit resource management, 20.5.8)
    {
        let p = vm.new_object(Some(error_proto));
        let c = ctor(vm, "SuppressedError", 3, suppressed_error_construct, p);
        if let Some(o) = vm.obj_mut(c) {
            o.proto = Some(error_ctor);
        }
        value_prop(vm, p, "name", Value::str("SuppressedError"), true, false, true);
        value_prop(vm, p, "message", Value::str(""), true, false, true);
        vm.intr.errors.push(("SuppressedError".into(), c, p));
    }

    // AggregateError (20.5.7)
    {
        let p = vm.new_object(Some(error_proto));
        let c = ctor(vm, "AggregateError", 2, aggregate_error_construct, p);
        if let Some(o) = vm.obj_mut(c) {
            o.proto = Some(error_ctor);
        }
        value_prop(vm, p, "name", Value::str("AggregateError"), true, false, true);
        value_prop(vm, p, "message", Value::str(""), true, false, true);
        vm.intr.errors.push(("AggregateError".into(), c, p));
    }

    // Symbol
    let symbol_proto = vm.new_object(Some(object_proto));
    vm.intr.symbol_proto = Some(symbol_proto);
    let symbol_ctor = ctor(vm, "Symbol", 0, symbol_construct, symbol_proto);
    let wk = [
        ("iterator", vm.wk.iterator),
        ("asyncIterator", vm.wk.async_iterator),
        ("hasInstance", vm.wk.has_instance),
        ("toPrimitive", vm.wk.to_primitive),
        ("toStringTag", vm.wk.to_string_tag),
        ("unscopables", vm.wk.unscopables),
        ("species", vm.wk.species),
        ("isConcatSpreadable", vm.wk.is_concat_spreadable),
        ("match", vm.wk.match_),
        ("matchAll", vm.wk.match_all),
        ("replace", vm.wk.replace),
        ("search", vm.wk.search),
        ("split", vm.wk.split),
        ("dispose", vm.wk.dispose),
        ("asyncDispose", vm.wk.async_dispose),
    ];
    for (n, s) in wk {
        value_prop(vm, symbol_ctor, n, Value::Sym(s), false, false, false);
    }
    method(vm, symbol_ctor, "for", 1, symbol_for);
    method(vm, symbol_ctor, "keyFor", 1, symbol_key_for);
    method(vm, symbol_proto, "toString", 0, symbol_to_string);
    method(vm, symbol_proto, "valueOf", 0, symbol_value_of);
    getter(vm, symbol_proto, PropKey::from_str("description"), "get description", symbol_description);
    let tp = vm.wk.to_primitive;
    let m = sym_method(vm, symbol_proto, tp, "[Symbol.toPrimitive]", 1, symbol_value_of);
    let _ = m;
    if let Some(o) = vm.obj_mut(symbol_proto) {
        if let Some(p) = o.props.get_mut(&PropKey::Sym(tp)) {
            p.writable = false;
        }
    }
    let tag = vm.wk.to_string_tag;
    if let Some(o) = vm.obj_mut(symbol_proto) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Symbol"), false, false, true));
    }

    // Iterator prototypes
    let iterator_proto = vm.new_object(Some(object_proto));
    vm.intr.iterator_proto = Some(iterator_proto);
    let it_sym = vm.wk.iterator;
    sym_method(vm, iterator_proto, it_sym, "[Symbol.iterator]", 0, return_this);
    let array_iter_proto = vm.new_object(Some(iterator_proto));
    vm.intr.array_iter_proto = Some(array_iter_proto);
    method(vm, array_iter_proto, "next", 0, array_iter_next);
    if let Some(o) = vm.obj_mut(array_iter_proto) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Array Iterator"), false, false, true));
    }

    // Generators (27.3, 27.5)
    let generator_proto = vm.new_object(Some(iterator_proto));
    vm.intr.generator_proto = Some(generator_proto);
    method(vm, generator_proto, "next", 1, generator_next);
    method(vm, generator_proto, "return", 1, generator_return);
    method(vm, generator_proto, "throw", 1, generator_throw);
    if let Some(o) = vm.obj_mut(generator_proto) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Generator"), false, false, true));
    }
    let gen_fn_proto = vm.new_object(Some(function_proto));
    vm.intr.generator_function_proto = Some(gen_fn_proto);
    value_prop(vm, gen_fn_proto, "prototype", Value::Obj(generator_proto), false, false, true);
    value_prop(vm, generator_proto, "constructor", Value::Obj(gen_fn_proto), false, false, true);
    if let Some(o) = vm.obj_mut(gen_fn_proto) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("GeneratorFunction"), false, false, true));
    }
    let function_ctor = match vm.get(vm.global, &vm.key("Function")) {
        Ok(Value::Obj(f)) => Some(f),
        _ => None,
    };
    let gen_fn_ctor = vm.make_native("GeneratorFunction", 1, generator_function_construct, true);
    if let Some(o) = vm.obj_mut(gen_fn_ctor) {
        o.proto = function_ctor;
    }
    value_prop(vm, gen_fn_ctor, "prototype", Value::Obj(gen_fn_proto), false, false, false);
    value_prop(vm, gen_fn_proto, "constructor", Value::Obj(gen_fn_ctor), false, false, true);

    // Promise (27.2)
    {
        use crate::promise as pr;
        let promise_proto = vm.new_object(Some(object_proto));
        vm.intr.promise_proto = Some(promise_proto);
        let pc = ctor(vm, "Promise", 1, pr::promise_construct, promise_proto);
        vm.intr.promise_ctor = Some(pc);
        method(vm, promise_proto, "then", 2, pr::promise_then);
        method(vm, promise_proto, "catch", 1, pr::promise_catch);
        method(vm, promise_proto, "finally", 1, pr::promise_finally);
        if let Some(o) = vm.obj_mut(promise_proto) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Promise"), false, false, true));
        }
        for (n, l, f) in [
            ("all", 1, pr::promise_all as NativeFn),
            ("allSettled", 1, pr::promise_all_settled),
            ("allKeyed", 1, pr::promise_all_keyed),
            ("allSettledKeyed", 1, pr::promise_all_settled_keyed),
            ("any", 1, pr::promise_any),
            ("race", 1, pr::promise_race),
            ("reject", 1, pr::promise_reject_static),
            ("resolve", 1, pr::promise_resolve_static),
            ("try", 1, pr::promise_try),
            ("withResolvers", 0, pr::promise_with_resolvers),
        ] {
            method(vm, pc, n, l, f);
        }
        let sp = vm.wk.species;
        getter(vm, pc, PropKey::Sym(sp), "get [Symbol.species]", return_this);
    }
    // AsyncFunction (27.7)
    {
        let afp = vm.new_object(Some(function_proto));
        vm.intr.async_function_proto = Some(afp);
        if let Some(o) = vm.obj_mut(afp) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("AsyncFunction"), false, false, true));
        }
        let function_ctor = match vm.get(vm.global, &vm.key("Function")) {
            Ok(Value::Obj(f)) => Some(f),
            _ => None,
        };
        let afc = vm.make_native("AsyncFunction", 1, async_function_construct, true);
        if let Some(o) = vm.obj_mut(afc) {
            o.proto = function_ctor;
        }
        value_prop(vm, afc, "prototype", Value::Obj(afp), false, false, false);
        value_prop(vm, afp, "constructor", Value::Obj(afc), false, false, true);

        // %AsyncIteratorPrototype%, async generators (27.1.3, 27.4, 27.6), %AsyncFromSyncIteratorPrototype%
        use crate::promise as pr;
        let aip = vm.new_object(Some(object_proto));
        vm.intr.async_iterator_proto = Some(aip);
        let ai = vm.wk.async_iterator;
        sym_method(vm, aip, ai, "[Symbol.asyncIterator]", 0, return_this);
        let agp = vm.new_object(Some(aip));
        vm.intr.async_generator_proto = Some(agp);
        method(vm, agp, "next", 1, pr::async_gen_next);
        method(vm, agp, "return", 1, pr::async_gen_return);
        method(vm, agp, "throw", 1, pr::async_gen_throw);
        if let Some(o) = vm.obj_mut(agp) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("AsyncGenerator"), false, false, true));
        }
        let agfp = vm.new_object(Some(function_proto));
        vm.intr.async_generator_function_proto = Some(agfp);
        value_prop(vm, agfp, "prototype", Value::Obj(agp), false, false, true);
        value_prop(vm, agp, "constructor", Value::Obj(agfp), false, false, true);
        if let Some(o) = vm.obj_mut(agfp) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("AsyncGeneratorFunction"), false, false, true));
        }
        let agfc = vm.make_native("AsyncGeneratorFunction", 1, async_generator_function_construct, true);
        if let Some(o) = vm.obj_mut(agfc) {
            o.proto = function_ctor;
        }
        value_prop(vm, agfc, "prototype", Value::Obj(agfp), false, false, false);
        value_prop(vm, agfp, "constructor", Value::Obj(agfc), false, false, true);
        let afs = vm.new_object(Some(aip));
        vm.intr.async_from_sync_proto = Some(afs);
        method(vm, afs, "next", 1, pr::afs_next);
        method(vm, afs, "return", 1, pr::afs_return);
        method(vm, afs, "throw", 1, pr::afs_throw);
    }

    // JSON (25.5)
    {
        let j = vm.new_object(Some(object_proto));
        method(vm, j, "parse", 2, crate::json::json_parse);
        method(vm, j, "stringify", 3, crate::json::json_stringify);
        if let Some(o) = vm.obj_mut(j) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("JSON"), false, false, true));
        }
        let g = vm.global;
        value_prop(vm, g, "JSON", Value::Obj(j), true, false, true);
    }

    // Keyed collections (24) and weak references (26)
    {
        use crate::collections as co;
        let sp = vm.wk.species;
        let itsym = vm.wk.iterator;
        let mk_proto = |vm: &mut Vm, tagname: &str| {
            let p = vm.new_object(Some(object_proto));
            if let Some(o) = vm.obj_mut(p) {
                o.props.insert(PropKey::Sym(tag), Prop::data(Value::str(tagname), false, false, true));
            }
            p
        };
        // Map
        let mp = mk_proto(vm, "Map");
        vm.intr.map_proto = Some(mp);
        let mc = ctor(vm, "Map", 0, co::map_construct, mp);
        getter(vm, mc, PropKey::Sym(sp), "get [Symbol.species]", return_this);
        method(vm, mc, "groupBy", 2, co::map_group_by);
        for (n, l, f) in [
            ("get", 1, co::map_get as NativeFn),
            ("set", 2, co::map_set_m),
            ("has", 1, co::map_has),
            ("delete", 1, co::map_delete),
            ("clear", 0, co::map_clear),
            ("forEach", 1, co::map_for_each),
            ("keys", 0, co::map_keys),
            ("values", 0, co::map_values),
            ("getOrInsert", 2, co::map_get_or_insert),
            ("getOrInsertComputed", 2, co::map_get_or_insert_computed),
        ] {
            method(vm, mp, n, l, f);
        }
        let entries = method(vm, mp, "entries", 0, co::map_entries);
        value_prop_sym(vm, mp, itsym, Value::Obj(entries));
        getter(vm, mp, PropKey::from_str("size"), "get size", co::map_size);
        let mip = vm.new_object(Some(iterator_proto));
        vm.intr.map_iter_proto = Some(mip);
        method(vm, mip, "next", 0, co::map_iter_next);
        if let Some(o) = vm.obj_mut(mip) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Map Iterator"), false, false, true));
        }
        // Set
        let stp = mk_proto(vm, "Set");
        vm.intr.set_proto = Some(stp);
        let sc = ctor(vm, "Set", 0, co::set_construct, stp);
        getter(vm, sc, PropKey::Sym(sp), "get [Symbol.species]", return_this);
        for (n, l, f) in [
            ("add", 1, co::set_add_m as NativeFn),
            ("has", 1, co::set_has),
            ("delete", 1, co::set_delete),
            ("clear", 0, co::set_clear),
            ("forEach", 1, co::set_for_each),
            ("entries", 0, co::set_entries),
            ("union", 1, co::set_union),
            ("intersection", 1, co::set_intersection),
            ("difference", 1, co::set_difference),
            ("symmetricDifference", 1, co::set_symmetric_difference),
            ("isSubsetOf", 1, co::set_is_subset_of),
            ("isSupersetOf", 1, co::set_is_superset_of),
            ("isDisjointFrom", 1, co::set_is_disjoint_from),
        ] {
            method(vm, stp, n, l, f);
        }
        let values = method(vm, stp, "values", 0, co::set_values);
        value_prop(vm, stp, "keys", Value::Obj(values), true, false, true);
        value_prop_sym(vm, stp, itsym, Value::Obj(values));
        getter(vm, stp, PropKey::from_str("size"), "get size", co::set_size);
        let sip = vm.new_object(Some(iterator_proto));
        vm.intr.set_iter_proto = Some(sip);
        method(vm, sip, "next", 0, co::set_iter_next);
        if let Some(o) = vm.obj_mut(sip) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Set Iterator"), false, false, true));
        }
        // WeakMap / WeakSet
        let wmp = mk_proto(vm, "WeakMap");
        vm.intr.weakmap_proto = Some(wmp);
        ctor(vm, "WeakMap", 0, co::weakmap_construct, wmp);
        for (n, l, f) in [("get", 1, co::weakmap_get as NativeFn), ("set", 2, co::weakmap_set), ("has", 1, co::weakmap_has), ("delete", 1, co::weakmap_delete), ("getOrInsert", 2, co::weakmap_get_or_insert), ("getOrInsertComputed", 2, co::weakmap_get_or_insert_computed)] {
            method(vm, wmp, n, l, f);
        }
        let wsp = mk_proto(vm, "WeakSet");
        vm.intr.weakset_proto = Some(wsp);
        ctor(vm, "WeakSet", 0, co::weakset_construct, wsp);
        for (n, l, f) in [("add", 1, co::weakset_add as NativeFn), ("has", 1, co::weakset_has), ("delete", 1, co::weakset_delete)] {
            method(vm, wsp, n, l, f);
        }
        // WeakRef / FinalizationRegistry
        let wrp = mk_proto(vm, "WeakRef");
        vm.intr.weakref_proto = Some(wrp);
        ctor(vm, "WeakRef", 1, co::weakref_construct, wrp);
        method(vm, wrp, "deref", 0, co::weakref_deref);
        let frp = mk_proto(vm, "FinalizationRegistry");
        vm.intr.finreg_proto = Some(frp);
        ctor(vm, "FinalizationRegistry", 1, co::finreg_construct, frp);
        method(vm, frp, "register", 2, co::finreg_register);
        method(vm, frp, "unregister", 1, co::finreg_unregister);
    }

    // Array
    let array_proto = vm.alloc(Object::new(Some(object_proto), Kind::Array(Vec::new())));
    value_prop(vm, array_proto, "length", Value::Num(0.0), true, false, false);
    vm.intr.array_proto = Some(array_proto);
    let array_ctor = ctor(vm, "Array", 1, array_construct, array_proto);
    vm.intr.array_ctor = Some(array_ctor);
    method(vm, array_ctor, "isArray", 1, array_is_array);
    method(vm, array_ctor, "of", 0, array_of);
    method(vm, array_ctor, "from", 1, array_from);
    for (n, l, f) in [
        ("push", 1, array_push as NativeFn),
        ("pop", 0, array_pop),
        ("shift", 0, array_shift),
        ("unshift", 1, array_unshift),
        ("join", 1, array_join),
        ("toString", 0, array_to_string),
        ("slice", 2, array_slice),
        ("splice", 2, array_splice),
        ("concat", 1, array_concat),
        ("indexOf", 1, array_index_of),
        ("lastIndexOf", 1, array_last_index_of),
        ("includes", 1, array_includes),
        ("forEach", 1, array_for_each),
        ("map", 1, array_map),
        ("filter", 1, array_filter),
        ("some", 1, array_some),
        ("every", 1, array_every),
        ("reduce", 1, array_reduce),
        ("reverse", 0, array_reverse),
        ("fill", 1, array_fill),
        ("find", 1, array_find),
        ("findIndex", 1, array_find_index),
        ("keys", 0, array_keys),
        ("entries", 0, array_entries),
        ("sort", 1, array_sort),
        ("reduceRight", 1, array_reduce_right),
        ("copyWithin", 2, array_copy_within),
        ("flat", 0, array_flat),
        ("flatMap", 1, array_flat_map),
        ("findLast", 1, array_find_last),
        ("findLastIndex", 1, array_find_last_index),
        ("at", 1, array_at),
        ("with", 2, array_with),
        ("toReversed", 0, array_to_reversed),
        ("toSorted", 1, array_to_sorted),
        ("toSpliced", 2, array_to_spliced),
    ] {
        method(vm, array_proto, n, l, f);
    }
    {
        // Array.prototype[@@unscopables] (23.1.3.41)
        let u = vm.new_object(None);
        for n in ["at", "copyWithin", "entries", "fill", "find", "findIndex", "findLast", "findLastIndex", "flat", "flatMap", "includes", "keys", "toReversed", "toSorted", "toSpliced", "values"] {
            value_prop(vm, u, n, Value::Bool(true), true, true, true);
        }
        let us = vm.wk.unscopables;
        if let Some(o) = vm.obj_mut(array_proto) {
            o.props.insert(PropKey::Sym(us), Prop::data(Value::Obj(u), false, false, true));
        }
        let sp = vm.wk.species;
        getter(vm, array_ctor, PropKey::Sym(sp), "get [Symbol.species]", return_this);
    }
    let values = method(vm, array_proto, "values", 0, array_values);
    vm.intr.array_values = Some(values);
    if let Some(o) = vm.obj_mut(array_proto) {
        o.props.insert(PropKey::Sym(it_sym), Prop::data(Value::Obj(values), true, false, true));
    }

    // String
    let string_proto = vm.alloc(Object::new(Some(object_proto), Kind::String(JsStr::from_str(""))));
    value_prop(vm, string_proto, "length", Value::Num(0.0), false, false, false);
    vm.intr.string_proto = Some(string_proto);
    let string_ctor = ctor(vm, "String", 1, string_construct, string_proto);
    method(vm, string_ctor, "fromCharCode", 1, string_from_char_code);
    for (n, l, f) in [
        ("toString", 0, string_to_string as NativeFn),
        ("valueOf", 0, string_to_string),
        ("charAt", 1, string_char_at),
        ("charCodeAt", 1, string_char_code_at),
        ("indexOf", 1, string_index_of),
        ("slice", 2, string_slice),
        ("substring", 2, string_substring),
        ("toUpperCase", 0, string_to_upper),
        ("toLowerCase", 0, string_to_lower),
        ("split", 2, string_split),
        ("trim", 0, string_trim),
        ("includes", 1, string_includes),
        ("startsWith", 1, string_starts_with),
        ("endsWith", 1, string_ends_with),
        ("repeat", 1, string_repeat),
    ] {
        method(vm, string_proto, n, l, f);
    }
    sym_method(vm, string_proto, it_sym, "[Symbol.iterator]", 0, string_iterator);
    crate::strings::setup(vm, string_ctor, string_proto);
    {
        // %StringIteratorPrototype% (22.1.5.1)
        let ip = vm.intr.iterator_proto;
        let sip = vm.new_object(ip);
        method(vm, sip, "next", 0, string_iter_next);
        let tag = vm.wk.to_string_tag;
        if let Some(o) = vm.obj_mut(sip) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("String Iterator"), false, false, true));
        }
        vm.intr.string_iter_proto = Some(sip);
    }

    // Number, Boolean
    let number_proto = vm.alloc(Object::new(Some(object_proto), Kind::Number(0.0)));
    vm.intr.number_proto = Some(number_proto);
    let number_ctor = ctor(vm, "Number", 1, number_construct, number_proto);
    method(vm, number_proto, "toString", 1, number_to_string_m);
    method(vm, number_proto, "valueOf", 0, number_value_of);
    method(vm, number_proto, "toFixed", 1, number_to_fixed);
    for (n, v) in [
        ("MAX_SAFE_INTEGER", 9007199254740991.0),
        ("MIN_SAFE_INTEGER", -9007199254740991.0),
        ("EPSILON", f64::EPSILON),
        ("MAX_VALUE", f64::MAX),
        ("MIN_VALUE", 5e-324),
        ("NaN", f64::NAN),
        ("POSITIVE_INFINITY", f64::INFINITY),
        ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
    ] {
        value_prop(vm, number_ctor, n, Value::Num(v), false, false, false);
    }
    method(vm, number_ctor, "isInteger", 1, number_is_integer);
    method(vm, number_ctor, "isNaN", 1, number_is_nan);
    method(vm, number_ctor, "isFinite", 1, number_is_finite);
    method(vm, number_ctor, "isSafeInteger", 1, number_is_safe_integer);
    // Number.parseFloat / Number.parseInt are the global functions themselves.
    for n in ["parseFloat", "parseInt"] {
        let f = vm.obj(global).props.get(&PropKey::from_str(n)).map(|p| p.slot.clone());
        if let Some(Slot::Data(f)) = f {
            value_prop(vm, number_ctor, n, f, true, false, true);
        }
    }
    let boolean_proto = vm.alloc(Object::new(Some(object_proto), Kind::Boolean(false)));
    vm.intr.boolean_proto = Some(boolean_proto);
    ctor(vm, "Boolean", 1, boolean_construct, boolean_proto);
    method(vm, boolean_proto, "toString", 0, boolean_to_string);
    method(vm, boolean_proto, "valueOf", 0, boolean_value_of);

    // BigInt.prototype (the prototype of BigInt values; the BigInt constructor itself comes with J4)
    let bigint_proto = vm.new_object(Some(object_proto));
    vm.intr.bigint_proto = Some(bigint_proto);
    let bigint_ctor = ctor(vm, "BigInt", 1, bigint_construct, bigint_proto);
    method(vm, bigint_ctor, "asIntN", 2, bigint_as_int_n);
    method(vm, bigint_ctor, "asUintN", 2, bigint_as_uint_n);
    method(vm, bigint_proto, "toString", 0, bigint_to_string);
    method(vm, bigint_proto, "toLocaleString", 0, bigint_to_locale_string);
    method(vm, bigint_proto, "valueOf", 0, bigint_value_of);
    if let Some(o) = vm.obj_mut(bigint_proto) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("BigInt"), false, false, true));
    }

    // Math
    let math = vm.new_object(Some(object_proto));
    value_prop(vm, global, "Math", Value::Obj(math), true, false, true);
    if let Some(o) = vm.obj_mut(math) {
        o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Math"), false, false, true));
    }
    for (n, v) in [
        ("PI", core::f64::consts::PI),
        ("E", core::f64::consts::E),
        ("LN2", core::f64::consts::LN_2),
        ("LN10", core::f64::consts::LN_10),
        ("LOG2E", core::f64::consts::LOG2_E),
        ("LOG10E", core::f64::consts::LOG10_E),
        ("SQRT2", core::f64::consts::SQRT_2),
        ("SQRT1_2", core::f64::consts::FRAC_1_SQRT_2),
    ] {
        value_prop(vm, math, n, Value::Num(v), false, false, false);
    }
    for (n, l, f) in [
        ("abs", 1, math_abs as NativeFn),
        ("floor", 1, math_floor),
        ("ceil", 1, math_ceil),
        ("round", 1, math_round),
        ("trunc", 1, math_trunc),
        ("sign", 1, math_sign),
        ("sqrt", 1, math_sqrt),
        ("pow", 2, math_pow),
        ("max", 2, math_max),
        ("min", 2, math_min),
        ("random", 0, math_random),
    ] {
        method(vm, math, n, l, f);
    }

    // Reflect (in part)
    let reflect = vm.new_object(Some(object_proto));
    value_prop(vm, global, "Reflect", Value::Obj(reflect), true, false, true);
    method(vm, reflect, "getPrototypeOf", 1, reflect_get_prototype_of);
    method(vm, reflect, "ownKeys", 1, reflect_own_keys);
    method(vm, reflect, "apply", 3, reflect_apply);
    method(vm, reflect, "construct", 2, reflect_construct);
    method(vm, reflect, "has", 2, reflect_has);
    method(vm, reflect, "defineProperty", 3, reflect_define_property);
    for (n, l, f) in [
        ("deleteProperty", 2, reflect_delete_property as NativeFn),
        ("get", 2, reflect_get),
        ("getOwnPropertyDescriptor", 2, reflect_get_own_property_descriptor),
        ("isExtensible", 1, reflect_is_extensible),
        ("preventExtensions", 1, reflect_prevent_extensions),
        ("set", 3, reflect_set),
        ("setPrototypeOf", 2, reflect_set_prototype_of),
    ] {
        method(vm, reflect, n, l, f);
    }
    {
        let tag = vm.wk.to_string_tag;
        if let Some(o) = vm.obj_mut(reflect) {
            o.props.insert(PropKey::Sym(tag), Prop::data(Value::str("Reflect"), false, false, true));
        }
    }
    method(vm, math, "f16round", 1, crate::typed::math_f16round);
    crate::mathfn::setup(vm, math);
    setup_binary_data(vm);
    crate::date::setup(vm);
    crate::temporal::setup(vm);
    crate::regexp_builtins::setup(vm);
    crate::iterhelpers::setup(vm);
    crate::disposable::setup(vm);
    crate::disposable::setup_async(vm);
    crate::proxy::setup(vm);
    crate::uri::setup(vm);
    crate::extras::setup(vm);
    crate::base64::setup(vm);
    crate::shadow::setup(vm);
    crate::wasm::setup(vm);
    crate::selfhost::setup(vm);
}

fn getter_setter_proto(vm: &mut Vm, object_proto: ObjId) {
    let g = vm.make_native("get __proto__", 0, proto_getter, false);
    let s = vm.make_native("set __proto__", 1, proto_setter, false);
    if let Some(o) = vm.obj_mut(object_proto) {
        o.props.insert(PropKey::from_str("__proto__"), Prop { slot: Slot::Accessor { get: Some(g), set: Some(s) }, writable: false, enumerable: false, configurable: true });
    }
}

// ---------------------------------------------------------------------- globals

fn global_print(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut s = String::new();
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&vm.to_string(a)?.to_rust());
    }
    vm.host.print(&s);
    Ok(Value::Undefined)
}

fn global_is_nan(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.to_number(&arg(args, 0))?.is_nan()))
}

fn global_is_finite(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.to_number(&arg(args, 0))?.is_finite()))
}

fn global_parse_float(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?.to_rust();
    let t = s.trim_start_matches(|c: char| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c));
    // Longest prefix that is a StrDecimalLiteral.
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        let v = if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY };
        return Ok(Value::Num(v));
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i > ds;
    if i < b.len() && b[i] == b'.' {
        let save = i;
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == fs && !digits {
            i = save;
        } else {
            digits = true;
        }
    }
    if !digits {
        return Ok(Value::Num(f64::NAN));
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let save = i;
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let es = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == es {
            i = save;
        }
    }
    let mut txt = String::from(&t[..i]);
    if txt.ends_with('.') {
        txt.push('0');
    }
    let txt = txt.replace("+.", "+0.").replace("-.", "-0.");
    let txt = if txt.starts_with('.') { alloc::format!("0{txt}") } else { txt };
    Ok(Value::Num(txt.parse::<f64>().unwrap_or(f64::NAN)))
}

fn global_parse_int(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?.to_rust();
    let mut radix = crate::value::to_int32(vm.to_number(&arg(args, 1))?);
    let t = s.trim_start_matches(|c: char| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c));
    let (neg, mut t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut strip = true;
    if radix != 0 {
        if !(2..=36).contains(&radix) {
            return Ok(Value::Num(f64::NAN));
        }
        if radix != 16 {
            strip = false;
        }
    } else {
        radix = 10;
    }
    if strip && (t.starts_with("0x") || t.starts_with("0X")) {
        t = &t[2..];
        radix = 16;
    }
    let mut v = 0.0f64;
    let mut any = false;
    for c in t.chars() {
        match c.to_digit(radix as u32) {
            Some(d) => {
                v = v * radix as f64 + d as f64;
                any = true;
            }
            None => break,
        }
    }
    if !any {
        return Ok(Value::Num(f64::NAN));
    }
    if radix == 10 {
        // Exact decimal rounding for long inputs.
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        v = digits.parse::<f64>().unwrap_or(v);
    }
    Ok(Value::Num(if neg { -v } else { v }))
}

fn global_eval(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    match arg(args, 0) {
        Value::Str(s) => {
            vm.may_compile(&s, &[])?;
            vm.eval_global(s.units(), false)
        }
        other => match vm.code_of(&other)? {
            Some(s) => {
                vm.may_compile(&s, &[Value::str("eval"), other])?;
                vm.eval_global(s.units(), false)
            }
            None => Ok(other),
        },
    }
}

fn throw_type_error(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.type_error("'caller', 'callee', and 'arguments' properties may not be accessed")
}

fn return_this(_vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(t)
}

// ---------------------------------------------------------------------- Object

fn object_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    if let Some(nt) = nt {
        let object_ctor = vm.get(vm.global, &vm.key("Object")).ok().and_then(|v| v.as_obj());
        if Some(nt) != object_ctor {
            let dp = vm.intr.object_proto;
            let p = vm.proto_from_ctor(nt, dp)?;
            return Ok(Value::Obj(vm.new_object(p)));
        }
    }
    let v = arg(args, 0);
    if v.is_nullish() {
        return Ok(Value::Obj(vm.plain_object()));
    }
    Ok(Value::Obj(vm.to_object(&v)?))
}

fn obj_has_own(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let k = vm.to_property_key(&arg(args, 0))?;
    let o = vm.to_object(&t)?;
    Ok(Value::Bool(vm.get_own_prop(o, &k)?.is_some()))
}

fn object_has_own(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let k = vm.to_property_key(&arg(args, 1))?;
    Ok(Value::Bool(vm.get_own_prop(o, &k)?.is_some()))
}

fn obj_is_prototype_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(mut v) = arg(args, 0) else { return Ok(Value::Bool(false)) };
    let o = vm.to_object(&t)?;
    while let Some(p) = vm.get_proto(v)? {
        vm.charge()?;
        if p == o {
            return Ok(Value::Bool(true));
        }
        v = p;
    }
    Ok(Value::Bool(false))
}

fn obj_property_is_enumerable(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let k = vm.to_property_key(&arg(args, 0))?;
    let o = vm.to_object(&t)?;
    Ok(Value::Bool(vm.get_own_prop(o, &k)?.is_some_and(|d| d.enumerable == Some(true))))
}

fn obj_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tag = match &t {
        Value::Undefined => return Ok(Value::str("[object Undefined]")),
        Value::Null => return Ok(Value::str("[object Null]")),
        _ => {
            let o = vm.to_object(&t)?;
            let is_arr = vm.is_array(&Value::Obj(o))?;
            let builtin = match &vm.obj(o).kind {
                _ if is_arr => "Array",
                Kind::Proxy { call: true, .. } => "Function",
                Kind::Arguments | Kind::MappedArguments { .. } => "Arguments",
                Kind::Function(_) | Kind::Native { .. } | Kind::Bound { .. } => "Function",
                Kind::Error(_) => "Error",
                Kind::Boolean(_) => "Boolean",
                Kind::Number(_) => "Number",
                Kind::String(_) => "String",
                Kind::Date(_) => "Date",
                Kind::RegExp { .. } => "RegExp",
                _ => "Object",
            };
            let tg = vm.get(o, &PropKey::Sym(vm.wk.to_string_tag))?;
            match tg {
                Value::Str(s) => s.to_rust(),
                _ => builtin.into(),
            }
        }
    };
    Ok(Value::str(&alloc::format!("[object {tag}]")))
}

fn obj_to_locale_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = vm.get_v(&t, &vm.key("toString"))?;
    vm.call(&f, t, &[])
}

fn obj_value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Obj(vm.to_object(&t)?))
}

fn proto_getter(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    Ok(vm.get_proto(o)?.map(Value::Obj).unwrap_or(Value::Null))
}

fn proto_setter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if t.is_nullish() {
        return vm.type_error("Object.prototype.__proto__ called on null or undefined");
    }
    let p = arg(args, 0);
    let Value::Obj(o) = t else { return Ok(Value::Undefined) };
    let proto = match p {
        Value::Obj(x) => Some(x),
        Value::Null => None,
        _ => return Ok(Value::Undefined),
    };
    if !vm.set_proto(o, proto)? {
        return vm.type_error("Object.prototype.__proto__ setter failed");
    }
    Ok(Value::Undefined)
}

fn object_get_prototype_of(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    Ok(vm.get_proto(o)?.map(Value::Obj).unwrap_or(Value::Null))
}

fn object_set_prototype_of(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = arg(args, 0);
    if o.is_nullish() {
        return vm.type_error("Object.setPrototypeOf called on null or undefined");
    }
    let proto = match arg(args, 1) {
        Value::Obj(p) => Some(p),
        Value::Null => None,
        v => return bad_proto(vm, &v),
    };
    if let Value::Obj(oo) = o {
        if !vm.set_proto(oo, proto)? {
            let cycle = proto.is_some_and(|mut p| {
                for _ in 0..10_000 {
                    if p == oo {
                        return true;
                    }
                    let Some(q) = vm.obj(p).proto else { return false };
                    p = q;
                }
                false
            });
            let m = if cycle { String::from("Cyclic __proto__ value") } else { alloc::format!("{} is not extensible", vm.shown(&o)) };
            return vm.type_error(&m);
        }
    }
    Ok(o)
}

fn bad_proto<T>(vm: &mut Vm, v: &Value) -> Res<T> {
    let m = alloc::format!("Object prototype may only be an Object or null: {}", vm.shown(v));
    vm.type_error(&m)
}

fn object_create(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let proto = match arg(args, 0) {
        Value::Obj(p) => Some(p),
        Value::Null => None,
        v => return bad_proto(vm, &v),
    };
    let o = vm.new_object(proto);
    let props = arg(args, 1);
    if !props.is_undefined() {
        define_properties(vm, o, &props)?;
    }
    Ok(Value::Obj(o))
}

/// ToPropertyDescriptor (6.2.6.5).
/// The same for an object as scripts write it on the spot, `{ value: x, writable: true }`: only plain values of its own, and nothing with
/// these names in `Object.prototype`. `None` = it has to be asked name by name.
fn plain_desc(vm: &Vm, o: ObjId) -> Option<Desc> {
    let (obj, top) = (vm.obj(o), vm.intr.object_proto?);
    if !matches!(obj.kind, Kind::Ordinary) || obj.proto != Some(top) || obj.props.places() > 6 {
        return None;
    }
    // `Object.prototype` has none of the six keys: known from its stamp when no key was added since (part 277).
    let base = &vm.obj(top).props;
    let stamp = base.stamp();
    if !matches!(stamp, Some(s) if vm.desc_base.get() == (top.0, s)) {
        if vm.keys.desc.iter().any(|k| base.find(k).is_some()) {
            return None;
        }
        if let Some(s) = stamp {
            vm.desc_base.set((top.0, s));
        }
    }
    let mut d = Desc::default();
    for (k, p) in obj.props.pairs() {
        let PropKey::Str(k) = k else { return None };
        let Slot::Data(v) = &p.slot else { return None };
        // The machine's own copies first, by address (part 355); then by the letters.
        let at = vm.keys.desc.iter().position(|d| matches!(d, PropKey::Str(d) if d.ptr_eq(k)));
        match at.or_else(|| desc_key(k.units()))? {
            0 => d.enumerable = Some(vm.to_boolean(v)),
            1 => d.configurable = Some(vm.to_boolean(v)),
            2 => d.value = Some(v.clone()),
            3 => d.writable = Some(vm.to_boolean(v)),
            at => {
                if !v.is_undefined() && !vm.is_callable(v) {
                    return None;
                }
                let f = Some(v.as_obj());
                if at == 4 { d.get = f } else { d.set = f }
            }
        }
    }
    (!(d.is_accessor() && d.is_data())).then_some(d)
}

/// Which key of a property descriptor this is, in the order of `Keys::desc`.
fn desc_key(u: &[u16]) -> Option<usize> {
    const fn units<const N: usize>(s: &str) -> [u16; N] {
        let (b, mut out, mut i) = (s.as_bytes(), [0u16; N], 0);
        while i < N {
            out[i] = b[i] as u16;
            i += 1;
        }
        out
    }
    const ENUMERABLE: [u16; 10] = units("enumerable");
    const CONFIGURABLE: [u16; 12] = units("configurable");
    const VALUE: [u16; 5] = units("value");
    const WRITABLE: [u16; 8] = units("writable");
    const GET: [u16; 3] = units("get");
    const SET: [u16; 3] = units("set");
    match u.len() {
        10 if u == ENUMERABLE => Some(0),
        12 if u == CONFIGURABLE => Some(1),
        5 if u == VALUE => Some(2),
        8 if u == WRITABLE => Some(3),
        3 if u == GET => Some(4),
        3 if u == SET => Some(5),
        _ => None,
    }
}

pub fn to_desc(vm: &mut Vm, v: &Value) -> Res<Desc> {
    let Value::Obj(o) = v else { return vm.type_error("Property description must be an object") };
    let o = *o;
    if let Some(d) = plain_desc(vm, o) {
        return Ok(d);
    }
    let mut d = Desc::default();
    let has = |vm: &mut Vm, n: &str| {
        let k = vm.atom_key(n);
        vm.has_property(o, &k)
    };
    if has(vm, "enumerable")? {
        d.enumerable = { let x = vm.get(o, &vm.key("enumerable"))?; Some(vm.to_boolean(&x)) };
    }
    if has(vm, "configurable")? {
        d.configurable = { let x = vm.get(o, &vm.key("configurable"))?; Some(vm.to_boolean(&x)) };
    }
    if has(vm, "value")? {
        d.value = Some(vm.get(o, &vm.key("value"))?);
    }
    if has(vm, "writable")? {
        d.writable = { let x = vm.get(o, &vm.key("writable"))?; Some(vm.to_boolean(&x)) };
    }
    if has(vm, "get")? {
        let g = vm.get(o, &vm.key("get"))?;
        if !g.is_undefined() && !vm.is_callable(&g) {
            return vm.type_error("Getter must be a function");
        }
        d.get = Some(g.as_obj());
    }
    if has(vm, "set")? {
        let s = vm.get(o, &vm.key("set"))?;
        if !s.is_undefined() && !vm.is_callable(&s) {
            return vm.type_error("Setter must be a function");
        }
        d.set = Some(s.as_obj());
    }
    if d.is_accessor() && d.is_data() {
        return vm.type_error("Invalid property descriptor. Cannot both specify accessors and a value or writable attribute");
    }
    Ok(d)
}

pub fn from_desc(vm: &mut Vm, d: &Desc) -> Value {
    let o = vm.plain_object();
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.reserve(4);
    }
    // A fresh object: each of its keys is new; the keys are the machine's own (`Keys::desc`, part 281).
    let add = |vm: &mut Vm, n: usize, v: Value| {
        let Some(k) = vm.keys.desc.get(n).cloned() else { return };
        if let Some(obj) = vm.obj_mut(o) {
            obj.props.insert_new(k, Prop::data(v, true, true, true));
        }
    };
    if let Some(v) = &d.value {
        add(vm, 2, v.clone());
    }
    if let Some(w) = d.writable {
        add(vm, 3, Value::Bool(w));
    }
    if let Some(g) = d.get {
        add(vm, 4, g.map(Value::Obj).unwrap_or(Value::Undefined));
    }
    if let Some(s) = d.set {
        add(vm, 5, s.map(Value::Obj).unwrap_or(Value::Undefined));
    }
    if let Some(e) = d.enumerable {
        add(vm, 0, Value::Bool(e));
    }
    if let Some(c) = d.configurable {
        add(vm, 1, Value::Bool(c));
    }
    Value::Obj(o)
}

fn object_define_property(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Object.defineProperty called on non-object") };
    let k = vm.to_property_key(&arg(args, 1))?;
    let d = to_desc(vm, &arg(args, 2))?;
    vm.define_or_throw(o, k, d)?;
    Ok(Value::Obj(o))
}

fn define_properties(vm: &mut Vm, o: ObjId, props: &Value) -> Res<()> {
    let p = vm.to_object(props)?;
    let keys = vm.own_keys(p)?;
    let mut descs = Vec::new();
    for k in keys {
        if let Some(d) = vm.get_own_prop(p, &k)? {
            if d.enumerable == Some(true) {
                let dv = vm.get(p, &k)?;
                descs.push((k, to_desc(vm, &dv)?));
            }
        }
    }
    for (k, d) in descs {
        vm.define_or_throw(o, k, d)?;
    }
    Ok(())
}

fn object_define_properties(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Object.defineProperties called on non-object") };
    define_properties(vm, o, &arg(args, 1))?;
    Ok(Value::Obj(o))
}

fn object_get_own_property_descriptor(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let k = vm.to_property_key(&arg(args, 1))?;
    match vm.get_own_prop(o, &k)? {
        Some(d) => Ok(from_desc(vm, &d)),
        None => Ok(Value::Undefined),
    }
}

fn object_get_own_property_descriptors(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let keys = vm.own_keys(o)?;
    let out = vm.plain_object();
    for k in keys {
        if let Some(d) = vm.get_own_prop(o, &k)? {
            let dv = from_desc(vm, &d);
            vm.create_data(out, k, dv)?;
        }
    }
    Ok(Value::Obj(out))
}

fn object_get_own_property_names(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let keys = vm.own_keys(o)?;
    let v: Vec<Value> = keys.into_iter().filter(|k| matches!(k, PropKey::Str(_))).map(|k| k.to_value()).collect();
    Ok(Value::Obj(vm.new_array(v)))
}

fn object_get_own_property_symbols(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let keys = vm.own_keys(o)?;
    let v: Vec<Value> = keys.into_iter().filter(|k| matches!(k, PropKey::Sym(_))).map(|k| k.to_value()).collect();
    Ok(Value::Obj(vm.new_array(v)))
}

fn enumerable_own(vm: &mut Vm, o: ObjId, kind: u8) -> Res<Vec<Value>> {
    let keys = vm.own_keys(o)?;
    let mut out = Vec::new();
    for k in keys {
        if let PropKey::Sym(_) = k {
            continue;
        }
        if let Some(d) = vm.get_own_prop(o, &k)? {
            if d.enumerable == Some(true) {
                match kind {
                    0 => out.push(k.to_value()),
                    1 => out.push(vm.get(o, &k)?),
                    _ => {
                        let v = vm.get(o, &k)?;
                        let pair = vm.new_array(vec![k.to_value(), v]);
                        out.push(Value::Obj(pair));
                    }
                }
            }
        }
    }
    Ok(out)
}

fn object_keys(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let v = enumerable_own(vm, o, 0)?;
    Ok(Value::Obj(vm.new_array(v)))
}

fn object_values(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let v = enumerable_own(vm, o, 1)?;
    Ok(Value::Obj(vm.new_array(v)))
}

fn object_entries(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&arg(args, 0))?;
    let v = enumerable_own(vm, o, 2)?;
    Ok(Value::Obj(vm.new_array(v)))
}

/// SetIntegrityLevel (7.3.15): false when [[PreventExtensions]] fails.
fn set_integrity(vm: &mut Vm, o: ObjId, frozen: bool) -> Res<bool> {
    if !vm.prevent_ext(o)? {
        return Ok(false);
    }
    let keys = vm.own_keys(o)?;
    for k in keys {
        let d = if frozen {
            match vm.get_own_prop(o, &k)? {
                None => continue,
                Some(cur) if cur.is_accessor() => Desc { configurable: Some(false), ..Desc::default() },
                Some(_) => Desc { configurable: Some(false), writable: Some(false), ..Desc::default() },
            }
        } else {
            Desc { configurable: Some(false), ..Desc::default() }
        };
        vm.define_or_throw(o, k, d)?;
    }
    Ok(true)
}

/// TestIntegrityLevel (7.3.16).
fn test_integrity(vm: &mut Vm, o: ObjId, frozen: bool) -> Res<bool> {
    if vm.is_extensible(o)? {
        return Ok(false);
    }
    for k in vm.own_keys(o)? {
        if let Some(d) = vm.get_own_prop(o, &k)? {
            if d.configurable == Some(true) {
                return Ok(false);
            }
            if frozen && d.is_data() && d.writable == Some(true) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn object_freeze(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = arg(args, 0);
    if let Value::Obj(o) = v {
        if !set_integrity(vm, o, true)? {
            return vm.type_error("Cannot freeze object");
        }
    }
    Ok(v)
}

fn object_seal(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = arg(args, 0);
    if let Value::Obj(o) = v {
        if !set_integrity(vm, o, false)? {
            return vm.type_error("Cannot seal object");
        }
    }
    Ok(v)
}

fn object_is_frozen(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(match arg(args, 0) {
        Value::Obj(o) => test_integrity(vm, o, true)?,
        _ => true,
    }))
}

fn object_is_sealed(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(match arg(args, 0) {
        Value::Obj(o) => test_integrity(vm, o, false)?,
        _ => true,
    }))
}

fn object_prevent_extensions(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let v = arg(args, 0);
    if let Value::Obj(o) = v {
        if !vm.prevent_ext(o)? {
            return vm.type_error("Cannot prevent extensions");
        }
    }
    Ok(v)
}

fn object_is_extensible(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(match arg(args, 0) {
        Value::Obj(o) => vm.is_extensible(o)?,
        _ => false,
    }))
}

fn object_is(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.same_value(&arg(args, 0), &arg(args, 1))))
}

fn object_assign(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let to = vm.to_object(&arg(args, 0))?;
    for src in args.iter().skip(1) {
        if src.is_nullish() {
            continue;
        }
        let from = vm.to_object(src)?;
        let keys = vm.own_keys(from)?;
        for k in keys {
            if let Some(d) = vm.get_own_prop(from, &k)? {
                if d.enumerable == Some(true) {
                    let v = vm.get(from, &k)?;
                    vm.put(&Value::Obj(to), k, v, true)?;
                }
            }
        }
    }
    Ok(Value::Obj(to))
}

fn object_from_entries(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let it = arg(args, 0);
    if it.is_nullish() {
        return vm.type_error("Object.fromEntries requires an iterable");
    }
    let o = vm.plain_object();
    // AddEntriesFromIterable: one entry at a time; the iterator is closed on any error.
    let (iter, next) = vm.get_iterator(&it)?;
    loop {
        let Some(e) = vm.iter_step(&iter, &next)? else { break };
        let r = (|| -> Res<()> {
            let Value::Obj(eo) = e else { return vm.type_error("Iterator value is not an entry object") };
            let k = vm.get(eo, &PropKey::index(0))?;
            let v = vm.get(eo, &PropKey::index(1))?;
            let k = vm.to_property_key(&k)?;
            vm.create_data(o, k, v)?;
            Ok(())
        })();
        if let Err(err) = r {
            if vm.fatal.is_none() {
                let _ = vm.iter_close(&iter);
            }
            return Err(err);
        }
    }
    Ok(Value::Obj(o))
}

// ---------------------------------------------------------------------- Function

fn fn_proto_call(_vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Undefined)
}

fn generator_next(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.generator_resume(&t, arg(args, 0), 0)
}

fn generator_throw(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.generator_resume(&t, arg(args, 0), 1)
}

fn generator_return(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.generator_resume(&t, arg(args, 0), 2)
}

fn async_generator_function_construct(vm: &mut Vm, _t: Value, args: &[Value], n: Option<ObjId>) -> Res<Value> {
    dynamic_function(vm, args, n, "async function*")
}

fn async_function_construct(vm: &mut Vm, _t: Value, args: &[Value], n: Option<ObjId>) -> Res<Value> {
    dynamic_function(vm, args, n, "async function")
}

fn generator_function_construct(vm: &mut Vm, _t: Value, args: &[Value], n: Option<ObjId>) -> Res<Value> {
    dynamic_function(vm, args, n, "function*")
}

/// CreateDynamicFunction (20.2.1.1.1), for plain functions: the source is assembled and compiled as global code.
fn function_construct(vm: &mut Vm, _t: Value, args: &[Value], n: Option<ObjId>) -> Res<Value> {
    dynamic_function(vm, args, n, "function")
}

fn dynamic_function(vm: &mut Vm, args: &[Value], new_target: Option<ObjId>, kw: &str) -> Res<Value> {
    let mut params: Vec<u16> = Vec::new();
    let n = args.len();
    for (i, a) in args.iter().take(n.saturating_sub(1)).enumerate() {
        if i > 0 {
            params.push(b',' as u16);
        }
        let text = match vm.code_of(a)? {
            Some(s) => s,
            None => vm.to_string(a)?,
        };
        params.extend_from_slice(text.units());
    }
    let body = match args.last() {
        None => JsStr::from_str(""),
        Some(a) => match vm.code_of(a)? {
            Some(s) => s,
            None => vm.to_string(a)?,
        },
    };
    let assemble = |parts: &[&[u16]]| -> Vec<u16> { parts.concat() };
    let u = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
    let head = u(&alloc::format!("({kw} anonymous("));
    if !vm.guards.is_empty() {
        // (What the host sees is the text of the standard: without our brackets around it.)
        let whole = assemble(&[&u(&alloc::format!("{kw} anonymous(")), &params, &u("\n) {\n"), body.units(), &u("\n}")]);
        // (The values that were given go with it, the body first: the host may have looked at them already.)
        let mut given = alloc::vec![Value::str("Function"), args.last().cloned().unwrap_or(Value::str(""))];
        given.extend(args.iter().take(n.saturating_sub(1)).cloned());
        vm.may_compile(&JsStr::from_units(whole), &given)?;
    }
    // The parameters and the body must each be valid on their own (no `*/)` tricks across them).
    let check_params = assemble(&[&head, &params, &u("\n) {})")]);
    let check_body = assemble(&[&head, &u(") {\n"), body.units(), &u("\n})")]);
    for c in [&check_params, &check_body] {
        let ctx = crate::parser::EvalCtx::default();
        if let Err(e) = crate::parser::parse_eval(c.as_slice(), ctx, vm.limits.max_nesting) {
            if e.unsupported {
                return vm.fatal(crate::JsError::Unsupported(e.msg));
            }
            return vm.throw("SyntaxError", &e.msg);
        }
    }
    let src = assemble(&[&head, &params, &u("\n) {\n"), body.units(), &u("\n})")]);
    let f = vm.eval_global(src.as_slice(), false)?;
    // The prototype comes from the new target (GetPrototypeFromConstructor).
    if let (Some(nt), Value::Obj(fo)) = (new_target, &f) {
        let fallback = vm.obj(*fo).proto;
        let p = vm.proto_from_ctor(nt, fallback)?;
        if let Some(o) = vm.obj_mut(*fo) {
            o.proto = p;
        }
    }
    Ok(f)
}

pub fn fn_call(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !vm.is_callable(&t) {
        return vm.type_error("Function.prototype.call called on non-function");
    }
    let this = arg(args, 0);
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    vm.call(&t, this, rest)
}

/// The list of `apply`; while it is made, the collector does not see it (`vm::sees_through`).
fn passed_list(vm: &mut Vm, list: &Value) -> Res<Vec<Value>> {
    let base = core::mem::take(&mut vm.gc_base);
    let r = create_list_from_array_like(vm, list);
    vm.gc_base = base;
    r
}

pub fn fn_apply(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !vm.is_callable(&t) {
        return vm.type_error("Function.prototype.apply called on non-function");
    }
    let this = arg(args, 0);
    let list = arg(args, 1);
    let a = passed_list(vm, &list)?;
    vm.call(&t, this, &a)
}

pub fn create_list_from_array_like(vm: &mut Vm, v: &Value) -> Res<Vec<Value>> {
    if v.is_nullish() {
        return Ok(Vec::new());
    }
    let Value::Obj(o) = v else { return vm.type_error("CreateListFromArrayLike called on non-object") };
    let len = vm.get(*o, &vm.key("length"))?;
    let n = vm.to_length(&len)?;
    if n > 10_000_000.0 {
        return vm.throw("RangeError", "Too many arguments");
    }
    let mut out = Vec::new();
    for i in 0..n as u32 {
        vm.charge()?;
        out.push(vm.get(*o, &PropKey::index(i))?);
    }
    Ok(out)
}

fn fn_bind(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(target) = t else { return vm.type_error("Bind must be called on a function") };
    if !vm.is_callable(&t) {
        return vm.type_error("Bind must be called on a function");
    }
    let this = arg(args, 0);
    let bargs: Vec<Value> = args.iter().skip(1).cloned().collect();
    let proto = vm.obj(target).proto;
    let b = vm.alloc(Object::new(proto, Kind::Bound { target, this, args: keep_bound_args(bargs.clone()) }));
    let mut len = 0.0;
    if vm.get_own_prop(target, &vm.key("length"))?.is_some() {
        if let Value::Num(n) = vm.get(target, &vm.key("length"))? {
            if n == f64::INFINITY {
                len = f64::INFINITY;
            } else if n.is_finite() {
                len = (n.trunc() - bargs.len() as f64).max(0.0);
            }
        }
    }
    let name = match vm.get(target, &vm.key("name"))? {
        Value::Str(s) => s,
        _ => JsStr::from_str(""),
    };
    value_prop(vm, b, "length", Value::Num(len), false, false, true);
    value_prop(vm, b, "name", Value::Str(JsStr::from_str("bound ").concat(&name)), false, false, true);
    Ok(Value::Obj(b))
}

fn fn_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if !vm.is_callable(&t) {
        return vm.type_error("Function.prototype.toString requires that 'this' be a Function");
    }
    if let Value::Obj(o) = &t {
        if let Kind::Function(c) = &vm.obj(*o).kind {
            let f = &c.template.ast;
            if f.start < f.end && !f.text.native.get() {
                return Ok(Value::Str(JsStr::from_units(f.text.units(f.start, f.end))));
            }
        }
    }
    let name = match &t {
        Value::Obj(o) => match vm.get(*o, &vm.key("name")) {
            Ok(Value::Str(s)) => s.to_rust(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    // NativeFunction syntax: an optional get / set, then a name only if it is an IdentifierName.
    let (prefix, base) = match name.strip_prefix("get ").or_else(|| name.strip_prefix("set ")) {
        Some(b) => (&name[..4], b),
        None => ("", name.as_str()),
    };
    let ident = !base.is_empty()
        && base.chars().enumerate().all(|(i, c)| c == '$' || c == '_' || c.is_alphabetic() || (i > 0 && c.is_alphanumeric()));
    let shown = if ident { alloc::format!("{prefix}{base}") } else { String::from(prefix.trim_end()) };
    Ok(Value::str(&alloc::format!("function {shown}() {{ [native code] }}")))
}

fn fn_has_instance(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.ordinary_has_instance(&t, &arg(args, 0))?))
}

// ---------------------------------------------------------------------- Error

use crate::vm::TRACE;

fn error_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    // Called as a function: NewTarget is the active function itself.
    let nt = match nt.or(vm.current_native) {
        Some(n) => n,
        None => return error_plain_call(vm, args),
    };
    // The NativeError's own prototype when this is TypeError & co. (the intrinsic default of the constructor).
    let me = vm.current_native;
    let default = vm.intr.errors.iter().find(|(_, c, _)| Some(*c) == me).map(|(_, _, p)| *p).or(vm.intr.error_proto);
    let proto = vm.proto_from_ctor(nt, default)?;
    let trace = vm.trace_here(TRACE);
    let o = vm.alloc(Object::new(proto, Kind::Error(trace)));
    init_error(vm, o, args)?;
    Ok(Value::Obj(o))
}

/// The errors of a namespace (`WebAssembly.CompileError`): like the NativeErrors, but not on the global object.
pub fn error_classes(vm: &mut Vm, ns: ObjId, names: &[&'static str]) {
    let (error_proto, error_ctor) = (vm.intr.error_proto, vm.intr.errors.first().map(|e| e.1));
    for name in names {
        let p = vm.new_object(error_proto);
        let c = vm.make_native(name, 1, error_construct, true);
        if let Some(o) = vm.obj_mut(c) {
            o.proto = error_ctor;
        }
        value_prop(vm, c, "prototype", Value::Obj(p), false, false, false);
        value_prop(vm, p, "constructor", Value::Obj(c), true, false, true);
        value_prop(vm, p, "name", Value::str(name), true, false, true);
        value_prop(vm, p, "message", Value::str(""), true, false, true);
        value_prop(vm, ns, name, Value::Obj(c), true, false, true);
        vm.intr.errors.push(((*name).into(), c, p));
    }
}

fn suppressed_error_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let default = vm.intr.errors.iter().find(|(n, _, _)| n == "SuppressedError").map(|(_, _, p)| *p);
    let proto = match nt.or(vm.current_native) {
        Some(n) => vm.proto_from_ctor(n, default)?,
        None => default,
    };
    let trace = vm.trace_here(TRACE);
    let o = vm.alloc(Object::new(proto, Kind::Error(trace)));
    let msg = arg(args, 2);
    if !msg.is_undefined() {
        let s = vm.to_string(&msg)?;
        value_prop(vm, o, "message", Value::Str(s), true, false, true);
    }
    value_prop(vm, o, "error", arg(args, 0), true, false, true);
    value_prop(vm, o, "suppressed", arg(args, 1), true, false, true);
    Ok(Value::Obj(o))
}

fn aggregate_error_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let default = vm.intr.errors.iter().find(|(n, _, _)| n == "AggregateError").map(|(_, _, p)| *p);
    let proto = match nt.or(vm.current_native) {
        Some(n) => vm.proto_from_ctor(n, default)?,
        None => default,
    };
    let trace = vm.trace_here(TRACE);
    let o = vm.alloc(Object::new(proto, Kind::Error(trace)));
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    init_error(vm, o, rest)?;
    let list = vm.iterate_to_vec(&arg(args, 0))?;
    let a = vm.new_array(list);
    value_prop(vm, o, "errors", Value::Obj(a), true, false, true);
    Ok(Value::Obj(o))
}

fn error_plain_call(vm: &mut Vm, args: &[Value]) -> Res<Value> {
    // Find the callee: the innermost native call is not tracked, so `TypeError("x")` without `new` creates
    // a generic error with the right prototype only through `new`. Approximation: Error.prototype.
    let p = vm.intr.error_proto;
    let trace = vm.trace_here(TRACE);
    let o = vm.alloc(Object::new(p, Kind::Error(trace)));
    init_error(vm, o, args)?;
    Ok(Value::Obj(o))
}

fn init_error(vm: &mut Vm, o: ObjId, args: &[Value]) -> Res<()> {
    let msg = arg(args, 0);
    if !msg.is_undefined() {
        let s = vm.to_string(&msg)?;
        value_prop(vm, o, "message", Value::Str(s), true, false, true);
    }
    if let Value::Obj(opts) = arg(args, 1) {
        if vm.has_property(opts, &vm.key("cause"))? {
            let c = vm.get(opts, &vm.key("cause"))?;
            value_prop(vm, o, "cause", c, true, false, true);
        }
    }
    Ok(())
}

fn error_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("Error.prototype.toString called on non-object") };
    let name = vm.get(o, &vm.key("name"))?;
    let name = if name.is_undefined() { JsStr::from_str("Error") } else { vm.to_string(&name)? };
    let msg = vm.get(o, &vm.key("message"))?;
    let msg = if msg.is_undefined() { JsStr::from_str("") } else { vm.to_string(&msg)? };
    if name.is_empty() {
        return Ok(Value::Str(msg));
    }
    if msg.is_empty() {
        return Ok(Value::Str(name));
    }
    Ok(Value::Str(name.concat(&JsStr::from_str(": ")).concat(&msg)))
}

// ---------------------------------------------------------------------- Symbol

fn symbol_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    if nt.is_some() {
        return vm.type_error("Symbol is not a constructor");
    }
    let d = arg(args, 0);
    let desc = if d.is_undefined() { None } else { Some(vm.to_string(&d)?) };
    Ok(Value::Sym(vm.new_symbol(desc)))
}

fn this_symbol(vm: &mut Vm, t: &Value) -> Res<SymId> {
    match t {
        Value::Sym(s) => Ok(*s),
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::Symbol(s) => Ok(*s),
            _ => vm.type_error("not a Symbol"),
        },
        _ => vm.type_error("not a Symbol"),
    }
}

fn symbol_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = this_symbol(vm, &t)?;
    let d = vm.symbols.get(s.0 as usize).and_then(|i| i.description.clone()).unwrap_or_else(|| JsStr::from_str(""));
    Ok(Value::Str(JsStr::from_str("Symbol(").concat(&d).concat(&JsStr::from_str(")"))))
}

fn symbol_value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Sym(this_symbol(vm, &t)?))
}

fn symbol_description(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = this_symbol(vm, &t)?;
    Ok(vm.symbols.get(s.0 as usize).and_then(|i| i.description.clone()).map(Value::Str).unwrap_or(Value::Undefined))
}

fn symbol_for(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let key = vm.to_string(&arg(args, 0))?;
    if let Some((_, s)) = vm.symbol_registry.iter().find(|(k, _)| *k == key) {
        return Ok(Value::Sym(*s));
    }
    let s = vm.new_symbol(Some(key.clone()));
    vm.symbol_registry.push((key, s));
    Ok(Value::Sym(s))
}

fn symbol_key_for(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Sym(s) = arg(args, 0) else { return vm.type_error("not a symbol") };
    Ok(vm.symbol_registry.iter().find(|(_, x)| *x == s).map(|(k, _)| Value::Str(k.clone())).unwrap_or(Value::Undefined))
}

// ---------------------------------------------------------------------- Array

fn array_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let a = vm.new_array(Vec::new());
    if let Some(nt) = nt {
        let dp = vm.intr.array_proto;
        let p = vm.proto_from_ctor(nt, dp)?;
        if let Some(o) = vm.obj_mut(a) {
            o.proto = p;
        }
    }
    if args.len() == 1 {
        if let Value::Num(n) = args[0] {
            let len = to_uint32(n);
            if len as f64 != n {
                return vm.throw("RangeError", "Invalid array length");
            }
            // (A new array is bare: its `length` waits beside, part 318.)
            if let Some(o) = vm.obj_mut(a) {
                o.alen = len;
            }
            return Ok(Value::Obj(a));
        }
    }
    for (i, v) in args.iter().enumerate() {
        vm.create_data(a, PropKey::index(i as u32), v.clone())?;
    }
    Ok(Value::Obj(a))
}

fn array_is_array(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(vm.is_array(&arg(args, 0))?))
}

fn array_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let len = args.len() as f64;
    let a = if vm.is_constructor(&t) {
        match vm.construct(&t, &[Value::Num(len)], None)? {
            Value::Obj(o) => o,
            _ => return vm.type_error("constructor did not return an object"),
        }
    } else {
        array_create(vm, len)?
    };
    for (i, v) in args.iter().enumerate() {
        cdp(vm, a, key_n(i as f64), v.clone())?;
    }
    set_len(vm, a, len)?;
    Ok(Value::Obj(a))
}

fn array_from(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let items = arg(args, 0);
    let f = arg(args, 1);
    let this_arg = arg(args, 2);
    let mapping = !f.is_undefined();
    if mapping && !vm.is_callable(&f) {
        return vm.type_error("Array.from: mapper is not a function");
    }
    let using = vm.get_method_sym(&items, vm.wk.iterator)?;
    if !using.is_undefined() {
        let a = if vm.is_constructor(&t) {
            match vm.construct(&t, &[], None)? {
                Value::Obj(o) => o,
                _ => return vm.type_error("constructor did not return an object"),
            }
        } else {
            array_create(vm, 0.0)?
        };
        let it = vm.call(&using, items.clone(), &[])?;
        let Value::Obj(io) = it else { return vm.type_error("Result of the Symbol.iterator method is not an object") };
        let next = vm.get(io, &vm.key("next"))?;
        let base = vm.roots.len();
        vm.roots.push(Value::Obj(a));
        vm.roots.push(it.clone());
        vm.roots.push(next.clone());
        let r: Res<Value> = (|| {
            let mut k = 0.0;
            loop {
                let Some(v) = vm.iter_step(&it, &next)? else {
                    set_len(vm, a, k)?;
                    return Ok(Value::Obj(a));
                };
                let r: Res<()> = (|| {
                    let mv = if mapping { vm.call(&f, this_arg.clone(), &[v, Value::Num(k)])? } else { v };
                    cdp_n(vm, a, k, mv)
                })();
                if let Err(e) = r {
                    if vm.fatal.is_none() {
                        let _ = vm.iter_close(&it);
                        if vm.fatal.is_some() {
                            return Err(Value::Empty);
                        }
                    }
                    return Err(e);
                }
                k += 1.0;
            }
        })();
        vm.roots.truncate(base);
        return r;
    }
    let o = vm.to_object(&items)?;
    let len = len_of(vm, o)?;
    let a = if vm.is_constructor(&t) {
        match vm.construct(&t, &[Value::Num(len)], None)? {
            Value::Obj(x) => x,
            _ => return vm.type_error("constructor did not return an object"),
        }
    } else {
        array_create(vm, len)?
    };
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        let v = vm.elem(o, k)?;
        let mv = if mapping { vm.call(&f, this_arg.clone(), &[v, Value::Num(k)])? } else { v };
        cdp_n(vm, a, k, mv)?;
        k += 1.0;
    }
    set_len(vm, a, len)?;
    Ok(Value::Obj(a))
}

fn len_of(vm: &mut Vm, o: ObjId) -> Res<f64> {
    if let Kind::Array(_) = vm.obj(o).kind {
        return Ok(vm.array_len(o));
    }
    let k = vm.k_length.clone();
    let l = vm.get(o, &k)?;
    vm.to_length(&l)
}

fn key_n(i: f64) -> PropKey {
    if i < 4294967295.0 {
        PropKey::index(i as u32)
    } else {
        PropKey::from_str(&number_to_string(i))
    }
}

/// CreateDataPropertyOrThrow of an index.
fn cdp_n(vm: &mut Vm, o: ObjId, i: f64, v: Value) -> Res<()> {
    if matches!(vm.obj(o).kind, Kind::Array(_)) && vm.fast_set_elem(o, i, &v)? {
        return Ok(());
    }
    cdp(vm, o, key_n(i), v)
}

fn set_len(vm: &mut Vm, o: ObjId, n: f64) -> Res<()> {
    // The length is usually right already.
    if let Object { kind: Kind::Array(_), props, bare, alen, .. } = vm.obj(o) {
        if *bare != 0 && *alen as f64 == n || matches!(props.get_at(0, &vm.k_length), Some(Prop { slot: Slot::Data(Value::Num(x)), writable: true, .. }) if *x == n) {
            return Ok(());
        }
    }
    let k = vm.k_length.clone();
    vm.put(&Value::Obj(o), k, Value::Num(n), true)
}

fn array_push(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let mut len = len_of(vm, o)?;
    if len + args.len() as f64 > 9007199254740991.0 {
        return vm.type_error("Pushing elements past 2^53-1");
    }
    for a in args {
        vm.put_elem(o, len, a.clone())?;
        len += 1.0;
    }
    set_len(vm, o, len)?;
    Ok(Value::Num(len))
}

fn array_pop(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    if len == 0.0 {
        set_len(vm, o, 0.0)?;
        return Ok(Value::Undefined);
    }
    if let Some(v) = vm.fast_pop(o) {
        return Ok(v);
    }
    let k = key_n(len - 1.0);
    let v = vm.get(o, &k)?;
    if !vm.delete(o, &k)? {
        return vm.type_error("Cannot delete property");
    }
    set_len(vm, o, len - 1.0)?;
    Ok(v)
}

fn array_shift(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    if len == 0.0 {
        set_len(vm, o, 0.0)?;
        return Ok(Value::Undefined);
    }
    let first = vm.get(o, &key_n(0.0))?;
    let mut k = 1.0;
    while k < len {
        vm.charge()?;
        let from = key_n(k);
        if vm.has_property(o, &from)? {
            let v = vm.get(o, &from)?;
            vm.put_elem(o, k - 1.0, v)?;
        } else {
            delete_or_throw(vm, o, &key_n(k - 1.0))?;
        }
        k += 1.0;
    }
    delete_or_throw(vm, o, &key_n(len - 1.0))?;
    set_len(vm, o, len - 1.0)?;
    Ok(first)
}

fn array_unshift(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let n = args.len() as f64;
    if n > 0.0 {
        if len + n > 9007199254740991.0 {
            return vm.type_error("Array length exceeds the maximum");
        }
        let mut k = len;
        while k > 0.0 {
            vm.charge()?;
            let from = key_n(k - 1.0);
            let to = key_n(k + n - 1.0);
            if vm.has_property(o, &from)? {
                let v = vm.get(o, &from)?;
                vm.put(&Value::Obj(o), to, v, true)?;
            } else {
                delete_or_throw(vm, o, &to)?;
            }
            k -= 1.0;
        }
        for (j, a) in args.iter().enumerate() {
            vm.put_elem(o, j as f64, a.clone())?;
        }
    }
    set_len(vm, o, len + n)?;
    Ok(Value::Num(len + n))
}

fn array_join(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let sep = match arg(args, 0) {
        Value::Undefined => JsStr::from_str(","),
        v => vm.to_string(&v)?,
    };
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0.0;
    while i < len {
        vm.charge()?;
        if i > 0.0 {
            out.extend_from_slice(sep.units());
        }
        let v = vm.elem(o, i)?;
        if !v.is_nullish() {
            let s = vm.to_string(&v)?;
            out.extend_from_slice(s.units());
        }
        if out.len() > (1 << 28) {
            return vm.throw("RangeError", "Invalid string length");
        }
        i += 1.0;
    }
    Ok(Value::Str(JsStr::from_units(out)))
}

fn array_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let j = vm.get(o, &vm.key("join"))?;
    if vm.is_callable(&j) {
        return vm.call(&j, Value::Obj(o), &[]);
    }
    obj_to_string(vm, Value::Obj(o), &[], None)
}

fn rel_index(vm: &mut Vm, v: &Value, len: f64, default: f64) -> Res<f64> {
    if v.is_undefined() {
        return Ok(default);
    }
    let r = vm.to_integer_or_infinity(v)?;
    Ok(if r < 0.0 { (len + r).max(0.0) } else { r.min(len) })
}

fn array_slice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let start = rel_index(vm, &arg(args, 0), len, 0.0)?;
    let end = rel_index(vm, &arg(args, 1), len, len)?;
    let a = array_species_create(vm, o, (end - start).max(0.0))?;
    let mut n = 0.0;
    let mut k = start;
    while k < end {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            cdp_n(vm, a, n, v)?;
        }
        k += 1.0;
        n += 1.0;
    }
    set_len(vm, a, n)?;
    Ok(Value::Obj(a))
}

fn array_splice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let start = rel_index(vm, &arg(args, 0), len, 0.0)?;
    let del = if args.is_empty() {
        0.0
    } else if args.len() == 1 {
        len - start
    } else {
        let d = vm.to_integer_or_infinity(&arg(args, 1))?;
        d.max(0.0).min(len - start)
    };
    let items: Vec<Value> = args.iter().skip(2).cloned().collect();
    if len + items.len() as f64 - del > 9007199254740991.0 {
        return vm.type_error("array too long");
    }
    let removed = array_species_create(vm, o, del)?;
    let mut i = 0.0;
    while i < del {
        vm.charge()?;
        let from = key_n(start + i);
        if vm.has_property(o, &from)? {
            let v = vm.get(o, &from)?;
            cdp_n(vm, removed, i, v)?;
        }
        i += 1.0;
    }
    set_len(vm, removed, del)?;
    let ic = items.len() as f64;
    if ic < del {
        let mut k = start;
        while k < len - del {
            vm.charge()?;
            let from = key_n(k + del);
            let to = key_n(k + ic);
            if vm.has_property(o, &from)? {
                let v = vm.get(o, &from)?;
                vm.put(&Value::Obj(o), to, v, true)?;
            } else {
                delete_or_throw(vm, o, &to)?;
            }
            k += 1.0;
        }
        let mut k = len;
        while k > len - del + ic {
            vm.charge()?;
            delete_or_throw(vm, o, &key_n(k - 1.0))?;
            k -= 1.0;
        }
    } else if ic > del {
        let mut k = len - del;
        while k > start {
            vm.charge()?;
            let from = key_n(k + del - 1.0);
            let to = key_n(k + ic - 1.0);
            if vm.has_property(o, &from)? {
                let v = vm.get(o, &from)?;
                vm.put(&Value::Obj(o), to, v, true)?;
            } else {
                delete_or_throw(vm, o, &to)?;
            }
            k -= 1.0;
        }
    }
    for (j, v) in items.into_iter().enumerate() {
        vm.put_elem(o, start + j as f64, v)?;
    }
    set_len(vm, o, len - del + ic)?;
    Ok(Value::Obj(removed))
}

fn array_concat(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let a = array_species_create(vm, o, 0.0)?;
    let mut n = 0.0;
    let mut all = vec![Value::Obj(o)];
    all.extend_from_slice(args);
    for e in all {
        let spreadable = match &e {
            Value::Obj(eo) => {
                let s = vm.get(*eo, &PropKey::Sym(vm.wk.is_concat_spreadable))?;
                if s.is_undefined() { vm.is_array(&e)? } else { vm.to_boolean(&s) }
            }
            _ => false,
        };
        if spreadable {
            let Value::Obj(eo) = e else { continue };
            let len = len_of(vm, eo)?;
            if n + len > 9007199254740991.0 {
                return vm.type_error("array too long");
            }
            let mut k = 0.0;
            while k < len {
                vm.charge()?;
                if let Some(v) = vm.elem_opt(eo, k)? {
                    cdp_n(vm, a, n, v)?;
                }
                k += 1.0;
                n += 1.0;
            }
        } else {
            if n >= 9007199254740991.0 {
                return vm.type_error("array too long");
            }
            cdp_n(vm, a, n, e)?;
            n += 1.0;
        }
    }
    set_len(vm, a, n)?;
    Ok(Value::Obj(a))
}

fn array_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    if len == 0.0 {
        return Ok(Value::Num(-1.0));
    }
    let target = arg(args, 0);
    let mut k = rel_index(vm, &arg(args, 1), len, 0.0)?;
    while k < len {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            if vm.strict_equals(&v, &target) {
                return Ok(Value::Num(k));
            }
        }
        k += 1.0;
    }
    Ok(Value::Num(-1.0))
}

fn array_last_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    if len == 0.0 {
        return Ok(Value::Num(-1.0));
    }
    let target = arg(args, 0);
    let mut k = if args.len() > 1 {
        let f = vm.to_integer_or_infinity(&arg(args, 1))?;
        if f < 0.0 { len + f } else { f.min(len - 1.0) }
    } else {
        len - 1.0
    };
    while k >= 0.0 {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            if vm.strict_equals(&v, &target) {
                return Ok(Value::Num(k));
            }
        }
        k -= 1.0;
    }
    Ok(Value::Num(-1.0))
}

fn array_includes(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    if len == 0.0 {
        return Ok(Value::Bool(false));
    }
    let target = arg(args, 0);
    let mut k = rel_index(vm, &arg(args, 1), len, 0.0)?;
    while k < len {
        vm.charge()?;
        let v = vm.elem(o, k)?;
        let same = match (&v, &target) {
            (Value::Num(a), Value::Num(b)) => (a.is_nan() && b.is_nan()) || a == b,
            _ => vm.strict_equals(&v, &target),
        };
        if same {
            return Ok(Value::Bool(true));
        }
        k += 1.0;
    }
    Ok(Value::Bool(false))
}

/// Shared loop of forEach / map / filter / some / every / find / findIndex.
fn array_iterate(vm: &mut Vm, t: Value, args: &[Value], mode: u8) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.not_a_function(&f);
    }
    let this = arg(args, 1);
    let out = if mode == 1 {
        Some(array_species_create(vm, o, len)?)
    } else if mode == 2 {
        Some(array_species_create(vm, o, 0.0)?)
    } else {
        None
    };
    let mut to = 0.0;
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        let find = mode == 5 || mode == 6;
        let v = if find { Some(vm.elem(o, k)?) } else { vm.elem_opt(o, k)? };
        if let Some(v) = v {
            let r = vm.call(&f, this.clone(), &[v.clone(), Value::Num(k), Value::Obj(o)])?;
            match mode {
                1 => {
                    if let Some(a) = out {
                        cdp_n(vm, a, k, r)?;
                    }
                }
                2 => {
                    if vm.to_boolean(&r) {
                        if let Some(a) = out {
                            cdp_n(vm, a, to, v)?;
                            to += 1.0;
                        }
                    }
                }
                3 => {
                    if vm.to_boolean(&r) {
                        return Ok(Value::Bool(true));
                    }
                }
                4 => {
                    if !vm.to_boolean(&r) {
                        return Ok(Value::Bool(false));
                    }
                }
                5 => {
                    if vm.to_boolean(&r) {
                        return Ok(v);
                    }
                }
                6 => {
                    if vm.to_boolean(&r) {
                        return Ok(Value::Num(k));
                    }
                }
                _ => {}
            }
        }
        k += 1.0;
    }
    Ok(match mode {
        1 | 2 => out.map(Value::Obj).unwrap_or(Value::Undefined),
        3 => Value::Bool(false),
        4 => Value::Bool(true),
        6 => Value::Num(-1.0),
        _ => Value::Undefined,
    })
}

fn array_for_each(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 0)
}
fn array_map(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 1)
}
fn array_filter(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 2)
}
fn array_some(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 3)
}
fn array_every(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 4)
}
fn array_find(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 5)
}
fn array_find_index(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    array_iterate(vm, t, args, 6)
}

fn array_reduce(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.not_a_function(&f);
    }
    let mut k = 0.0;
    let mut acc = if args.len() > 1 {
        arg(args, 1)
    } else {
        loop {
            if k >= len {
                return vm.type_error("Reduce of empty array with no initial value");
            }
            let pk = key_n(k);
            k += 1.0;
            if vm.has_property(o, &pk)? {
                break vm.get(o, &pk)?;
            }
        }
    };
    while k < len {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            acc = vm.call(&f, Value::Undefined, &[acc, v, Value::Num(k), Value::Obj(o)])?;
        }
        k += 1.0;
    }
    Ok(acc)
}

/// DeletePropertyOrThrow.
fn delete_or_throw(vm: &mut Vm, o: ObjId, k: &PropKey) -> Res<()> {
    if vm.delete(o, k)? { Ok(()) } else { vm.type_error("Cannot delete property") }
}

fn array_reverse(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let mut lo = 0.0;
    while lo < (len / 2.0).floor() {
        vm.charge()?;
        let hi = len - lo - 1.0;
        let (lk, hk) = (key_n(lo), key_n(hi));
        let le = vm.has_property(o, &lk)?;
        let lv = if le { vm.get(o, &lk)? } else { Value::Undefined };
        let he = vm.has_property(o, &hk)?;
        let hv = if he { vm.get(o, &hk)? } else { Value::Undefined };
        if he {
            vm.put(&Value::Obj(o), lk, hv, true)?;
        } else if le {
            delete_or_throw(vm, o, &lk)?;
        }
        if le {
            vm.put(&Value::Obj(o), hk, lv, true)?;
        } else if he {
            delete_or_throw(vm, o, &hk)?;
        }
        lo += 1.0;
    }
    Ok(Value::Obj(o))
}

fn array_fill(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let start = rel_index(vm, &arg(args, 1), len, 0.0)?;
    let end = rel_index(vm, &arg(args, 2), len, len)?;
    let mut k = start;
    while k < end {
        vm.charge()?;
        vm.put(&Value::Obj(o), key_n(k), arg(args, 0), true)?;
        k += 1.0;
    }
    Ok(Value::Obj(o))
}

fn array_sort(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !f.is_undefined() && !vm.is_callable(&f) {
        let m = alloc::format!("The comparison function must be either a function or undefined: {}", vm.shown(&f));
        return vm.type_error(&m);
    }
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    // (Nothing to put in order: the others do not touch it either, and core-js takes a sort that does for a broken one.)
    if len < 2.0 {
        return Ok(Value::Obj(o));
    }
    let mut items = Vec::new();
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            items.push(v);
        }
        k += 1.0;
    }
    let sorted = merge_sort_values(vm, items, &f)?;
    let n = sorted.len();
    for (i, v) in sorted.into_iter().enumerate() {
        vm.put_elem(o, i as f64, v)?;
    }
    let mut k = n as f64;
    while k < len {
        vm.charge()?;
        delete_or_throw(vm, o, &key_n(k))?;
        k += 1.0;
    }
    Ok(Value::Obj(o))
}

/// A stable bottom-up merge sort with SortCompare (the comparator may throw).
fn merge_sort_values(vm: &mut Vm, items: Vec<Value>, f: &Value) -> Res<Vec<Value>> {
    let n = items.len();
    let mut a = items;
    let mut width = 1;
    while width < n {
        let mut out = Vec::with_capacity(n);
        let mut i = 0;
        while i < n {
            let mid = (i + width).min(n);
            let end = (i + 2 * width).min(n);
            let (mut l, mut r) = (i, mid);
            while l < mid && r < end {
                vm.charge()?;
                if sort_compare(vm, f, &a[r], &a[l])? < 0.0 {
                    out.push(a[r].clone());
                    r += 1;
                } else {
                    out.push(a[l].clone());
                    l += 1;
                }
            }
            out.extend_from_slice(&a[l..mid]);
            out.extend_from_slice(&a[r..end]);
            i = end;
        }
        a = out;
        width *= 2;
    }
    Ok(a)
}

fn sort_compare(vm: &mut Vm, f: &Value, a: &Value, b: &Value) -> Res<f64> {
    if a.is_undefined() && b.is_undefined() {
        return Ok(0.0);
    }
    if a.is_undefined() {
        return Ok(1.0);
    }
    if b.is_undefined() {
        return Ok(-1.0);
    }
    if !f.is_undefined() {
        let r = vm.call(f, Value::Undefined, &[a.clone(), b.clone()])?;
        let n = vm.to_number(&r)?;
        return Ok(if n.is_nan() { 0.0 } else { n });
    }
    let x = vm.to_string(a)?;
    let y = vm.to_string(b)?;
    Ok(match x.units().cmp(y.units()) {
        core::cmp::Ordering::Less => -1.0,
        core::cmp::Ordering::Equal => 0.0,
        core::cmp::Ordering::Greater => 1.0,
    })
}

fn make_array_iter(vm: &mut Vm, t: Value, kind: u8) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let p = vm.intr.array_iter_proto;
    let it = vm.alloc(Object::new(p, Kind::ArrayIter { obj: Value::Obj(o), next: 0, kind, done: false }));
    Ok(Value::Obj(it))
}

fn array_values(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    make_array_iter(vm, t, 1)
}
fn array_keys(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    make_array_iter(vm, t, 0)
}
fn array_entries(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    make_array_iter(vm, t, 2)
}

fn string_iter_next(vm: &mut Vm, t: Value, a: &[Value], n: Option<ObjId>) -> Res<Value> {
    let ok = matches!(&t, Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::ArrayIter { kind: 3, .. }));
    if !ok {
        return vm.type_error("not a String Iterator");
    }
    array_iter_next(vm, t, a, n)
}

fn array_iter_next(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(it) = t else { return vm.type_error("not an Array Iterator") };
    let v = array_iter_step(vm, it)?;
    let done = v.is_none();
    Ok(vm.create_iter_result(v.unwrap_or(Value::Undefined), done))
}

/// One step of an iterator whose `next` is the engine's own, without making the result object: None = not such
/// an iterator, Some(None) = done.
pub fn iter_direct(vm: &mut Vm, it: &Value, next: &Value) -> Option<Res<Option<Value>>> {
    let (Value::Obj(io), Value::Obj(no)) = (it, next) else { return None };
    let Kind::Native { f, .. } = vm.obj(*no).kind else { return None };
    // The realm of one of the engine's own functions is read straight from the table, as `Vm::fn_realm` would for
    // it (part 294).
    let realm = if vm.realms.is_empty() { vm.cur_realm } else { vm.fn_realms.get(no.0 as usize).copied().unwrap_or(0) as u32 };
    let is = |g: NativeFn| core::ptr::fn_addr_eq(f, g);
    // 0 array / string, 1 Map, 2 Set, 3 generator.
    let which = match &vm.obj(*io).kind {
        Kind::ArrayIter { kind: 3, .. } if is(string_iter_next) => 0,
        Kind::ArrayIter { kind: 0..=2, .. } if is(array_iter_next) => 0,
        Kind::CollIter { set: false, .. } if is(crate::collections::map_iter_next) => 1,
        Kind::CollIter { set: true, .. } if is(crate::collections::set_iter_next) => 2,
        Kind::Generator(g) if g.kind == 0 && is(generator_next) => 3,
        _ => return None,
    };
    let step = |vm: &mut Vm| match which {
        0 => array_iter_step(vm, *io),
        1 => crate::collections::iter_step(vm, *io, false),
        2 => crate::collections::iter_step(vm, *io, true),
        _ => vm.generator_step(it),
    };
    if realm == vm.cur_realm {
        return Some(step(vm));
    }
    if which == 3 {
        return None;
    }
    // `next` of another window: the step is done in its realm, as the call would (its errors, and the `[k, v]` of
    // `entries()`, are made there), only without the `{ value, done }` object (part 348).
    let here = vm.cur_realm;
    vm.switch_realm(realm);
    let r = step(vm);
    vm.switch_realm(here);
    Some(r)
}

/// `it` a values iterator of the engine over an array, not started, and `next` the engine's own (as `iter_direct`
/// would see them): the iterator, the array and its `length` (part 317).
pub fn own_array_iter(vm: &Vm, it: &Value, next: &Value) -> Option<(ObjId, ObjId, f64)> {
    let (Value::Obj(io), Value::Obj(no)) = (it, next) else { return None };
    let Kind::Native { f, .. } = vm.obj(*no).kind else { return None };
    if !core::ptr::fn_addr_eq(f, array_iter_next as NativeFn) || (!vm.realms.is_empty() && vm.fn_realms.get(no.0 as usize).copied().unwrap_or(0) as u32 != vm.cur_realm) {
        return None;
    }
    let Kind::ArrayIter { obj: Value::Obj(src), next: 0, kind: 1, done: false } = &vm.obj(*io).kind else { return None };
    let Kind::Array(_) = &vm.obj(*src).kind else { return None };
    Some((*io, *src, vm.array_len(*src)))
}

/// A step of a values iterator over a plain array, when the element is there below the length: one look at the array
/// (part 289). None = take the general path (23.1.5.1 %ArrayIteratorPrototype%.next, the same result).
fn array_iter_quick(vm: &mut Vm, it: ObjId) -> Option<Value> {
    let Kind::ArrayIter { obj: Value::Obj(src), next: idx, kind: 1, done: false } = &vm.obj(it).kind else { return None };
    let (src, idx) = (*src, *idx);
    let a = vm.obj(src);
    let Kind::Array(e) = &a.kind else { return None };
    let len = if a.bare != 0 {
        a.alen as f64
    } else {
        let Some(Prop { slot: Slot::Data(Value::Num(len)), .. }) = a.props.get_at(0, &vm.k_length) else { return None };
        *len
    };
    if idx as f64 >= len {
        return None;
    }
    let v = match e.get(idx as usize) {
        None | Some(Value::Empty) => return None,
        Some(v) => v.clone(),
    };
    if let Some(Object { kind: Kind::ArrayIter { next, .. }, .. }) = vm.obj_mut(it) {
        *next = idx + 1;
    }
    Some(v)
}

fn array_iter_step(vm: &mut Vm, it: ObjId) -> Res<Option<Value>> {
    if let Some(v) = array_iter_quick(vm, it) {
        return Ok(Some(v));
    }
    let (obj, idx, kind, done) = match &vm.obj(it).kind {
        Kind::ArrayIter { obj, next, kind, done } => (obj.clone(), *next, *kind, *done),
        _ => return vm.type_error("not an Array Iterator"),
    };
    if done {
        return Ok(None);
    }
    let len = match &obj {
        Value::Obj(o) if matches!(vm.obj(*o).kind, Kind::TypedArray(_)) => {
            let v = crate::typed::view_of(vm, *o);
            match v.and_then(|v| crate::typed::ta_length(vm, &v)) {
                Some(n) => n as f64,
                None => return vm.type_error("typed array is detached or out of bounds"),
            }
        }
        Value::Obj(o) => {
            if let Kind::String(s) = &vm.obj(*o).kind {
                if kind == 3 {
                    s.len() as f64
                } else {
                    len_of(vm, *o)?
                }
            } else {
                len_of(vm, *o)?
            }
        }
        _ => 0.0,
    };
    if idx as f64 >= len {
        if let Some(o) = vm.obj_mut(it) {
            if let Kind::ArrayIter { done, .. } = &mut o.kind {
                *done = true;
            }
        }
        return Ok(None);
    }
    let Value::Obj(src) = obj else { return Ok(None) };
    // kind 3 = string iterator (by code points).
    if kind == 3 {
        let Kind::String(s) = &vm.obj(src).kind else { return Ok(None) };
        let s = s.clone();
        let units = s.units();
        let i = idx as usize;
        let mut n = 1;
        if let (Some(&a), Some(&b)) = (units.get(i), units.get(i + 1)) {
            if (0xD800..0xDC00).contains(&a) && (0xDC00..0xE000).contains(&b) {
                n = 2;
            }
        }
        let piece = match units.get(i) {
            Some(&u) if n == 1 => vm.unit_str(u),
            _ => JsStr::from_slice(&units[i..(i + n).min(units.len())]),
        };
        if let Some(o) = vm.obj_mut(it) {
            if let Kind::ArrayIter { next, .. } = &mut o.kind {
                *next = idx + n as u32;
            }
        }
        return Ok(Some(Value::Str(piece)));
    }
    if let Some(o) = vm.obj_mut(it) {
        if let Kind::ArrayIter { next, .. } = &mut o.kind {
            *next = idx + 1;
        }
    }
    let v = match kind {
        0 => Value::Num(idx as f64),
        1 => vm.elem(src, idx as f64)?,
        _ => {
            let v = vm.elem(src, idx as f64)?;
            Value::Obj(vm.new_array(vec![Value::Num(idx as f64), v]))
        }
    };
    Ok(Some(v))
}

// ---------------------------------------------------------------------- String

fn this_string(vm: &mut Vm, t: &Value) -> Res<JsStr> {
    match t {
        Value::Str(s) => Ok(s.clone()),
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::String(s) => Ok(s.clone()),
            _ => vm.type_error("not a String"),
        },
        _ => vm.type_error("not a String"),
    }
}

fn coerce_string(vm: &mut Vm, t: &Value) -> Res<JsStr> {
    if t.is_nullish() {
        return vm.type_error("String.prototype method called on null or undefined");
    }
    vm.to_string(t)
}

fn string_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let s = if args.is_empty() {
        JsStr::from_str("")
    } else {
        match (&args[0], nt) {
            (Value::Sym(s), None) => {
                let d = vm.symbols.get(s.0 as usize).and_then(|i| i.description.clone()).unwrap_or_else(|| JsStr::from_str(""));
                JsStr::from_str("Symbol(").concat(&d).concat(&JsStr::from_str(")"))
            }
            (v, _) => vm.to_string(v)?,
        }
    };
    match nt {
        None => Ok(Value::Str(s)),
        Some(nt) => {
            let dp = vm.intr.string_proto;
            let p = vm.proto_from_ctor(nt, dp)?;
            let o = vm.alloc(Object::new(p, Kind::String(s.clone())));
            value_prop(vm, o, "length", Value::Num(s.len() as f64), false, false, false);
            Ok(Value::Obj(o))
        }
    }
}

fn string_from_char_code(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut v = Vec::new();
    for a in args {
        let n = vm.to_number(a)?;
        v.push(to_uint32(n) as u16);
    }
    Ok(Value::Str(JsStr::from_units(v)))
}

fn string_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Str(this_string(vm, &t)?))
}

fn string_char_at(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let p = vm.to_integer_or_infinity(&arg(args, 0))?;
    if p < 0.0 || p >= s.len() as f64 {
        return Ok(Value::str(""));
    }
    Ok(Value::Str(JsStr::from_slice(&[s.units()[p as usize]])))
}

fn string_char_code_at(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let p = vm.to_integer_or_infinity(&arg(args, 0))?;
    if p < 0.0 || p >= s.len() as f64 {
        return Ok(Value::Num(f64::NAN));
    }
    Ok(Value::Num(s.units()[p as usize] as f64))
}

fn find_units(h: &[u16], n: &[u16], from: usize) -> Option<usize> {
    if n.is_empty() {
        return if from <= h.len() { Some(from) } else { None };
    }
    if n.len() > h.len() {
        return None;
    }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}

fn string_index_of(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let n = vm.to_string(&arg(args, 0))?;
    let p = vm.to_integer_or_infinity(&arg(args, 1))?.max(0.0).min(s.len() as f64) as usize;
    Ok(Value::Num(find_units(s.units(), n.units(), p).map(|i| i as f64).unwrap_or(-1.0)))
}

fn string_includes(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let n = vm.to_string(&arg(args, 0))?;
    let p = vm.to_integer_or_infinity(&arg(args, 1))?.max(0.0).min(s.len() as f64) as usize;
    Ok(Value::Bool(find_units(s.units(), n.units(), p).is_some()))
}

fn string_starts_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let n = vm.to_string(&arg(args, 0))?;
    let p = vm.to_integer_or_infinity(&arg(args, 1))?.max(0.0).min(s.len() as f64) as usize;
    Ok(Value::Bool(s.units()[p..].starts_with(n.units())))
}

fn string_ends_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let n = vm.to_string(&arg(args, 0))?;
    let e = if arg(args, 1).is_undefined() { s.len() } else { vm.to_integer_or_infinity(&arg(args, 1))?.max(0.0).min(s.len() as f64) as usize };
    Ok(Value::Bool(s.units()[..e].ends_with(n.units())))
}

fn string_slice(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let len = s.len() as f64;
    let a = rel_index(vm, &arg(args, 0), len, 0.0)? as usize;
    let b = rel_index(vm, &arg(args, 1), len, len)? as usize;
    if a >= b {
        return Ok(Value::str(""));
    }
    Ok(Value::Str(JsStr::from_slice(&s.units()[a..b])))
}

fn string_substring(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let len = s.len() as f64;
    let a = vm.to_integer_or_infinity(&arg(args, 0))?.max(0.0).min(len);
    let b = if arg(args, 1).is_undefined() { len } else { vm.to_integer_or_infinity(&arg(args, 1))?.max(0.0).min(len) };
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    Ok(Value::Str(JsStr::from_slice(&s.units()[x as usize..y as usize])))
}

fn string_to_upper(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    Ok(Value::str(&s.to_rust().to_uppercase()))
}

fn string_to_lower(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    Ok(Value::str(&s.to_rust().to_lowercase()))
}

fn string_trim(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let u = s.units();
    let ws = |c: u16| char::from_u32(c as u32).is_some_and(|c| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c));
    let mut a = 0;
    while a < u.len() && ws(u[a]) {
        a += 1;
    }
    let mut b = u.len();
    while b > a && ws(u[b - 1]) {
        vm.charge()?;
        b -= 1;
    }
    Ok(Value::Str(JsStr::from_slice(&u[a..b])))
}

fn string_split(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let lim = if arg(args, 1).is_undefined() { u32::MAX } else { to_uint32(vm.to_number(&arg(args, 1))?) };
    let sep = arg(args, 0);
    if sep.is_undefined() {
        let v = if lim == 0 { Vec::new() } else { vec![Value::Str(s)] };
        return Ok(Value::Obj(vm.new_array(v)));
    }
    let sep = vm.to_string(&sep)?;
    let mut out = Vec::new();
    if lim == 0 {
        return Ok(Value::Obj(vm.new_array(out)));
    }
    let u = s.units();
    if sep.is_empty() {
        for &c in u.iter().take(lim as usize) {
            out.push(Value::Str(JsStr::from_slice(&[c])));
        }
        return Ok(Value::Obj(vm.new_array(out)));
    }
    let mut start = 0;
    while let Some(i) = find_units(u, sep.units(), start) {
        vm.charge()?;
        out.push(Value::Str(JsStr::from_slice(&u[start..i])));
        if out.len() as u32 >= lim {
            return Ok(Value::Obj(vm.new_array(out)));
        }
        start = i + sep.len();
    }
    out.push(Value::Str(JsStr::from_slice(&u[start..])));
    Ok(Value::Obj(vm.new_array(out)))
}

fn string_repeat(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let n = vm.to_integer_or_infinity(&arg(args, 0))?;
    if n < 0.0 || n.is_infinite() {
        let m = alloc::format!("Invalid count value: {}", vm.shown(&arg(args, 0)));
        return vm.throw("RangeError", &m);
    }
    if s.len() as f64 * n > (1u64 << 28) as f64 {
        return vm.throw("RangeError", "Invalid string length");
    }
    if s.is_empty() || n == 0.0 {
        return Ok(Value::str(""));
    }
    let mut v = Vec::with_capacity(s.len() * n as usize);
    for _ in 0..n as usize {
        vm.charge()?;
        v.extend_from_slice(s.units());
    }
    Ok(Value::Str(JsStr::from_units(v)))
}

fn string_iterator(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = coerce_string(vm, &t)?;
    let so = vm.to_object(&Value::Str(s))?;
    let p = vm.intr.string_iter_proto;
    let it = vm.alloc(Object::new(p, Kind::ArrayIter { obj: Value::Obj(so), next: 0, kind: 3, done: false }));
    Ok(Value::Obj(it))
}

// ---------------------------------------------------------------------- Number, Boolean

fn number_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let n = if args.is_empty() {
        0.0
    } else {
        match vm.to_numeric(&args[0])? {
            Value::BigInt(b) => b.to_f64(),
            Value::Num(n) => n,
            _ => f64::NAN,
        }
    };
    match nt {
        None => Ok(Value::Num(n)),
        Some(nt) => {
            let dp = vm.intr.number_proto;
            let p = vm.proto_from_ctor(nt, dp)?;
            Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Number(n)))))
        }
    }
}

pub fn this_number(vm: &mut Vm, t: &Value) -> Res<f64> {
    match t {
        Value::Num(n) => Ok(*n),
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::Number(n) => Ok(*n),
            _ => vm.type_error("not a Number"),
        },
        _ => vm.type_error("not a Number"),
    }
}

fn this_bigint(vm: &mut Vm, t: &Value) -> Res<alloc::rc::Rc<crate::bigint::BigInt>> {
    match t {
        Value::BigInt(b) => Ok(b.clone()),
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::BigInt(Value::BigInt(b)) => Ok(b.clone()),
            _ => vm.type_error("not a BigInt"),
        },
        _ => vm.type_error("not a BigInt"),
    }
}

fn bigint_value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::BigInt(this_bigint(vm, &t)?))
}

fn bigint_to_string(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_bigint(vm, &t)?;
    let r = if arg(args, 0).is_undefined() { 10.0 } else { vm.to_integer_or_infinity(&arg(args, 0))? };
    if !(2.0..=36.0).contains(&r) {
        return vm.throw("RangeError", "toString() radix argument must be between 2 and 36");
    }
    vm.charge_n((x.mag.len() * x.mag.len() / 64) as u64)?;
    Ok(Value::str(&x.to_string_radix(r as u32)))
}

fn bigint_to_locale_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_bigint(vm, &t)?;
    Ok(Value::str(&x.to_string_radix(10)))
}

fn number_value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(this_number(vm, &t)?))
}

fn number_to_string_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_number(vm, &t)?;
    let r = if arg(args, 0).is_undefined() { 10.0 } else { vm.to_integer_or_infinity(&arg(args, 0))? };
    if !(2.0..=36.0).contains(&r) {
        return vm.throw("RangeError", "toString() radix argument must be between 2 and 36");
    }
    if r == 10.0 || !x.is_finite() {
        return Ok(Value::str(&number_to_string(x)));
    }
    // Integer part exactly, fraction to 52 digits.
    let radix = r as u32;
    let neg = x < 0.0;
    let mut v = x.abs();
    let mut int = v.trunc();
    v -= int;
    let mut digits = Vec::new();
    if int == 0.0 {
        digits.push('0');
    }
    while int > 0.0 {
        vm.charge()?;
        let d = (int % radix as f64) as u32;
        digits.push(core::char::from_digit(d, radix).unwrap_or('0'));
        int = (int / radix as f64).trunc();
    }
    digits.reverse();
    let mut s: String = digits.into_iter().collect();
    if v > 0.0 {
        s.push('.');
        for _ in 0..52 {
            vm.charge()?;
            v *= radix as f64;
            let d = v.trunc() as u32;
            s.push(core::char::from_digit(d, radix).unwrap_or('0'));
            v -= d as f64;
            if v == 0.0 {
                break;
            }
        }
    }
    if neg {
        s.insert(0, '-');
    }
    Ok(Value::str(&s))
}

fn number_to_fixed(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = this_number(vm, &t)?;
    let f = vm.to_integer_or_infinity(&arg(args, 0))?;
    if !(0.0..=100.0).contains(&f) {
        return vm.throw("RangeError", "toFixed() digits argument must be between 0 and 100");
    }
    if !x.is_finite() || x.abs() >= 1e21 {
        return Ok(Value::str(&number_to_string(x)));
    }
    Ok(Value::str(&crate::extras::to_fixed(x, f as usize)))
}

fn number_is_integer(_vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Num(n) if n.is_finite() && n.trunc() == n)))
}
fn number_is_safe_integer(_vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Num(n) if n.is_finite() && n.trunc() == n && n.abs() <= 9007199254740991.0)))
}
fn number_is_nan(_vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Num(n) if n.is_nan())))
}
fn number_is_finite(_vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(arg(args, 0), Value::Num(n) if n.is_finite())))
}

fn boolean_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let b = vm.to_boolean(&arg(args, 0));
    match nt {
        None => Ok(Value::Bool(b)),
        Some(nt) => {
            let dp = vm.intr.boolean_proto;
            let p = vm.proto_from_ctor(nt, dp)?;
            Ok(Value::Obj(vm.alloc(Object::new(p, Kind::Boolean(b)))))
        }
    }
}

fn this_bool(vm: &mut Vm, t: &Value) -> Res<bool> {
    match t {
        Value::Bool(b) => Ok(*b),
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::Boolean(b) => Ok(*b),
            _ => vm.type_error("not a Boolean"),
        },
        _ => vm.type_error("not a Boolean"),
    }
}

fn boolean_to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::str(if this_bool(vm, &t)? { "true" } else { "false" }))
}

fn boolean_value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(this_bool(vm, &t)?))
}

// ---------------------------------------------------------------------- Math

fn num_arg(vm: &mut Vm, args: &[Value], i: usize) -> Res<f64> {
    vm.to_number(&arg(args, i))
}

fn math_abs(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(num_arg(vm, args, 0)?.abs()))
}
fn math_floor(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num_arg(vm, args, 0)?;
    Ok(Value::Num(if x == 0.0 { x } else { crate::math::floor(x) }))
}
fn math_ceil(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num_arg(vm, args, 0)?;
    let r = crate::math::ceil(x);
    Ok(Value::Num(if r == 0.0 && x < 0.0 { -0.0 } else if x == 0.0 { x } else { r }))
}
fn math_round(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num_arg(vm, args, 0)?;
    if !x.is_finite() || x == 0.0 {
        return Ok(Value::Num(x));
    }
    if x < 0.0 && x >= -0.5 {
        return Ok(Value::Num(-0.0));
    }
    let f = crate::math::floor(x);
    Ok(Value::Num(if x - f >= 0.5 { f + 1.0 } else { f }))
}
fn math_trunc(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(num_arg(vm, args, 0)?.trunc()))
}
fn math_sign(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num_arg(vm, args, 0)?;
    Ok(Value::Num(if x.is_nan() || x == 0.0 { x } else if x > 0.0 { 1.0 } else { -1.0 }))
}
fn math_sqrt(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let x = num_arg(vm, args, 0)?;
    Ok(Value::Num(if x == 0.0 || x.is_nan() { x } else if x == f64::INFINITY { x } else { crate::math::sqrt(x) }))
}
fn math_pow(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let a = num_arg(vm, args, 0)?;
    let b = num_arg(vm, args, 1)?;
    vm.binary(crate::ast::BinOp::Exp, Value::Num(a), Value::Num(b))
}
fn math_max(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut r = f64::NEG_INFINITY;
    let mut nan = false;
    for i in 0..args.len() {
        vm.charge()?;
        let x = num_arg(vm, args, i)?;
        if x.is_nan() {
            nan = true;
        } else if x > r || (x == 0.0 && r == 0.0 && !x.is_sign_negative()) {
            r = x;
        }
    }
    Ok(Value::Num(if nan { f64::NAN } else { r }))
}
fn math_min(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut r = f64::INFINITY;
    let mut nan = false;
    for i in 0..args.len() {
        vm.charge()?;
        let x = num_arg(vm, args, i)?;
        if x.is_nan() {
            nan = true;
        } else if x < r || (x == 0.0 && r == 0.0 && x.is_sign_negative()) {
            r = x;
        }
    }
    Ok(Value::Num(if nan { f64::NAN } else { r }))
}
fn math_random(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let r = vm.host.random_u64();
    Ok(Value::Num((r >> 11) as f64 / (1u64 << 53) as f64))
}

// ---------------------------------------------------------------------- Reflect (in part)

fn reflect_get_prototype_of(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Reflect.getPrototypeOf called on non-object") };
    Ok(vm.get_proto(o)?.map(Value::Obj).unwrap_or(Value::Null))
}

fn reflect_own_keys(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Reflect.ownKeys called on non-object") };
    let keys = vm.own_keys(o)?;
    let v: Vec<Value> = keys.into_iter().map(|k| k.to_value()).collect();
    Ok(Value::Obj(vm.new_array(v)))
}

pub fn reflect_apply(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("Reflect.apply target is not callable");
    }
    if !matches!(arg(args, 2), Value::Obj(_)) {
        return vm.type_error("CreateListFromArrayLike called on non-object");
    }
    let a = passed_list(vm, &arg(args, 2))?;
    vm.call(&f, arg(args, 1), &a)
}

fn reflect_construct(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !vm.is_constructor(&f) {
        return vm.type_error("Reflect.construct target is not a constructor");
    }
    let nt = if args.len() > 2 { arg(args, 2) } else { f.clone() };
    if !vm.is_constructor(&nt) {
        return vm.type_error("Reflect.construct newTarget is not a constructor");
    }
    if !matches!(arg(args, 1), Value::Obj(_)) {
        return vm.type_error("CreateListFromArrayLike called on non-object");
    }
    let a = create_list_from_array_like(vm, &arg(args, 1))?;
    vm.construct(&f, &a, nt.as_obj())
}

fn reflect_has(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Reflect.has called on non-object") };
    let k = vm.to_property_key(&arg(args, 1))?;
    Ok(Value::Bool(vm.has_property(o, &k)?))
}

fn reflect_define_property(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = arg(args, 0) else { return vm.type_error("Reflect.defineProperty called on non-object") };
    let k = vm.to_property_key(&arg(args, 1))?;
    let d = to_desc(vm, &arg(args, 2))?;
    Ok(Value::Bool(vm.define_own_property(o, k, d)?))
}

fn reflect_target(vm: &mut Vm, args: &[Value], name: &str) -> Res<ObjId> {
    match arg(args, 0) {
        Value::Obj(o) => Ok(o),
        _ => {
            let m = alloc::format!("Reflect.{name} called on non-object");
            vm.type_error(&m)
        }
    }
}

fn reflect_delete_property(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "deleteProperty")?;
    let k = vm.to_property_key(&arg(args, 1))?;
    Ok(Value::Bool(vm.delete(o, &k)?))
}

fn reflect_get(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "get")?;
    let k = vm.to_property_key(&arg(args, 1))?;
    let r = if args.len() > 2 { args[2].clone() } else { Value::Obj(o) };
    vm.get_with_receiver(o, &k, r)
}

fn reflect_get_own_property_descriptor(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "getOwnPropertyDescriptor")?;
    let k = vm.to_property_key(&arg(args, 1))?;
    match vm.get_own_prop(o, &k)? {
        Some(d) => Ok(from_desc(vm, &d)),
        None => Ok(Value::Undefined),
    }
}

fn reflect_is_extensible(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "isExtensible")?;
    Ok(Value::Bool(vm.is_extensible(o)?))
}

fn reflect_prevent_extensions(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "preventExtensions")?;
    Ok(Value::Bool(vm.prevent_ext(o)?))
}

fn reflect_set(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "set")?;
    let k = vm.to_property_key(&arg(args, 1))?;
    let r = if args.len() > 3 { args[3].clone() } else { Value::Obj(o) };
    Ok(Value::Bool(vm.set(o, k, arg(args, 2), r)?))
}

fn reflect_set_prototype_of(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = reflect_target(vm, args, "setPrototypeOf")?;
    let proto = match arg(args, 1) {
        Value::Obj(p) => Some(p),
        Value::Null => None,
        v => return bad_proto(vm, &v),
    };
    Ok(Value::Bool(vm.set_proto(o, proto)?))
}

// ---------------------------------------------------------------------- binary data (25.1 - 25.3, 23.2)

fn setup_binary_data(vm: &mut Vm) {
    use crate::typed as ty;
    let object_proto = vm.intr.object_proto;
    let tag = vm.wk.to_string_tag;
    let sp = vm.wk.species;
    let set_tag = |vm: &mut Vm, o: ObjId, name: &str| {
        if let Some(obj) = vm.obj_mut(o) {
            obj.props.insert(PropKey::Sym(tag), Prop::data(Value::str(name), false, false, true));
        }
    };
    // ArrayBuffer
    let abp = vm.new_object(object_proto);
    vm.intr.arraybuffer_proto = Some(abp);
    let abc = ctor(vm, "ArrayBuffer", 1, ty::ab_construct, abp);
    vm.intr.arraybuffer_ctor = Some(abc);
    method(vm, abc, "isView", 1, ty::ab_is_view);
    getter(vm, abc, PropKey::Sym(sp), "get [Symbol.species]", return_this);
    getter(vm, abp, PropKey::from_str("byteLength"), "get byteLength", ty::ab_byte_length);
    getter(vm, abp, PropKey::from_str("detached"), "get detached", ty::ab_detached);
    getter(vm, abp, PropKey::from_str("maxByteLength"), "get maxByteLength", ty::ab_max_byte_length);
    getter(vm, abp, PropKey::from_str("resizable"), "get resizable", ty::ab_resizable);
    method(vm, abp, "resize", 1, ty::ab_resize);
    method(vm, abp, "slice", 2, ty::ab_slice);
    method(vm, abp, "transfer", 0, ty::ab_transfer);
    method(vm, abp, "transferToFixedLength", 0, ty::ab_transfer_fixed);
    method(vm, abp, "transferToImmutable", 0, ty::ab_transfer_immutable);
    method(vm, abp, "sliceToImmutable", 2, ty::ab_slice_immutable);
    getter(vm, abp, PropKey::from_str("immutable"), "get immutable", ty::ab_immutable);
    set_tag(vm, abp, "ArrayBuffer");
    // SharedArrayBuffer
    let sabp = vm.new_object(object_proto);
    vm.intr.sab_proto = Some(sabp);
    let sabc = ctor(vm, "SharedArrayBuffer", 1, ty::sab_construct, sabp);
    vm.intr.sab_ctor = Some(sabc);
    getter(vm, sabc, PropKey::Sym(sp), "get [Symbol.species]", return_this);
    getter(vm, sabp, PropKey::from_str("byteLength"), "get byteLength", ty::sab_byte_length);
    getter(vm, sabp, PropKey::from_str("growable"), "get growable", ty::sab_growable);
    getter(vm, sabp, PropKey::from_str("maxByteLength"), "get maxByteLength", ty::sab_max_byte_length);
    method(vm, sabp, "grow", 1, ty::sab_grow);
    method(vm, sabp, "slice", 2, ty::sab_slice);
    set_tag(vm, sabp, "SharedArrayBuffer");
    // %TypedArray%
    let tap = vm.new_object(object_proto);
    vm.intr.typed_array_proto = Some(tap);
    let tac = vm.make_native("TypedArray", 0, ty::typed_array_abstract, true);
    value_prop(vm, tac, "prototype", Value::Obj(tap), false, false, false);
    value_prop(vm, tap, "constructor", Value::Obj(tac), true, false, true);
    method(vm, tac, "from", 1, ty::ta_from);
    method(vm, tac, "of", 0, ty::ta_of);
    getter(vm, tac, PropKey::Sym(sp), "get [Symbol.species]", return_this);
    getter(vm, tap, PropKey::from_str("buffer"), "get buffer", ty::ta_buffer);
    getter(vm, tap, PropKey::from_str("byteLength"), "get byteLength", ty::ta_byte_length);
    getter(vm, tap, PropKey::from_str("byteOffset"), "get byteOffset", ty::ta_byte_offset);
    getter(vm, tap, PropKey::from_str("length"), "get length", ty::ta_length_getter);
    getter(vm, tap, PropKey::Sym(tag), "get [Symbol.toStringTag]", ty::ta_to_string_tag);
    for (n, l, f) in [
        ("at", 1, ty::ta_at as NativeFn),
        ("copyWithin", 2, ty::ta_copy_within),
        ("entries", 0, ty::ta_entries),
        ("every", 1, ty::ta_every),
        ("fill", 1, ty::ta_fill),
        ("filter", 1, ty::ta_filter),
        ("find", 1, ty::ta_find),
        ("findIndex", 1, ty::ta_find_index),
        ("findLast", 1, ty::ta_find_last),
        ("findLastIndex", 1, ty::ta_find_last_index),
        ("forEach", 1, ty::ta_for_each),
        ("includes", 1, ty::ta_includes),
        ("indexOf", 1, ty::ta_index_of),
        ("join", 1, ty::ta_join),
        ("keys", 0, ty::ta_keys),
        ("lastIndexOf", 1, ty::ta_last_index_of),
        ("map", 1, ty::ta_map),
        ("reduce", 1, ty::ta_reduce),
        ("reduceRight", 1, ty::ta_reduce_right),
        ("reverse", 0, ty::ta_reverse),
        ("set", 1, ty::ta_set_method),
        ("slice", 2, ty::ta_slice),
        ("some", 1, ty::ta_some),
        ("sort", 1, ty::ta_sort),
        ("subarray", 2, ty::ta_subarray),
        ("toLocaleString", 0, ty::ta_to_locale_string),
        ("toReversed", 0, ty::ta_to_reversed),
        ("toSorted", 1, ty::ta_to_sorted),
        ("with", 2, ty::ta_with),
    ] {
        method(vm, tap, n, l, f);
    }
    let values = method(vm, tap, "values", 0, ty::ta_values);
    let itsym = vm.wk.iterator;
    value_prop_sym(vm, tap, itsym, Value::Obj(values));
    let array_to_string = vm.intr.array_proto.map(|ap| vm.obj(ap).props.get(&PropKey::from_str("toString")).map(|p| p.slot.clone()));
    if let Some(Some(Slot::Data(f))) = array_to_string {
        value_prop(vm, tap, "toString", f, true, false, true);
    }
    // The twelve constructors.
    vm.intr.ta_ctors = vec![None; 12];
    vm.intr.ta_protos = vec![None; 12];
    for (i, t) in ty::ALL.iter().enumerate() {
        let p = vm.new_object(Some(tap));
        let c = vm.make_native(t.name(), 3, ty::ta_construct, true);
        if let Some(o) = vm.obj_mut(c) {
            o.proto = Some(tac);
            if let Kind::Native { data, .. } = &mut o.kind {
                *data = Value::Num(i as f64);
            }
        }
        value_prop(vm, c, "prototype", Value::Obj(p), false, false, false);
        value_prop(vm, p, "constructor", Value::Obj(c), true, false, true);
        let bpe = Value::Num(t.size() as f64);
        value_prop(vm, c, "BYTES_PER_ELEMENT", bpe.clone(), false, false, false);
        value_prop(vm, p, "BYTES_PER_ELEMENT", bpe, false, false, false);
        let g = vm.global;
        value_prop(vm, g, t.name(), Value::Obj(c), true, false, true);
        vm.intr.ta_ctors[i] = Some(c);
        vm.intr.ta_protos[i] = Some(p);
    }
    // DataView
    let dvp = vm.new_object(object_proto);
    vm.intr.dataview_proto = Some(dvp);
    ctor(vm, "DataView", 1, ty::dv_construct, dvp);
    getter(vm, dvp, PropKey::from_str("buffer"), "get buffer", ty::dv_buffer);
    getter(vm, dvp, PropKey::from_str("byteLength"), "get byteLength", ty::dv_byte_length);
    getter(vm, dvp, PropKey::from_str("byteOffset"), "get byteOffset", ty::dv_byte_offset);
    for (i, t) in ty::ALL.iter().enumerate() {
        if *t == ty::Ty::U8C {
            continue;
        }
        for (get, f) in [(true, ty::dv_get as NativeFn), (false, ty::dv_set)] {
            let name = alloc::format!("{}{}", if get { "get" } else { "set" }, ty::dv_stem(*t));
            let m = method_dyn(vm, dvp, &name, if get { 1 } else { 2 }, f);
            if let Some(o) = vm.obj_mut(m) {
                if let Kind::Native { data, .. } = &mut o.kind {
                    *data = Value::Num(i as f64);
                }
            }
        }
    }
    set_tag(vm, dvp, "DataView");
    // Atomics (25.4)
    let at = vm.new_object(object_proto);
    let g = vm.global;
    value_prop(vm, g, "Atomics", Value::Obj(at), true, false, true);
    for (n, l, f) in [
        ("add", 3, ty::atomics_add as NativeFn),
        ("and", 3, ty::atomics_and),
        ("compareExchange", 4, ty::atomics_compare_exchange),
        ("exchange", 3, ty::atomics_exchange),
        ("isLockFree", 1, ty::atomics_is_lock_free),
        ("load", 2, ty::atomics_load),
        ("notify", 3, ty::atomics_notify),
        ("or", 3, ty::atomics_or),
        ("pause", 0, ty::atomics_pause),
        ("store", 3, ty::atomics_store),
        ("sub", 3, ty::atomics_sub),
        ("wait", 4, ty::atomics_wait),
        ("waitAsync", 4, ty::atomics_wait_async),
        ("xor", 3, ty::atomics_xor),
    ] {
        method(vm, at, n, l, f);
    }
    set_tag(vm, at, "Atomics");
}

// ---------------------------------------------------------------------- $262 (the test262 host object)

/// Defines `$262` (test262 INTERPRETING.md): global, evalScript, gc; realms and agents are not supported.
pub fn setup_test262(vm: &mut Vm) {
    let p = vm.intr.object_proto;
    let o = vm.new_object(p);
    let g = vm.global;
    value_prop(vm, g, "$262", Value::Obj(o), true, false, true);
    value_prop(vm, o, "global", Value::Obj(g), true, false, true);
    method(vm, o, "evalScript", 1, t262_eval_script);
    method(vm, o, "gc", 0, t262_gc);
    method(vm, o, "createRealm", 0, t262_create_realm);
    let dda = vm.make_native("", 0, t262_htmldda_call, false);
    vm.htmldda.push(dda);
    value_prop(vm, o, "IsHTMLDDA", Value::Obj(dda), true, false, true);
    method(vm, o, "detachArrayBuffer", 1, t262_detach);
    let ams = abstract_module_source(vm);
    value_prop(vm, o, "AbstractModuleSource", Value::Obj(ams), true, false, true);
    let agent = vm.new_object(p);
    value_prop(vm, o, "agent", Value::Obj(agent), true, false, true);
}

/// %AbstractModuleSource% (28.3, source phase imports); the host says which modules have a source object
/// (`Host::load_module_source`).
pub fn abstract_module_source(vm: &mut Vm) -> ObjId {
    if let Some(c) = vm.intr.abstract_module_source {
        return c;
    }
    fn construct(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
        vm.type_error("AbstractModuleSource is not a constructor for scripts")
    }
    /// The [[ModuleSourceClassName]] of a module source object.
    fn tag(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
        Ok(match &t {
            Value::Obj(o) => match &vm.obj(*o).kind {
                Kind::ModuleSource(name) => Value::Str(name.clone()),
                _ => Value::Undefined,
            },
            _ => Value::Undefined,
        })
    }
    let op = vm.intr.object_proto;
    let p = vm.new_object(op);
    let c = vm.make_native("AbstractModuleSource", 0, construct, true);
    value_prop(vm, c, "prototype", Value::Obj(p), false, false, false);
    value_prop(vm, p, "constructor", Value::Obj(c), true, false, true);
    let k = vm.wk.to_string_tag;
    getter(vm, p, PropKey::Sym(k), "get [Symbol.toStringTag]", tag);
    vm.intr.abstract_module_source = Some(c);
    c
}

/// A module source object of class `name`: %AbstractModuleSource%.prototype <- its class's prototype <- it.
pub fn new_module_source(vm: &mut Vm, name: &str) -> Res<ObjId> {
    let c = abstract_module_source(vm);
    let Value::Obj(base) = vm.get(c, &vm.key("prototype"))? else { return vm.type_error("bad %AbstractModuleSource%") };
    let p = vm.new_object(Some(base));
    Ok(vm.alloc(Object::new(Some(p), Kind::ModuleSource(JsStr::from_str(name)))))
}

fn t262_eval_script(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let src = vm.to_string(&arg(args, 0))?;
    vm.eval_script_text(src.units())
}

/// Calling the [[IsHTMLDDA]] object with no argument or "" returns null (INTERPRETING.md).
fn t262_htmldda_call(_vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Null)
}

fn t262_gc(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if vm.native_depth <= 1 {
        vm.gc();
    }
    Ok(Value::Undefined)
}

fn t262_detach(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    crate::typed::detach(vm, &arg(args, 0))?;
    Ok(Value::Null)
}

/// $262.createRealm(): the `$262` object of a new realm.
fn t262_create_realm(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if vm.realms.len() > 64 {
        return vm.fatal(crate::JsError::OutOfMemory);
    }
    let g = vm.create_realm();
    vm.get(g, &vm.key("$262"))
}

// ---------------------------------------------------------------------- Array, the rest (23.1)

/// CreateDataPropertyOrThrow.
fn cdp(vm: &mut Vm, o: ObjId, k: PropKey, v: Value) -> Res<()> {
    if !vm.create_data(o, k, v)? {
        return vm.type_error("Cannot define array element");
    }
    Ok(())
}

/// ArrayCreate(length) with the RangeError for lengths over 2^32 - 1.
/// Would ArraySpeciesCreate (10.4.2.3) with `original` reach ArrayCreate without running any code (part 319)? Yes when
/// it is a plain array of this realm: its prototype is this realm's `Array.prototype`, whose `constructor` is still
/// this realm's `Array` (a data property, and none of its own), and `Array[Symbol.species]` is still the engine's getter.
fn plain_species(vm: &Vm, original: ObjId) -> bool {
    let (Some(ap), Some(ac)) = (vm.intr.array_proto, vm.intr.array_ctor) else { return false };
    let o = vm.obj(original);
    if !matches!(o.kind, Kind::Array(_)) || o.proto != Some(ap) || !o.props.is_empty() && o.props.get(&vm.keys.constructor).is_some() {
        return false;
    }
    if !matches!(vm.obj(ap).props.get_hinted(&vm.keys.constructor, &vm.iter_places[2]), Some(Prop { slot: Slot::Data(Value::Obj(c)), .. }) if *c == ac) {
        return false;
    }
    let Some(Prop { slot: Slot::Accessor { get: Some(g), .. }, .. }) = vm.obj(ac).props.get_hinted(&PropKey::Sym(vm.wk.species), &vm.iter_places[3]) else { return false };
    matches!(vm.obj(*g).kind, Kind::Native { f, .. } if core::ptr::fn_addr_eq(f, return_this as NativeFn))
}

fn array_create(vm: &mut Vm, len: f64) -> Res<ObjId> {
    if len > 4294967295.0 {
        return vm.throw("RangeError", "Invalid array length");
    }
    // Room for the elements that usually follow (part 319).
    let a = vm.new_array(Vec::with_capacity((len as usize).min(4096)));
    // A new array is bare: its `length` is set beside (part 318), no code can see it yet.
    if let Some(o) = vm.obj_mut(a) {
        o.alen = len as u32;
    }
    Ok(a)
}

/// ArraySpeciesCreate(originalArray, length).
fn array_species_create(vm: &mut Vm, original: ObjId, len: f64) -> Res<ObjId> {
    if plain_species(vm, original) {
        return array_create(vm, len);
    }
    if !vm.is_array(&Value::Obj(original))? {
        return array_create(vm, len);
    }
    let mut c = vm.get(original, &vm.key("constructor"))?;
    // A constructor that is another realm's %Array% counts as undefined (ArraySpeciesCreate step 4).
    if let Value::Obj(co) = c {
        if vm.is_constructor(&c) {
            let r = vm.get_function_realm(co)?;
            if r != vm.cur_realm && vm.realms.get(r as usize).and_then(|st| st.intr.array_ctor) == Some(co) {
                c = Value::Undefined;
            }
        }
    }
    if let Value::Obj(co) = c {
        let sp = vm.wk.species;
        c = vm.get(co, &PropKey::Sym(sp))?;
        if matches!(c, Value::Null) {
            c = Value::Undefined;
        }
    }
    if c.is_undefined() {
        return array_create(vm, len);
    }
    if !vm.is_constructor(&c) {
        return vm.type_error("object.constructor[Symbol.species] is not a constructor");
    }
    match vm.construct(&c, &[Value::Num(len)], None)? {
        Value::Obj(o) => Ok(o),
        _ => vm.type_error("species constructor did not return an object"),
    }
}

fn array_reduce_right(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.not_a_function(&f);
    }
    let mut k = len - 1.0;
    let mut acc = if args.len() > 1 {
        arg(args, 1)
    } else {
        loop {
            if k < 0.0 {
                return vm.type_error("Reduce of empty array with no initial value");
            }
            let pk = key_n(k);
            k -= 1.0;
            if vm.has_property(o, &pk)? {
                break vm.get(o, &pk)?;
            }
        }
    };
    while k >= 0.0 {
        vm.charge()?;
        if let Some(v) = vm.elem_opt(o, k)? {
            acc = vm.call(&f, Value::Undefined, &[acc, v, Value::Num(k), Value::Obj(o)])?;
        }
        k -= 1.0;
    }
    Ok(acc)
}

fn array_copy_within(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let mut to = rel_index(vm, &arg(args, 0), len, 0.0)?;
    let mut from = rel_index(vm, &arg(args, 1), len, 0.0)?;
    let fin = rel_index(vm, &arg(args, 2), len, len)?;
    let mut count = (fin - from).min(len - to);
    let dir = if from < to && to < from + count {
        from += count - 1.0;
        to += count - 1.0;
        -1.0
    } else {
        1.0
    };
    while count > 0.0 {
        vm.charge()?;
        let fk = key_n(from);
        let tk = key_n(to);
        if vm.has_property(o, &fk)? {
            let v = vm.get(o, &fk)?;
            vm.put(&Value::Obj(o), tk, v, true)?;
        } else if !vm.delete(o, &tk)? {
            return vm.type_error("Cannot delete property");
        }
        from += dir;
        to += dir;
        count -= 1.0;
    }
    Ok(Value::Obj(o))
}

/// FlattenIntoArray.
#[allow(clippy::too_many_arguments)]
fn flatten_into(vm: &mut Vm, target: ObjId, source: ObjId, slen: f64, start: f64, depth: f64, mapper: &Value, this_arg: &Value) -> Res<f64> {
    let mut ti = start;
    let mut si = 0.0;
    while si < slen {
        vm.charge()?;
        let pk = key_n(si);
        if vm.has_property(source, &pk)? {
            let mut el = vm.get(source, &pk)?;
            if !mapper.is_undefined() {
                el = vm.call(mapper, this_arg.clone(), &[el, Value::Num(si), Value::Obj(source)])?;
            }
            let flatten = depth > 0.0 && vm.is_array(&el)?;
            if flatten {
                let Value::Obj(eo) = el else { continue };
                if vm.native_depth > 400 {
                    return vm.throw("RangeError", "Maximum call stack size exceeded");
                }
                let elen = len_of(vm, eo)?;
                vm.native_depth += 1;
                let r = flatten_into(vm, target, eo, elen, ti, depth - 1.0, &Value::Undefined, &Value::Undefined);
                vm.native_depth -= 1;
                ti = r?;
            } else {
                if ti >= 9007199254740991.0 {
                    return vm.type_error("array too long");
                }
                cdp_n(vm, target, ti, el)?;
                ti += 1.0;
            }
        }
        si += 1.0;
    }
    Ok(ti)
}

fn array_flat(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let d = arg(args, 0);
    let depth = if d.is_undefined() { 1.0 } else { vm.to_integer_or_infinity(&d)?.max(0.0) };
    let a = array_species_create(vm, o, 0.0)?;
    flatten_into(vm, a, o, len, 0.0, depth, &Value::Undefined, &Value::Undefined)?;
    Ok(Value::Obj(a))
}

fn array_flat_map(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("flatMap mapper is not a function");
    }
    let a = array_species_create(vm, o, 0.0)?;
    flatten_into(vm, a, o, len, 0.0, 1.0, &f, &arg(args, 1))?;
    Ok(Value::Obj(a))
}

fn find_last_common(vm: &mut Vm, t: Value, args: &[Value], index: bool) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let f = arg(args, 0);
    if !vm.is_callable(&f) {
        return vm.type_error("predicate is not a function");
    }
    let mut k = len - 1.0;
    while k >= 0.0 {
        vm.charge()?;
        let v = vm.elem(o, k)?;
        let r = vm.call(&f, arg(args, 1), &[v.clone(), Value::Num(k), Value::Obj(o)])?;
        if vm.to_boolean(&r) {
            return Ok(if index { Value::Num(k) } else { v });
        }
        k -= 1.0;
    }
    Ok(if index { Value::Num(-1.0) } else { Value::Undefined })
}

fn array_find_last(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    find_last_common(vm, t, args, false)
}

fn array_find_last_index(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    find_last_common(vm, t, args, true)
}

fn array_at(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let r = vm.to_integer_or_infinity(&arg(args, 0))?;
    let k = if r >= 0.0 { r } else { len + r };
    if k < 0.0 || k >= len {
        return Ok(Value::Undefined);
    }
    vm.elem(o, k)
}

fn array_with(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let r = vm.to_integer_or_infinity(&arg(args, 0))?;
    let idx = if r >= 0.0 { r } else { len + r };
    if idx >= len || idx < 0.0 {
        return vm.throw("RangeError", "Invalid index");
    }
    let a = array_create(vm, len)?;
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        let v = if k == idx { arg(args, 1) } else { vm.elem(o, k)? };
        cdp_n(vm, a, k, v)?;
        k += 1.0;
    }
    Ok(Value::Obj(a))
}

fn array_to_reversed(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let a = array_create(vm, len)?;
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        let v = vm.get(o, &key_n(len - k - 1.0))?;
        cdp_n(vm, a, k, v)?;
        k += 1.0;
    }
    Ok(Value::Obj(a))
}

fn array_to_sorted(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let f = arg(args, 0);
    if !f.is_undefined() && !vm.is_callable(&f) {
        let m = alloc::format!("The comparison function must be either a function or undefined: {}", vm.shown(&f));
        return vm.type_error(&m);
    }
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let a = array_create(vm, len)?;
    let mut items = Vec::new();
    let mut k = 0.0;
    while k < len {
        vm.charge()?;
        items.push(vm.elem(o, k)?);
        k += 1.0;
    }
    let base = vm.roots.len();
    vm.roots.extend(items.iter().cloned());
    vm.roots.push(Value::Obj(a));
    let r: Res<Vec<Value>> = (|| {
        merge_sort_values(vm, items, &f)
    })();
    vm.roots.truncate(base);
    for (i, v) in r?.into_iter().enumerate() {
        cdp_n(vm, a, i as f64, v)?;
    }
    Ok(Value::Obj(a))
}

fn array_to_spliced(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let len = len_of(vm, o)?;
    let start = rel_index(vm, &arg(args, 0), len, 0.0)?;
    let skip = if args.is_empty() {
        0.0
    } else if args.len() == 1 {
        len - start
    } else {
        let d = vm.to_integer_or_infinity(&arg(args, 1))?;
        d.max(0.0).min(len - start)
    };
    let items: Vec<Value> = args.iter().skip(2).cloned().collect();
    let new_len = len + items.len() as f64 - skip;
    if new_len > 9007199254740991.0 {
        return vm.type_error("array too long");
    }
    let a = array_create(vm, new_len)?;
    let mut i = 0.0;
    let mut r = start + skip;
    while i < start {
        vm.charge()?;
        let v = vm.elem(o, i)?;
        cdp_n(vm, a, i, v)?;
        i += 1.0;
    }
    for v in items {
        cdp_n(vm, a, i, v)?;
        i += 1.0;
    }
    while i < new_len {
        vm.charge()?;
        let v = vm.elem(o, r)?;
        cdp_n(vm, a, i, v)?;
        i += 1.0;
        r += 1.0;
    }
    Ok(Value::Obj(a))
}

// ---------------------------------------------------------------------- BigInt (21.2)

/// ToBigInt(argument).
pub(crate) fn to_bigint(vm: &mut Vm, v: &Value) -> Res<crate::bigint::BigInt> {
    let p = vm.to_primitive(v, "number")?;
    match &p {
        Value::BigInt(b) => Ok((**b).clone()),
        Value::Bool(b) => Ok(crate::bigint::BigInt::from_i64(*b as i64)),
        Value::Str(s) => match crate::vm::string_to_bigint(s) {
            Some(b) => Ok(b),
            None => {
                let m = alloc::format!("Cannot convert {} to a BigInt", s.to_rust());
                vm.throw("SyntaxError", &m)
            }
        },
        Value::Undefined | Value::Null => vm.type_error("Cannot convert undefined or null to a BigInt"),
        Value::Num(_) => vm.type_error("Cannot convert a Number to a BigInt"),
        _ => vm.type_error("Cannot convert value to a BigInt"),
    }
}

fn bigint_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    if nt.is_some() {
        return vm.type_error("BigInt is not a constructor");
    }
    let p = vm.to_primitive(&arg(args, 0), "number")?;
    if let Value::Num(n) = p {
        if !n.is_finite() || n.trunc() != n {
            let m = alloc::format!("The number {} cannot be converted to a BigInt because it is not an integer", number_to_string(n));
            return vm.throw("RangeError", &m);
        }
        return match crate::bigint::BigInt::from_f64_int(n) {
            Some(b) => Ok(Value::BigInt(alloc::rc::Rc::new(b))),
            None => vm.throw("RangeError", "The number cannot be converted to a BigInt"),
        };
    }
    Ok(Value::BigInt(alloc::rc::Rc::new(to_bigint(vm, &p)?)))
}

/// ToIndex(value).
fn to_index(vm: &mut Vm, v: &Value) -> Res<u64> {
    let i = vm.to_integer_or_infinity(v)?;
    if !(0.0..=9007199254740991.0).contains(&i) {
        return vm.throw("RangeError", "Invalid index");
    }
    Ok(i as u64)
}

fn bigint_as_n(vm: &mut Vm, args: &[Value], signed: bool) -> Res<Value> {
    let bits = to_index(vm, &arg(args, 0))?;
    let b = to_bigint(vm, &arg(args, 1))?;
    let r = if signed { b.as_int_n(bits, 1 << 22) } else { b.as_uint_n(bits, 1 << 22) };
    match r {
        Some(x) => Ok(Value::BigInt(alloc::rc::Rc::new(x))),
        None => vm.throw("RangeError", "Maximum BigInt size exceeded"),
    }
}

fn bigint_as_int_n(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    bigint_as_n(vm, args, true)
}

fn bigint_as_uint_n(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    bigint_as_n(vm, args, false)
}
