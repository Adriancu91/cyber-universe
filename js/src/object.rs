//! Objects in an arena with indices (ECMA-262 6.1.7, 10.1): property storage, descriptors, the kinds of
//! objects, and the garbage collector's view of them.

use crate::hashindex::HashIndex;
use crate::value::{JsStr, ObjId, PropKey, SymId, Value};
use alloc::boxed::Box;
use core::cell::Cell;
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

/// Ordered property storage: insertion order kept; a hash index only once there are more than `SMALL` places
/// (most objects are small, and scanning them is faster than building an index).
#[derive(Clone, Debug, Default)]
pub struct PropMap {
    entries: Vec<Option<(PropKey, Prop)>>,
    index: Option<Box<PropIndex>>,
    live: u32,
    /// How many keys are array indices (lets array writes skip prototypes without index properties).
    indices: u32,
}

const SMALL: usize = 8;

/// The index of a big property table, with a stamp that changes whenever a key is added (part 277): one stamp is
/// never given twice, so a table whose stamp is the one seen before has no key added since.
#[derive(Clone, Debug)]
struct PropIndex {
    ix: HashIndex,
    stamp: u64,
}

static STAMPS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

fn new_stamp() -> u64 {
    STAMPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
}

impl PropMap {
    /// The place of a key; it stays the same until a property is removed.
    #[inline]
    pub fn find(&self, k: &PropKey) -> Option<usize> {
        match &self.index {
            Some(ix) => ix.ix.find(k.hash(), |i| matches!(self.entries.get(i), Some(Some((x, _))) if x == k)),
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
    /// `find_str`, looking first at the place in `hint` (and noting there the place found).
    #[inline]
    pub fn find_hint(&self, k: &JsStr, hint: Option<&Cell<u32>>) -> Option<&Prop> {
        let i = self.place_hint(k, hint)?;
        self.entries.get(i)?.as_ref().map(|(_, p)| p)
    }
    #[inline]
    pub fn find_hint_mut(&mut self, k: &JsStr, hint: Option<&Cell<u32>>) -> Option<&mut Prop> {
        let i = self.place_hint(k, hint)?;
        self.entries.get_mut(i)?.as_mut().map(|(_, p)| p)
    }
    #[inline]
    fn place_hint(&self, k: &JsStr, hint: Option<&Cell<u32>>) -> Option<usize> {
        if let Some(h) = hint {
            let i = h.get() as usize;
            // By the letters, not only the same copy: the keys of objects seldom share the copy of the name in the code.
            if matches!(self.entries.get(i), Some(Some((PropKey::Str(x), _))) if x == k) {
                return Some(i);
            }
        }
        let i = match &self.index {
            Some(ix) => ix.ix.find(k.hash(), |i| matches!(self.entries.get(i), Some(Some((PropKey::Str(x), _))) if x == k))?,
            None => self.entries.iter().position(|e| matches!(e, Some((PropKey::Str(x), _)) if x == k))?,
        };
        if let Some(h) = hint {
            h.set(i as u32);
        }
        Some(i)
    }
    /// The properties with their keys, in the order of their making.
    pub fn pairs(&self) -> impl Iterator<Item = &(PropKey, Prop)> {
        self.entries.iter().flatten()
    }
    /// How many places there are (the place of the next new property).
    /// The stamp of a big table (see `PropIndex`); `None` for a small one.
    #[inline]
    pub fn stamp(&self) -> Option<u64> {
        self.index.as_ref().map(|ix| ix.stamp)
    }
    pub fn places(&self) -> usize {
        self.entries.len()
    }
    /// The property at place `i` (`places`), if one is there.
    #[inline]
    pub fn entry_at(&self, i: usize) -> Option<&(PropKey, Prop)> {
        self.entries.get(i)?.as_ref()
    }
    pub fn reserve(&mut self, n: usize) {
        self.entries.reserve_exact(n);
    }
    /// Room for `n` places in all, made at once; a big table gets its index ready too (part 339).
    pub fn reserve_total(&mut self, n: usize) {
        if let Some(more) = n.checked_sub(self.entries.len()) {
            self.entries.reserve_exact(more);
        }
        if n > SMALL {
            if self.index.is_none() {
                self.reindex_for(n);
            }
        }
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
    /// The property with key `k`, looked for first at place `i` (where it usually is), then everywhere.
    #[inline]
    pub fn get_at(&self, i: usize, k: &PropKey) -> Option<&Prop> {
        match self.entries.get(i) {
            Some(Some((x, p))) if x == k => Some(p),
            _ => self.get(k),
        }
    }
    /// `get`, looking first at the place in `hint` (and noting there the place found).
    #[inline]
    pub fn get_hinted(&self, k: &PropKey, hint: &Cell<u32>) -> Option<&Prop> {
        let i = hint.get() as usize;
        if let Some(Some((x, p))) = self.entries.get(i) {
            if x == k {
                return Some(p);
            }
        }
        let i = self.find(k)?;
        hint.set(i as u32);
        self.prop_at(i)
    }
    #[inline]
    pub fn get_at_mut(&mut self, i: usize, k: &PropKey) -> Option<&mut Prop> {
        let i = if matches!(self.entries.get(i), Some(Some((x, _))) if x == k) { i } else { self.find(k)? };
        self.prop_at_mut(i)
    }
    /// The property at place `i` (a place from `find`).
    #[inline]
    pub fn prop_at(&self, i: usize) -> Option<&Prop> {
        self.entries.get(i)?.as_ref().map(|(_, p)| p)
    }
    #[inline]
    pub fn prop_at_mut(&mut self, i: usize) -> Option<&mut Prop> {
        self.entries.get_mut(i)?.as_mut().map(|(_, p)| p)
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
        self.insert_new(k, p);
    }
    /// Makes every configurable property enumerable, except those in `but`.
    pub fn make_enumerable(&mut self, but: &[&str]) {
        for (k, p) in self.entries.iter_mut().flatten() {
            // (The names in `but` are ASCII: a key of another length is none of them.)
            if p.configurable && !matches!(k, PropKey::Str(s) if but.iter().any(|b| s.len() == b.len() && s.eq_str(b))) {
                p.enumerable = matches!(k, PropKey::Str(_)) || p.enumerable;
            }
        }
    }
    /// Adds a property known to be absent.
    pub fn insert_new(&mut self, k: PropKey, p: Prop) {
        if k.array_index().is_some() {
            self.indices += 1;
        }
        if let Some(ix) = &mut self.index {
            ix.ix.insert(k.hash(), self.entries.len());
            ix.stamp = new_stamp();
        }
        self.entries.push(Some((k, p)));
        self.live += 1;
        if self.index.is_none() && self.entries.len() > SMALL {
            self.reindex();
        }
    }
    fn reindex(&mut self) {
        if self.entries.len() > SMALL {
            self.reindex_for(self.entries.len());
        } else {
            self.index = None;
        }
    }
    /// A new index over the places there are, with room for `n` keys.
    fn reindex_for(&mut self, n: usize) {
        self.index = Some({
            let mut ix = HashIndex::default();
            ix.reserve(n);
            for (i, e) in self.entries.iter().enumerate() {
                if let Some((k, _)) = e {
                    ix.insert(k.hash(), i);
                }
            }
            Box::new(PropIndex { ix, stamp: new_stamp() })
        });
    }
    pub fn index_count(&self) -> u32 {
        self.indices
    }
    pub fn remove(&mut self, k: &PropKey) -> bool {
        let Some(i) = self.find(k) else { return false };
        if let Some(ix) = &mut self.index {
            ix.ix.remove(k.hash(), i);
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
        // No array index among the keys (`indices` counts them): strings, then symbols, in one list of the right size.
        if self.indices == 0 {
            let mut out = Vec::with_capacity(self.live as usize);
            out.extend(self.entries.iter().flatten().filter(|(k, _)| matches!(k, PropKey::Str(_))).map(|(k, _)| k.clone()));
            out.extend(self.entries.iter().flatten().filter(|(k, _)| matches!(k, PropKey::Sym(_))).map(|(k, _)| k.clone()));
            return out;
        }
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
    /// Only values that can be read, written, removed and listed, without holes?
    pub fn all_plain(&self) -> bool {
        self.entries.iter().all(|e| matches!(e, Some((_, Prop { slot: Slot::Data(_), writable: true, enumerable: true, configurable: true }))))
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
    /// [[HomeObject]]; `u32::MAX` = none (a number, not an `Option`, so that the name below fits, part 344).
    home: u32,
    /// The rare parts (class fields, the key of a field initializer), apart so that a closure stays small.
    pub extra: Option<Box<ClosureExtra>>,
    /// The `name` given at run time (SetFunctionName with a computed key) to a closure still bare (part 309): what
    /// its own `name` is until `Vm::unbare` puts it in `props`. Here, not in `extra`: no memory asked for it (part 344).
    pub name: Option<JsStr>,
}

/// The parts of a closure only some have.
pub struct ClosureExtra {
    /// Class constructors: the instance fields and private methods to install (as closures over the class env).
    pub fields: Vec<crate::vm::FieldDef>,
    /// Field initializers: the field's property key (NamedEvaluation with computed keys).
    pub field_key: Value,
}

impl Default for ClosureExtra {
    fn default() -> Self {
        ClosureExtra { fields: Vec::new(), field_key: Value::Undefined }
    }
}

impl Closure {
    pub fn new(template: Rc<crate::compiler::FuncTemplate>, env: crate::vm::EnvId) -> Closure {
        Closure { template, env, home: u32::MAX, extra: None, name: None }
    }
    /// What kind of constructor it is: known from its code (part 344: kept in the template, not in each closure).
    #[inline]
    pub fn ctor(&self) -> CtorKind {
        self.template.ctor
    }
    #[inline]
    pub fn is_class_ctor(&self) -> bool {
        self.template.class_ctor
    }
    #[inline]
    pub fn home(&self) -> Option<ObjId> {
        (self.home != u32::MAX).then_some(ObjId(self.home))
    }
    #[inline]
    pub fn set_home(&mut self, h: ObjId) {
        self.home = h.0;
    }
    pub fn fields(&self) -> &[crate::vm::FieldDef] {
        self.extra.as_ref().map_or(&[], |x| &x.fields)
    }
    pub fn fields_mut(&mut self) -> &mut Vec<crate::vm::FieldDef> {
        &mut self.extra.get_or_insert_with(Default::default).fields
    }
    pub fn field_key(&self) -> Value {
        self.extra.as_ref().map_or(Value::Undefined, |x| x.field_key.clone())
    }
    pub fn set_field_key(&mut self, k: Value) {
        self.extra.get_or_insert_with(Default::default).field_key = k;
    }
}

/// One step of the way to the place where an error was made.
pub struct Place {
    pub src: Rc<crate::lexer::Source>,
    pub pos: u32,
    /// Name of the function ("" = none).
    pub name: JsStr,
}

pub type Trace = Option<Rc<[Place]>>;


pub enum Kind {
    Ordinary,
    /// An Array exotic object; its dense elements [0, len) live here (Value::Empty = not here: absent, or kept
    /// in `props` with other attributes). Every element here is { writable, enumerable, configurable }.
    Array(Vec<Value>),
    Function(Closure),
    /// `name` / `length`: its own `name` and `length` while it is bare (`Object::bare`, part 315); `name` None = they
    /// are in `props` (or it has none).
    Native { f: NativeFn, ctor: bool, data: Value, name: Option<JsStr>, length: u32 },
    /// `args`: the bound arguments (None = none; apart, so that the object stays small).
    Bound { target: ObjId, this: Value, args: Option<Box<Vec<Value>>> },
    /// Where it was made, the innermost function first.
    Error(Trace),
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
    ForIn { keys: Vec<PropKey>, obj: ObjId, next: u32 },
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
    Map(Box<Coll<(Value, Value)>>),
    Set(Box<Coll<Value>>),
    WeakMap(Box<Coll<(Value, Value)>>),
    WeakSet(Box<Coll<Value>>),
    /// Map / Set iterators: (collection, cursor (see `Coll`), 0 keys / 1 values / 2 entries, Set iterator?).
    CollIter { obj: Option<ObjId>, next: u64, kind: u8, set: bool },
    WeakRef(Value),
    /// FinalizationRegistry: the cleanup callback and the (target, held value, unregister token) cells.
    FinReg { cleanup: Value, cells: Box<Vec<(Value, Value, Value)>> },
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
    /// `away`: the proxy used instead by realms of another site, when the target is a global object (`vm::outer_object`).
    Proxy { target: Option<ObjId>, handler: Option<ObjId>, call: bool, ctor: bool, away: Option<ObjId> },
    /// Internal: a module binding seen through an import (environment, slot); never given to scripts.
    ImportRef { env: crate::vm::EnvId, slot: u32 },
    /// The data of an object of WebAssembly.
    Wasm(Box<crate::wasm::W>),
    /// An object made by JSON.rawJSON ([[IsRawJSON]]).
    RawJson,
    /// A module source object (source phase imports), with its class name.
    ModuleSource(JsStr),
    /// A ShadowRealm object: the index of its realm.
    ShadowRealm(u32),
    /// A wrapped function exotic object (ShadowRealm): calls cross realms with wrapped values.
    Wrapped { target: ObjId },
    /// A module namespace exotic object (10.4.6).
    Namespace(Box<crate::module::Namespace>),
}

/// The entries of a keyed collection in insertion order (holes = deleted), found through a hash index.
pub struct Coll<T> {
    pub list: Vec<Option<T>>,
    pub index: HashIndex,
    pub live: usize,
    /// The number of each place of `list`, in order, once places have been taken out (until then the number is the
    /// place itself). A cursor is such a number: it stays good when the list is made shorter.
    numbers: Option<Vec<u64>>,
    /// The number of the next entry.
    next: u64,
}

impl<T> Default for Coll<T> {
    fn default() -> Self {
        Coll { list: Vec::new(), index: HashIndex::default(), live: 0, numbers: None, next: 0 }
    }
}

impl<T> Coll<T> {
    pub fn get(&self, i: usize) -> Option<&T> {
        self.list.get(i)?.as_ref()
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.list.iter().flatten()
    }
    /// Room for `n` more entries, so that adding them grows nothing (part 317).
    pub fn reserve(&mut self, n: usize) {
        self.list.reserve(n);
        self.index.reserve(self.list.len() + n);
    }
    pub fn push(&mut self, hash: u32, e: T) {
        self.index.insert(hash, self.list.len());
        self.list.push(Some(e));
        self.live += 1;
        if let Some(n) = &mut self.numbers {
            n.push(self.next);
        }
        self.next += 1;
    }
    /// Takes out entry `i`; when most places are empty, the list is made anew without them (`hash_of` gives the
    /// hashes for the new index).
    pub fn remove(&mut self, hash: u32, i: usize, hash_of: impl Fn(&T) -> u32) {
        let Some(e) = self.list.get_mut(i) else { return };
        if e.take().is_none() {
            return;
        }
        self.index.remove(hash, i);
        self.live -= 1;
        if self.list.len() < 64 || self.live * 2 > self.list.len() {
            return;
        }
        let old = core::mem::take(&mut self.list);
        let numbers = self.numbers.take();
        let mut kept = Vec::with_capacity(self.live + 1);
        self.index.clear();
        for (i, e) in old.into_iter().enumerate() {
            if let Some(e) = e {
                self.index.insert(hash_of(&e), self.list.len());
                self.list.push(Some(e));
                kept.push(numbers.as_ref().map_or(i as u64, |n| n[i]));
            }
        }
        self.numbers = Some(kept);
    }
    /// The entries with their places.
    pub fn entries(&self) -> impl Iterator<Item = (usize, &T)> {
        self.list.iter().enumerate().filter_map(|(i, e)| e.as_ref().map(|e| (i, e)))
    }
    /// Makes the list anew without the entries at `dead` (in order). Only for collections that nobody walks through.
    pub fn without(&mut self, dead: &[usize], hash_of: impl Fn(&T) -> u32) {
        let old = core::mem::take(self);
        for (i, e) in old.list.into_iter().enumerate() {
            if let Some(e) = e.filter(|_| dead.binary_search(&i).is_err()) {
                self.push(hash_of(&e), e);
            }
        }
    }
    pub fn clear(&mut self) {
        self.list.clear();
        self.index.clear();
        self.live = 0;
        self.numbers = Some(Vec::new());
    }
    /// The first entry whose number is `cursor` or more, with the cursor after it.
    pub fn next_from(&self, cursor: u64) -> Option<(u64, &T)> {
        let start = match &self.numbers {
            Some(n) => n.partition_point(|x| *x < cursor),
            None => cursor as usize,
        };
        let i = (start..self.list.len()).find(|i| self.list[*i].is_some())?;
        let number = self.numbers.as_ref().map_or(i as u64, |n| n[i]);
        Some((number + 1, self.list.get(i)?.as_ref()?))
    }
}

/// The private names (`#x`) of an object with their values; apart, since most objects have none.
#[derive(Default)]
pub struct Privates(Option<Box<Vec<(crate::vm::PrivateName, Slot)>>>);

impl core::ops::Deref for Privates {
    type Target = [(crate::vm::PrivateName, Slot)];
    fn deref(&self) -> &Self::Target {
        self.0.as_deref().map_or(&[], |v| v.as_slice())
    }
}

impl core::ops::DerefMut for Privates {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.0 {
            Some(v) => v.as_mut_slice(),
            None => &mut [],
        }
    }
}

impl Privates {
    fn list(&mut self) -> &mut Vec<(crate::vm::PrivateName, Slot)> {
        self.0.get_or_insert_with(|| Box::new(Vec::with_capacity(1)))
    }
    pub fn push(&mut self, e: (crate::vm::PrivateName, Slot)) {
        self.list().push(e);
    }
    pub fn insert(&mut self, i: usize, e: (crate::vm::PrivateName, Slot)) {
        let l = self.list();
        let i = i.min(l.len());
        l.insert(i, e);
    }
    pub fn retain(&mut self, f: impl FnMut(&(crate::vm::PrivateName, Slot)) -> bool) {
        if let Some(v) = &mut self.0 {
            v.retain(f);
            if v.is_empty() {
                self.0 = None;
            }
        }
    }
}

/// The bound arguments of a bound function, as kept in `Kind::Bound`.
pub fn bound_args(a: &Option<Box<Vec<Value>>>) -> &[Value] {
    a.as_deref().map_or(&[], |v| v.as_slice())
}

/// `Kind::Bound`'s `args` from a list.
pub fn keep_bound_args(v: Vec<Value>) -> Option<Box<Vec<Value>>> {
    (!v.is_empty()).then(|| Box::new(v))
}

pub struct Object {
    pub proto: Option<ObjId>,
    pub extensible: bool,
    /// Set by the host's prelude (`vm::fix`): 1 = its prototype never changes and it stays extensible; 2 = also, only the prelude gives it
    /// properties with an index as name (a window and its frames).
    pub fixed: u8,
    pub props: PropMap,
    pub kind: Kind,
    /// Private names (`#x`): (name identity, value / accessor).
    pub private: Privates,
    /// A closure (or a function of the engine, part 315) whose own properties of its making (`length`, `name`, …) are
    /// not in `props` yet: `BARE` and which of them it has (`Vm::unbare` puts them in, in front). A bare array (part 318)
    /// has its `length` (writable, not enumerable, not configurable) in `alen`.
    pub bare: u8,
    /// The `length` of a bare array (`bare != 0`, `Kind::Array`); unused otherwise.
    pub alen: u32,
}

// `alen` sits in the room left beside the small fields (part 318).
const _: () = assert!(core::mem::size_of::<Object>() <= 104);

/// `Object::bare`: the properties of its making are not in `props` yet.
pub const BARE: u8 = 1;
/// With `arguments` and `caller` (a sloppy plain function).
pub const BARE_SLOPPY: u8 = 2;
/// With `prototype` (a plain function or a generator).
pub const BARE_PROTO: u8 = 4;

/// Which own property of a closure's making the string `k` names: 1 `length`, 2 `name`, 3 `arguments`,
/// 4 `caller`, 5 `prototype`; 0 = none.
#[inline]
pub fn born_key(k: &JsStr) -> u8 {
    match k.len() {
        4 if k.eq_str("name") => 2,
        6 if k.eq_str("length") => 1,
        6 if k.eq_str("caller") => 4,
        9 if k.eq_str("arguments") => 3,
        9 if k.eq_str("prototype") => 5,
        _ => 0,
    }
}

impl Object {
    pub fn new(proto: Option<ObjId>, kind: Kind) -> Object {
        Object { proto, extensible: true, fixed: 0, props: PropMap::default(), kind, private: Privates::default(), bare: 0, alen: 0 }
    }
    pub fn is_callable(&self) -> bool {
        matches!(self.kind, Kind::Function(_) | Kind::Native { .. } | Kind::Bound { .. } | Kind::Proxy { call: true, .. } | Kind::Wrapped { .. })
    }
}

/// The marks of the garbage collector (part 306): one bit per object, set when the object is first found; only
/// newly marked objects go on `stack`.
pub struct Marks<'a> {
    pub bits: &'a mut [u64],
    pub stack: &'a mut Vec<u32>,
}

impl Marks<'_> {
    #[inline]
    pub fn obj(&mut self, o: ObjId) {
        let i = o.0 as usize;
        if let Some(w) = self.bits.get_mut(i >> 6) {
            let b = 1u64 << (i & 63);
            if *w & b == 0 {
                *w |= b;
                self.stack.push(o.0);
            }
        }
    }
    #[inline]
    pub fn val(&mut self, v: &Value) {
        if let Value::Obj(o) = v {
            self.obj(*o);
        }
    }
}

/// Is the bit of this object set?
#[inline]
pub fn bit_set(bits: &[u64], o: ObjId) -> bool {
    let i = o.0 as usize;
    bits.get(i >> 6).is_some_and(|w| w & (1u64 << (i & 63)) != 0)
}

/// Visits every value an object holds (for the garbage collector): objects straight into `m`, the rest of what the
/// parts hold into `out` / `envs`.
pub fn trace_object(o: &Object, m: &mut Marks, out: &mut Vec<Value>, envs: &mut Vec<crate::vm::EnvId>) {
    if let Some(p) = o.proto {
        m.obj(p);
    }
    for p in o.props.values() {
        trace_slot(&p.slot, m);
    }
    for (_, s) in o.private.iter() {
        trace_slot(s, m);
    }
    match &o.kind {
        Kind::Function(c) => {
            envs.push(c.env);
            if let Some(h) = c.home() {
                m.obj(h);
            }
            if let Some(x) = &c.extra {
                for f in &x.fields {
                    f.trace(out);
                }
                m.val(&x.field_key);
            }
        }
        Kind::Native { data, .. } => m.val(data),
        Kind::Bound { target, this, args } => {
            m.obj(*target);
            m.val(this);
            for a in bound_args(args) {
                m.val(a);
            }
        }
        Kind::BigInt(v) => m.val(v),
        Kind::Wasm(w) => w.trace(out),
        Kind::ImportRef { env, .. } => envs.push(*env),
        Kind::Wrapped { target } => m.obj(*target),
        Kind::Namespace(ns) => out.extend(ns.refs.iter().cloned()),
        Kind::Proxy { target, handler, away, .. } => {
            for x in [target, away, handler].into_iter().flatten() {
                m.obj(*x);
            }
        }
        Kind::MappedArguments { env, .. } => envs.push(*env),
        Kind::ArrayIter { obj, .. } => m.val(obj),
        Kind::ForIn { obj, .. } => m.obj(*obj),
        Kind::Generator(g) => g.trace(out, envs),
        Kind::Promise(p) => p.trace(out),
        Kind::Map(mp) => {
            for (k, v) in mp.iter() {
                m.val(k);
                m.val(v);
            }
        }
        Kind::Set(s) => {
            for v in s.iter() {
                m.val(v);
            }
        }
        Kind::CollIter { obj: Some(o), .. } => m.obj(*o),
        // (What is held weakly is looked at after the marking: `Vm::forget_weak`.)
        Kind::WeakMap(_) | Kind::WeakSet(_) | Kind::WeakRef(_) => {}
        Kind::FinReg { cleanup, cells } => {
            m.val(cleanup);
            for c in cells.iter() {
                m.val(&c.1);
            }
        }
        Kind::TypedArray(v) | Kind::DataView(v) => m.obj(v.buf),
        Kind::Array(e) => {
            for v in e.iter() {
                m.val(v);
            }
        }
        Kind::RegExpStringIter { r, .. } => m.obj(*r),
        Kind::IterHelper(h) => h.trace(out),
        Kind::DisposableStack { stack, .. } | Kind::AsyncDisposableStack { stack, .. } => m.obj(*stack),
        Kind::AsyncDispose { stack, completion, promise, .. } => {
            m.obj(*stack);
            for v in completion.iter() {
                m.val(v);
            }
            m.obj(*promise);
        }
        Kind::IterWrap { it, next } => {
            m.val(it);
            m.val(next);
        }
        Kind::DisposeStack(v) => {
            for (a, b, _) in v {
                m.val(a);
                m.val(b);
            }
        }
        _ => {}
    }
}

#[inline]
fn trace_slot(s: &Slot, m: &mut Marks) {
    match s {
        Slot::Data(v) => m.val(v),
        Slot::Accessor { get, set } => {
            if let Some(g) = get {
                m.obj(*g);
            }
            if let Some(s) = set {
                m.obj(*s);
            }
        }
    }
}

