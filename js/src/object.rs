//! Objects in an arena with indices (ECMA-262 6.1.7, 10.1): property storage, descriptors, the kinds of
//! objects, and the garbage collector's view of them.

use crate::value::{JsStr, ObjId, PropKey, SymId, Value};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub enum Slot {
    Data(Value),
    Accessor { get: Option<ObjId>, set: Option<ObjId> },
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub slot: Slot,
    pub writable: bool,
    pub enumerable: bool,
    pub configurable: bool,
}

impl Prop {
    pub fn data(v: Value, w: bool, e: bool, c: bool) -> Prop {
        Prop { slot: Slot::Data(v), writable: w, enumerable: e, configurable: c }
    }
}

/// A property descriptor with optional fields (6.2.6).
#[derive(Clone, Debug, Default)]
pub struct Desc {
    pub value: Option<Value>,
    pub writable: Option<bool>,
    pub get: Option<Option<ObjId>>,
    pub set: Option<Option<ObjId>>,
    pub enumerable: Option<bool>,
    pub configurable: Option<bool>,
}

impl Desc {
    pub fn is_accessor(&self) -> bool {
        self.get.is_some() || self.set.is_some()
    }
    pub fn is_data(&self) -> bool {
        self.value.is_some() || self.writable.is_some()
    }
    pub fn data(v: Value, w: bool, e: bool, c: bool) -> Desc {
        Desc { value: Some(v), writable: Some(w), enumerable: Some(e), configurable: Some(c), get: None, set: None }
    }
    pub fn from_prop(p: &Prop) -> Desc {
        match &p.slot {
            Slot::Data(v) => Desc::data(v.clone(), p.writable, p.enumerable, p.configurable),
            Slot::Accessor { get, set } => Desc {
                value: None,
                writable: None,
                get: Some(*get),
                set: Some(*set),
                enumerable: Some(p.enumerable),
                configurable: Some(p.configurable),
            },
        }
    }
}

/// Ordered property storage: insertion order kept; a B-tree index only once there are more than `SMALL` places
/// (most objects are small, and scanning them is faster than building an index).
#[derive(Clone, Debug, Default)]
pub struct PropMap {
    entries: Vec<Option<(PropKey, Prop)>>,
    index: Option<Box<BTreeMap<PropKey, u32>>>,
    live: u32,
    /// How many keys are array indices (lets array writes skip prototypes without index properties).
    indices: u32,
}

const SMALL: usize = 8;

impl PropMap {
    /// The place of a key; it stays the same until a property is removed.
    #[inline]
    pub fn find(&self, k: &PropKey) -> Option<usize> {
        match &self.index {
            Some(ix) => ix.get(k).map(|i| *i as usize),
            None => self.entries.iter().position(|e| matches!(e, Some((x, _)) if x == k)),
        }
    }
    /// The property with the string key `k`.
    #[inline]
    pub fn find_str(&self, k: &JsStr) -> Option<&Prop> {
        if self.index.is_some() {
            return self.get(&PropKey::Str(k.clone()));
        }
        self.entries.iter().flatten().find_map(|(x, p)| matches!(x, PropKey::Str(x) if x == k).then_some(p))
    }
    /// The property at place `i`, if its key is the string `k`.
    #[inline]
    pub fn at(&self, i: usize, k: &JsStr) -> Option<&Prop> {
        match self.entries.get(i) {
            Some(Some((PropKey::Str(x), p))) if x == k => Some(p),
            _ => None,
        }
    }
    #[inline]
    pub fn at_mut(&mut self, i: usize, k: &JsStr) -> Option<&mut Prop> {
        match self.entries.get_mut(i) {
            Some(Some((PropKey::Str(x), p))) if x == k => Some(p),
            _ => None,
        }
    }
    pub fn get(&self, k: &PropKey) -> Option<&Prop> {
        self.entries.get(self.find(k)?)?.as_ref().map(|(_, p)| p)
    }
    pub fn get_mut(&mut self, k: &PropKey) -> Option<&mut Prop> {
        let i = self.find(k)?;
        self.entries.get_mut(i)?.as_mut().map(|(_, p)| p)
    }
    pub fn insert(&mut self, k: PropKey, p: Prop) {
        if let Some(i) = self.find(&k) {
            if let Some(Some(e)) = self.entries.get_mut(i) {
                e.1 = p;
                return;
            }
        }
        if k.array_index().is_some() {
            self.indices += 1;
        }
        if let Some(ix) = &mut self.index {
            ix.insert(k.clone(), self.entries.len() as u32);
        }
        self.entries.push(Some((k, p)));
        self.live += 1;
        if self.index.is_none() && self.entries.len() > SMALL {
            self.reindex();
        }
    }
    fn reindex(&mut self) {
        self.index = (self.entries.len() > SMALL)
            .then(|| Box::new(self.entries.iter().enumerate().filter_map(|(i, e)| e.as_ref().map(|(k, _)| (k.clone(), i as u32))).collect()));
    }
    pub fn index_count(&self) -> u32 {
        self.indices
    }
    pub fn remove(&mut self, k: &PropKey) -> bool {
        let Some(i) = self.find(k) else { return false };
        if let Some(ix) = &mut self.index {
            ix.remove(k);
        }
        if k.array_index().is_some() {
            self.indices -= 1;
        }
        if let Some(e) = self.entries.get_mut(i) {
            *e = None;
        }
        self.live -= 1;
        // Compact when many holes accumulate.
        if self.entries.len() > SMALL && self.live as usize * 2 < self.entries.len() {
            self.entries.retain(|e| e.is_some());
            self.reindex();
        }
        true
    }
    pub fn len(&self) -> usize {
        self.live as usize
    }
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }
    /// Keys in OrdinaryOwnPropertyKeys order: array indices ascending, then strings, then symbols, each in
    /// insertion order.
    pub fn keys(&self) -> Vec<PropKey> {
        let mut idx: Vec<(u32, PropKey)> = Vec::new();
        let mut strs = Vec::new();
        let mut syms = Vec::new();
        for (k, _) in self.entries.iter().flatten() {
            match k {
                PropKey::Str(s) => match s.array_index() {
                    Some(i) => idx.push((i, k.clone())),
                    None => strs.push(k.clone()),
                },
                PropKey::Sym(_) => syms.push(k.clone()),
            }
        }
        idx.sort_by_key(|(i, _)| *i);
        let mut out: Vec<PropKey> = idx.into_iter().map(|(_, k)| k).collect();
        out.extend(strs);
        out.extend(syms);
        out
    }
    pub fn values(&self) -> impl Iterator<Item = &Prop> {
        self.entries.iter().flatten().map(|(_, p)| p)
    }
}

/// A native function: Rust code called with (vm, this, args, new_target).
pub type NativeFn = fn(&mut crate::vm::Vm, Value, &[Value], Option<ObjId>) -> Result<Value, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtorKind {
    /// Not a constructor (methods, arrows, generators, async functions).
    None,
    Base,
    Derived,
}

pub struct Closure {
    pub template: Rc<crate::compiler::FuncTemplate>,
    pub env: crate::vm::EnvId,
    pub home: Option<ObjId>,
    pub ctor: CtorKind,
    /// Class constructors: the instance fields and private methods to install (as closures over the class env).
    pub fields: Vec<crate::vm::FieldDef>,
    pub is_class_ctor: bool,
    /// Field initializers: the field's property key (NamedEvaluation with computed keys).
    pub field_key: Value,
}

pub enum Kind {
    Ordinary,
    /// An Array exotic object; its dense elements [0, len) live here (Value::Empty = not here: absent, or kept
    /// in `props` with other attributes). Every element here is { writable, enumerable, configurable }.
    Array(Vec<Value>),
    Function(Box<Closure>),
    Native { f: NativeFn, ctor: bool, data: Value },
    Bound { target: ObjId, this: Value, args: Vec<Value> },
    Error,
    Boolean(bool),
    Number(f64),
    String(JsStr),
    Symbol(SymId),
    BigInt(Value),
    Arguments,
    /// Sloppy-mode arguments object: index i aliases slot `map[i]` of `env` (None = unmapped).
    MappedArguments { env: crate::vm::EnvId, map: Vec<Option<u32>> },
    /// Iterators over arrays / strings / keys made by the engine: (iterated object, next index, kind).
    ArrayIter { obj: Value, next: u32, kind: u8, done: bool },
    ForIn { keys: Vec<PropKey>, obj: ObjId, next: usize },
    Generator(Box<crate::vm::GenState>),
    Promise(Box<crate::vm::PromiseState>),
    Date(f64),
    /// A Temporal object with its internal slots.
    Temporal(Box<crate::temporal::Slot>),
    RegExp(Box<crate::regexp_builtins::ReData>),
    /// A DisposableStack: disposed or pending, and its internal resource stack (a `DisposeStack` object).
    DisposableStack { disposed: bool, stack: ObjId },
    /// An AsyncDisposableStack; its resources are (value, method) with method undefined for `use(null)`.
    AsyncDisposableStack { disposed: bool, stack: ObjId },
    /// Internal: a running asynchronous DisposeResources (the resources left, the completion so far, whether
    /// an await is needed / was done, and the promise to settle).
    AsyncDispose { stack: ObjId, completion: Option<Value>, needs_await: bool, has_awaited: bool, promise: ObjId },
    /// Iterator helpers (27.1.2.1) and Iterator.from's wrappers (27.1.3.2.1.1).
    IterHelper(Box<crate::iterhelpers::Helper>),
    IterWrap { it: Value, next: Value },
    /// %RegExpStringIteratorPrototype% instances (22.2.9).
    RegExpStringIter { r: ObjId, s: JsStr, global: bool, full: bool, done: bool },
    Map(Vec<Option<(Value, Value)>>),
    Set(Vec<Option<Value>>),
    WeakMap(Vec<Option<(Value, Value)>>),
    WeakSet(Vec<Option<Value>>),
    /// Map / Set iterators: (collection, next index, 0 keys / 1 values / 2 entries, Set iterator?).
    CollIter { obj: Option<ObjId>, next: u32, kind: u8, set: bool },
    WeakRef(Value),
    /// FinalizationRegistry: the cleanup callback and the (target, held value, unregister token) cells.
    FinReg { cleanup: Value, cells: Vec<(Value, Value, Value)> },
    /// Host-defined object: reads / writes of its properties go to the host (N3b, DOM nodes).
    Host(u64),
    /// ArrayBuffer / SharedArrayBuffer data (25.1, 25.2).
    ArrayBuffer(Box<crate::typed::Buf>),
    /// A TypedArray exotic object (10.4.5).
    TypedArray(crate::typed::View),
    DataView(crate::typed::View),
    /// Internal: a DisposableResource stack of a `using` scope, as (value, dispose method) pairs.
    /// (value, method, async hint); method undefined = `await using` of null / undefined.
    DisposeStack(Vec<(Value, Value, bool)>),
    /// A Proxy exotic object (10.5); target / handler are None once revoked; call / ctor fixed at creation.
    Proxy { target: Option<ObjId>, handler: Option<ObjId>, call: bool, ctor: bool },
    /// Internal: a module binding seen through an import (environment, slot); never given to scripts.
    ImportRef { env: crate::vm::EnvId, slot: u32 },
    /// An object made by JSON.rawJSON ([[IsRawJSON]]).
    RawJson,
    /// A ShadowRealm object: the index of its realm.
    ShadowRealm(u32),
    /// A wrapped function exotic object (ShadowRealm): calls cross realms with wrapped values.
    Wrapped { target: ObjId },
    /// A module namespace exotic object (10.4.6).
    Namespace(Box<crate::module::Namespace>),
}

pub struct Object {
    pub proto: Option<ObjId>,
    pub extensible: bool,
    pub props: PropMap,
    pub kind: Kind,
    /// Private names (`#x`): (name identity, value / accessor).
    pub private: Vec<(crate::vm::PrivateName, Slot)>,
    pub mark: bool,
}

impl Object {
    pub fn new(proto: Option<ObjId>, kind: Kind) -> Object {
        Object { proto, extensible: true, props: PropMap::default(), kind, private: Vec::new(), mark: false }
    }
    pub fn is_callable(&self) -> bool {
        matches!(self.kind, Kind::Function(_) | Kind::Native { .. } | Kind::Bound { .. } | Kind::Proxy { call: true, .. } | Kind::Wrapped { .. })
    }
}

/// Visits every value an object holds (for the garbage collector).
pub fn trace_object(o: &Object, out: &mut Vec<Value>, envs: &mut Vec<crate::vm::EnvId>) {
    if let Some(p) = o.proto {
        out.push(Value::Obj(p));
    }
    for p in o.props.values() {
        trace_slot(&p.slot, out);
    }
    for (_, s) in &o.private {
        trace_slot(s, out);
    }
    match &o.kind {
        Kind::Function(c) => {
            envs.push(c.env);
            if let Some(h) = c.home {
                out.push(Value::Obj(h));
            }
            for f in &c.fields {
                f.trace(out);
            }
            out.push(c.field_key.clone());
        }
        Kind::Native { data, .. } => out.push(data.clone()),
        Kind::Bound { target, this, args } => {
            out.push(Value::Obj(*target));
            out.push(this.clone());
            out.extend(args.iter().cloned());
        }
        Kind::BigInt(v) => out.push(v.clone()),
        Kind::ImportRef { env, .. } => envs.push(*env),
        Kind::Wrapped { target } => out.push(Value::Obj(*target)),
        Kind::Namespace(ns) => out.extend(ns.refs.iter().cloned()),
        Kind::Proxy { target, handler, .. } => {
            out.extend(target.map(Value::Obj));
            out.extend(handler.map(Value::Obj));
        }
        Kind::MappedArguments { env, .. } => envs.push(*env),
        Kind::ArrayIter { obj, .. } => out.push(obj.clone()),
        Kind::ForIn { obj, .. } => out.push(Value::Obj(*obj)),
        Kind::Generator(g) => g.trace(out, envs),
        Kind::Promise(p) => p.trace(out),
        Kind::Map(m) => {
            for (k, v) in m.iter().flatten() {
                out.push(k.clone());
                out.push(v.clone());
            }
        }
        Kind::Set(s) | Kind::WeakSet(s) => out.extend(s.iter().flatten().cloned()),
        Kind::WeakMap(m) => {
            for (k, v) in m.iter().flatten() {
                out.push(k.clone());
                out.push(v.clone());
            }
        }
        Kind::CollIter { obj: Some(o), .. } => out.push(Value::Obj(*o)),
        Kind::WeakRef(v) => out.push(v.clone()),
        Kind::FinReg { cleanup, cells } => {
            out.push(cleanup.clone());
            for (a, b, c) in cells {
                out.push(a.clone());
                out.push(b.clone());
                out.push(c.clone());
            }
        }
        Kind::TypedArray(v) | Kind::DataView(v) => out.push(Value::Obj(v.buf)),
        Kind::Array(e) => out.extend(e.iter().filter(|v| !matches!(v, Value::Empty)).cloned()),
        Kind::RegExpStringIter { r, .. } => out.push(Value::Obj(*r)),
        Kind::IterHelper(h) => h.trace(out),
        Kind::DisposableStack { stack, .. } | Kind::AsyncDisposableStack { stack, .. } => out.push(Value::Obj(*stack)),
        Kind::AsyncDispose { stack, completion, promise, .. } => {
            out.push(Value::Obj(*stack));
            out.extend(completion.iter().cloned());
            out.push(Value::Obj(*promise));
        }
        Kind::IterWrap { it, next } => {
            out.push(it.clone());
            out.push(next.clone());
        }
        Kind::DisposeStack(v) => {
            for (a, b, _) in v {
                out.push(a.clone());
                out.push(b.clone());
            }
        }
        _ => {}
    }
}

fn trace_slot(s: &Slot, out: &mut Vec<Value>) {
    match s {
        Slot::Data(v) => out.push(v.clone()),
        Slot::Accessor { get, set } => {
            if let Some(g) = get {
                out.push(Value::Obj(*g));
            }
            if let Some(s) = set {
                out.push(Value::Obj(*s));
            }
        }
    }
}
