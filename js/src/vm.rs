//! The virtual machine: explicit frames on the engine's own stack, the heap of objects and environments,
//! the abstract operations of the language (ECMA-262 clause 7) and the garbage collector.

use crate::compiler::{Code, FuncTemplate, Op, ScopeInfo};
use crate::object::*;
use crate::value::*;
use crate::{Host, JsError, Limits};
use crate::math::FloatExt;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvId(pub u32);

pub type PrivateName = SymId;
/// A function of the engine that the host's prelude may use (`Engine::run_prelude`).
pub type NativeTool = NativeFn;

/// `CallEval` flag: the call is in tail position.
pub const TAIL_EVAL: u32 = 1 << 30;

/// The global `let` / `const` / `class` bindings: (value, is const). Names are never removed, so the place of one
/// stays the same.
#[derive(Default)]
pub struct GlobalLex {
    places: BTreeMap<JsStr, u32>,
    vals: Vec<(Value, bool)>,
}

impl GlobalLex {
    pub fn contains_key(&self, k: &JsStr) -> bool {
        self.places.contains_key(k)
    }
    pub fn get(&self, k: &JsStr) -> Option<&(Value, bool)> {
        self.vals.get(*self.places.get(k)? as usize)
    }
    pub fn insert(&mut self, k: JsStr, v: (Value, bool)) {
        match self.places.get(&k) {
            Some(i) => self.vals[*i as usize] = v,
            None => {
                self.places.insert(k, self.vals.len() as u32);
                self.vals.push(v);
            }
        }
    }
    pub fn values(&self) -> impl Iterator<Item = &(Value, bool)> {
        self.vals.iter()
    }
}

/// Where a global name was found the last time, kept for each name constant of a piece of code.
#[derive(Clone, Copy, Default)]
pub enum GlobalPlace {
    #[default]
    Unknown,
    /// A property of the global object, while there are this many global lexical bindings (a new one may hide it).
    Prop(u32, u32),
    Lex(u32),
}

/// Where an identifier resolved (the base of a Reference Record).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Binding {
    Unresolvable,
    /// An object environment record: a `with` object or the global object.
    Obj(ObjId),
    /// A declarative environment (a scope slot or a binding added by sloppy eval).
    Decl(EnvId),
    /// A global `let` / `const` / `class`.
    GlobalLex,
}

impl Binding {
    /// Encodes the binding as an internal stack value (never visible to programs).
    pub fn to_value(self) -> Value {
        match self {
            Binding::Unresolvable => Value::Undefined,
            Binding::Obj(o) => Value::Obj(o),
            Binding::Decl(e) => Value::Num(e.0 as f64),
            Binding::GlobalLex => Value::Bool(true),
        }
    }
    pub fn from_value(v: &Value) -> Binding {
        match v {
            Value::Obj(o) => Binding::Obj(*o),
            Value::Num(n) => Binding::Decl(EnvId(*n as u32)),
            Value::Bool(true) => Binding::GlobalLex,
            _ => Binding::Unresolvable,
        }
    }
}

pub struct Env {
    pub parent: Option<EnvId>,
    pub slots: Vec<Value>,
    pub scope: Option<Rc<ScopeInfo>>,
    pub with_obj: Option<ObjId>,
    /// Bindings added at run time by sloppy direct eval (`var` / function declarations).
    pub extra: Vec<(JsStr, Value)>,
    /// Given back by its frame; in `free_envs`.
    pub free: bool,
}

/// The property names the engine itself uses most, made once.
pub struct Keys {
    pub name: PropKey,
    pub prototype: PropKey,
    pub constructor: PropKey,
    pub arguments: PropKey,
    pub caller: PropKey,
    pub value: PropKey,
    pub done: PropKey,
    pub next: PropKey,
    pub return_: PropKey,
    pub index: PropKey,
    pub input: PropKey,
    pub groups: PropKey,
    pub last_index: PropKey,
    /// The names in a property descriptor.
    pub desc: [PropKey; 6],
}

/// What `typeof` can answer.
const TYPE_NAMES: [&str; 8] = ["undefined", "object", "boolean", "number", "string", "symbol", "bigint", "function"];

/// A class element kept on the class constructor ([[Fields]], [[PrivateMethods]], static elements).
#[derive(Clone)]
pub struct FieldDef {
    /// Property key, or the private name (`Value::Sym`) for private elements.
    pub key: Value,
    /// Initializer / method / getter / static block body.
    pub init: Option<ObjId>,
    /// Private accessors: the setter.
    pub setter: Option<ObjId>,
    /// 0 public field, 1 private field, 2 private method, 3 private accessor, 5 static block.
    pub kind: u8,
    pub is_static: bool,
}

impl FieldDef {
    pub fn trace(&self, out: &mut Vec<Value>) {
        out.push(self.key.clone());
        if let Some(i) = self.init {
            out.push(Value::Obj(i));
        }
        if let Some(i) = self.setter {
            out.push(Value::Obj(i));
        }
    }
}

pub struct GenState {
    pub frame: Option<Frame>,
    /// 0 suspended at the start, 1 suspended at a yield, 2 executing, 3 completed.
    pub state: u8,
    /// 0 generator, 1 async function (an internal object: never given to scripts), 2 async generator
    /// (state 4 = draining-queue).
    pub kind: u8,
    /// Async functions: the promise returned to the caller.
    pub promise: Option<ObjId>,
    /// Async generators: the AsyncGeneratorQueue (mode 0 next, 1 throw, 2 return; value; capability).
    pub queue: Vec<(u8, Value, crate::promise::Capability)>,
}

impl GenState {
    pub fn trace(&self, out: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        if let Some(f) = &self.frame {
            f.trace(out, envs);
        }
        if let Some(p) = self.promise {
            out.push(Value::Obj(p));
        }
        for (_, v, c) in &self.queue {
            out.push(v.clone());
            out.push(c.promise.clone());
            out.push(c.resolve.clone());
            out.push(c.reject.clone());
        }
    }
}

pub use crate::promise::PromiseState;

#[derive(Clone)]
pub struct Handler {
    pub pc: u32,
    pub stack: usize,
    pub env: EnvId,
}

pub struct Frame {
    pub code: Rc<Code>,
    pub pc: usize,
    pub stack: Vec<Value>,
    pub env: EnvId,
    pub func: Option<ObjId>,
    pub args: Vec<Value>,
    /// How many arguments the call had (kept even when `args` is not).
    pub argc: u32,
    pub handlers: Vec<Handler>,
    /// For [[Construct]] of a base constructor: the object created for `this`.
    pub construct_this: Option<Value>,
    pub is_construct: bool,
    /// The function environment (slot 0 = this).
    pub fn_env: EnvId,
    /// The generator object whose body this frame runs.
    pub generator: Option<ObjId>,
    /// The realm of the running function (the VM switches to it while this frame runs).
    pub realm: u32,
}

impl Frame {
    fn trace(&self, out: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        out.extend(self.stack.iter().cloned());
        out.extend(self.args.iter().cloned());
        envs.push(self.env);
        for h in &self.handlers {
            envs.push(h.env);
        }
        if let Some(f) = self.func {
            out.push(Value::Obj(f));
        }
        if let Some(t) = &self.construct_this {
            out.push(t.clone());
        }
        if let Some(g) = self.generator {
            out.push(Value::Obj(g));
        }
    }
}

pub struct SymbolInfo {
    pub description: Option<JsStr>,
    /// Private names: 1 field, 2 method, 3 accessor (0 = an ordinary symbol).
    pub private: u8,
}

/// The well-known intrinsic objects of the realm.
#[derive(Default, Clone)]
pub struct Intrinsics {
    pub object_proto: Option<ObjId>,
    pub function_proto: Option<ObjId>,
    pub array_proto: Option<ObjId>,
    pub string_proto: Option<ObjId>,
    pub number_proto: Option<ObjId>,
    pub boolean_proto: Option<ObjId>,
    pub symbol_proto: Option<ObjId>,
    pub bigint_proto: Option<ObjId>,
    pub error_proto: Option<ObjId>,
    pub iterator_proto: Option<ObjId>,
    pub array_iter_proto: Option<ObjId>,
    pub generator_proto: Option<ObjId>,
    pub generator_function_proto: Option<ObjId>,
    pub promise_proto: Option<ObjId>,
    pub promise_ctor: Option<ObjId>,
    pub async_function_proto: Option<ObjId>,
    pub async_generator_proto: Option<ObjId>,
    pub async_generator_function_proto: Option<ObjId>,
    pub async_from_sync_proto: Option<ObjId>,
    pub async_iterator_proto: Option<ObjId>,
    pub map_proto: Option<ObjId>,
    pub set_proto: Option<ObjId>,
    pub weakmap_proto: Option<ObjId>,
    pub weakset_proto: Option<ObjId>,
    pub map_iter_proto: Option<ObjId>,
    pub set_iter_proto: Option<ObjId>,
    pub weakref_proto: Option<ObjId>,
    pub finreg_proto: Option<ObjId>,
    pub arraybuffer_proto: Option<ObjId>,
    pub arraybuffer_ctor: Option<ObjId>,
    pub sab_proto: Option<ObjId>,
    pub sab_ctor: Option<ObjId>,
    pub typed_array_proto: Option<ObjId>,
    pub ta_ctors: Vec<Option<ObjId>>,
    pub ta_protos: Vec<Option<ObjId>>,
    pub dataview_proto: Option<ObjId>,
    pub date_proto: Option<ObjId>,
    pub string_iter_proto: Option<ObjId>,
    pub regexp_proto: Option<ObjId>,
    pub regexp_ctor: Option<ObjId>,
    pub regexp_string_iter_proto: Option<ObjId>,
    pub iterator_ctor: Option<ObjId>,
    pub iter_helper_proto: Option<ObjId>,
    pub wrap_valid_proto: Option<ObjId>,
    pub disposable_stack_proto: Option<ObjId>,
    pub async_disposable_stack_proto: Option<ObjId>,
    pub errors: Vec<(String, ObjId, ObjId)>,
    pub array_values: Option<ObjId>,
    pub array_ctor: Option<ObjId>,
    pub shadow_realm_proto: Option<ObjId>,
    /// %AbstractModuleSource%, made at its first use.
    pub abstract_module_source: Option<ObjId>,
    /// Duration, PlainDate, PlainTime, PlainDateTime, PlainYearMonth, PlainMonthDay, Instant, ZonedDateTime.
    pub temporal_protos: Vec<Option<ObjId>>,
    pub throw_type_error: Option<ObjId>,
    /// The prototypes of the objects of WebAssembly (`wasm`).
    pub wasm: [Option<ObjId>; 8],
    pub eval: Option<ObjId>,
}

/// The per-realm part of the VM (9.3 Realms) for realms not running now; the running realm's state lives in
/// the `Vm` fields themselves (`intr`, `global`, …) and is swapped in and out by `switch_realm`.
pub struct RealmState {
    pub intr: alloc::boxed::Box<Intrinsics>,
    pub global: ObjId,
    pub outer: ObjId,
    pub global_env: EnvId,
    pub global_lex: Box<GlobalLex>,
    pub template_cache: Vec<(usize, ObjId)>,
    pub regexp_statics: Box<crate::regexp_builtins::Statics>,
}

pub struct WellKnown {
    pub iterator: SymId,
    pub async_iterator: SymId,
    pub has_instance: SymId,
    pub to_primitive: SymId,
    pub to_string_tag: SymId,
    pub unscopables: SymId,
    pub species: SymId,
    pub is_concat_spreadable: SymId,
    pub match_: SymId,
    pub match_all: SymId,
    pub replace: SymId,
    pub search: SymId,
    pub split: SymId,
    pub dispose: SymId,
    pub async_dispose: SymId,
}

pub struct Vm {
    pub objects: Vec<Option<Object>>,
    free_objects: Vec<u32>,
    pub envs: Vec<Option<Env>>,
    free_envs: Vec<u32>,
    pub symbols: Vec<SymbolInfo>,
    pub symbol_registry: Vec<(JsStr, SymId)>,
    pub global: ObjId,
    /// What scripts of this realm see as their global object (`this`, `globalThis`): the global itself, or the object
    /// that stands for it (`outer`).
    pub outer: ObjId,
    /// The site of a realm, by its global object: between different ones an `outer` object shows only its narrow side.
    pub sites: BTreeMap<ObjId, u32>,
    /// By global object: who is asked before a text becomes a program there (`guard` of the prelude). `None` = nobody is
    /// left to ask (the realm was released): the answer is no.
    pub guards: BTreeMap<ObjId, Option<ObjId>>,
    pub global_env: EnvId,
    pub global_lex: Box<GlobalLex>,
    pub intr: alloc::boxed::Box<Intrinsics>,
    pub wk: WellKnown,
    pub frames: Vec<Frame>,
    pub host: Box<dyn Host>,
    pub limits: Limits,
    pub steps: u64,
    pub fatal: Option<JsError>,
    pub native_depth: u32,
    /// The collector may run up to one level above this one: below it, all native code at work keeps its values where the
    /// collector sees them (see `sees_through`).
    pub gc_base: u32,
    allocs_since_gc: usize,
    /// Collect after this many allocations: at least as many as objects survived the last time.
    gc_after: usize,
    pub template_cache: Vec<(usize, ObjId)>,
    /// Extra GC roots held by native code.
    pub roots: Vec<Value>,
    /// What all WebAssembly modules share.
    pub wasm: crate::wasm::exec::Store,
    /// Stands in for a missing object (never reached by valid ids).
    dead: Object,
    /// The native function being run (so it can read its own data).
    pub current_native: Option<ObjId>,
    /// The key "length", made once.
    pub k_length: PropKey,
    pub keys: Keys,
    /// The engine's fixed texts, made once (part 272).
    pub atoms: Atoms,
    /// An `Object.prototype` (its number) and the stamp of its table when it was seen to have none of the keys of a
    /// property descriptor (part 277; `builtins::plain_desc`).
    pub desc_base: core::cell::Cell<(u32, u64)>,
    /// Where `Symbol.iterator` was last found in `Array.prototype` and `next` in %ArrayIteratorPrototype% (part 288).
    /// Places last found of: `Symbol.iterator` on `Array.prototype`, `next` on %ArrayIteratorPrototype% (part 288),
    /// `constructor` on `Array.prototype`, `Symbol.species` on `Array` (part 319).
    pub(crate) iter_places: [core::cell::Cell<u32>; 4],
    /// The one-unit strings of the first 256 units, made once.
    pub chars: Vec<JsStr>,
    /// While `generator_step` runs: how many frames there are when its generator is on top, and how that one
    /// answered (0 an object or not yet, 1 a bare value, 2 done).
    direct: (usize, u8),
    /// The host's time zone, once asked for: None inside = it has no name the engine knows.
    pub local_zone: Option<Option<crate::temporal::Tz>>,
    /// Compiled regular expressions used lately.
    pub regexps: Vec<Option<crate::regexp_builtins::ReData>>,
    /// The backtrack list of the expression machine, kept empty between runs (part 356).
    pub(crate) re_stack: Vec<crate::regex_exec::Bt>,
    /// See `key`.
    names: core::cell::RefCell<Vec<Option<((usize, usize), PropKey)>>>,
    /// Operand stacks and argument lists of finished frames, to be used again.
    spare: Vec<Vec<Value>>,
    /// Short texts made by `piece` lately, two places for each hash (part 301).
    pieces: Vec<Option<JsStr>>,
    /// Texts cut lately by `split`, with their pieces, two places for each hash (part 362); see `split_memo`.
    splits: Vec<Option<(JsStr, JsStr, Vec<JsStr>)>>,
    /// The memory `splits` holds, counted as in `split_cost`.
    split_units: usize,
    /// The engine's own scripts (`eval_own`), translated once per machine (part 303).
    own_code: Vec<(&'static str, Rc<Code>)>,
    /// Names written in the engine's code, by their address (`static_atom`, part 305).
    static_atoms: Vec<Option<((usize, usize), JsStr)>>,
    /// Where `RegExp.prototype` held `flags`, the eight flag getters and `exec` the last time they were looked for (part 313).
    pub flag_places: [core::cell::Cell<u32>; 10],
    /// Annex B.3.6: the objects with an [[IsHTMLDDA]] slot (falsy, typeof "undefined", == null): `document.all` of every
    /// page, and the one of the test262 host.
    pub htmldda: Vec<ObjId>,
    /// Host objects and host functions already given to JavaScript: (host id, is function) -> object.
    pub host_objects: BTreeMap<(u64, bool), ObjId>,
    /// The job queue (promise reactions, thenable resolution), run by the host with `Engine::run_jobs`.
    pub jobs: alloc::collections::VecDeque<crate::promise::Job>,
    /// The module map: every module loaded so far (16.2.1.7 HostLoadImportedModule keeps them once per name).
    pub modules: Vec<crate::module::ModInst>,
    /// Dynamic imports that the host has not answered yet.
    pub imports: Vec<crate::module::Parked>,
    pub next_import: u32,
    /// Makes the object of a style sheet module (a function of the host's prelude: text, global object, address).
    pub sheet_maker: Option<ObjId>,
    /// The tag of the next script or module given by the host.
    pub next_tag: u32,
    /// Code made now from text belongs to no script (the handlers written in attributes).
    pub tagless: bool,
    /// The weak collections and references met by the marking under way.
    weak: Vec<ObjId>,
    /// What a script got out of a `WeakRef`: it stays until the work of now ends ("KeepDuringJob").
    pub kept: alloc::collections::BTreeSet<ObjId>,
    /// Pending Atomics.waitAsync calls.
    pub waits: Vec<crate::typed::AsyncWait>,
    /// IncrementModuleAsyncEvaluationCount.
    pub module_async_count: u64,
    /// The host wants to know about rejected promises that nobody waits for: those found since it asked the last time,
    /// with their realm and the script at work, and those that somebody began to wait for after it was told.
    pub tracks_rejections: bool,
    pub rejected: Vec<(ObjId, u32, Rc<str>)>,
    pub handled_late: Vec<(ObjId, u32)>,
    /// Where the last value that is not an error was thrown from.
    pub last_throw: crate::object::Trace,
    /// Name of the script run last, for code that comes from no script.
    pub script_name: alloc::string::String,
    /// The host's own script for the start of every realm (`Engine::set_prelude`).
    pub prelude: Option<Rc<Code>>,
    /// The job queue is being emptied (a checkpoint inside it does nothing).
    pub in_jobs: bool,
    /// The last exception handed to the host (`Engine::take_thrown`).
    pub last_thrown: Option<Value>,
    /// The script of the page used up its steps and is being stopped with this error, which no `catch` or `finally` of a page sees
    /// (`out_of_steps`). Until the next task.
    pub stopping: Option<ObjId>,
    /// For the lists of the prelude: the object that counts the changes, the array of the nodes by number (`lists`).
    pub lists: Option<(ObjId, ObjId)>,
    list_names: [JsStr; 8],
    /// What `typeof` gives, made once.
    type_names: [JsStr; 8],
    /// The legacy RegExp static values (input, lastMatch, lastParen, leftContext, rightContext, $1-$9);
    /// `Empty` = invalidated by a match of a subclass instance.
    pub regexp_statics: Box<crate::regexp_builtins::Statics>,
    /// The running realm (0 = the first one).
    pub cur_realm: u32,
    /// Every realm's state when more than one exists (the running one's entry is a placeholder).
    pub realms: Vec<RealmState>,
    /// The realm made last.
    pub last_realm: u32,
    /// The [[Realm]] of functions made in realms other than 0.
    /// (By object id; shorter than `objects` while there is one realm.)
    pub fn_realms: Vec<u16>,
    /// Realms the host does not need any more (`release_realm`): they go when nothing of them is in use.
    released: Vec<u32>,
    /// The list given by `groups(list)`: while realms let go wait, every pass takes out of it, for the marking, the
    /// elements of the groups `Host::dead_groups` names (part 373).
    group_list: Option<ObjId>,
    /// By realm: did the last marking reach a function of it? (Set while marking.)
    realm_seen: Vec<bool>,
    /// The marks of the last marking, one bit per object (part 306), and the stack of objects marked but not visited.
    marks: Vec<u64>,
    mark_stack: Vec<u32>,
    /// The same for environments (part 307).
    env_marks: Vec<u64>,
    /// How many since the last collection.
    released_now: u32,
    /// Places in `realms` left by them.
    free_realms: Vec<u32>,
}

pub type Res<T> = Result<T, Value>;

/// Places of `Vm::key`'s table.
const NAME_SLOTS: usize = 509;

/// The fewest allocations between two collections.
const GC_MIN: usize = 200_000;

const NO_SCOPE: Option<Rc<ScopeInfo>> = None;

impl Vm {
    pub fn new(host: Box<dyn Host>, limits: Limits) -> Vm {
        // The fixed keys are the machine's own names (part 324), as the prelude's code will be.
        let mut atoms = Atoms::default();
        let (keys, k_length) = fixed_keys(&mut atoms);
        let wk = WellKnown {
            iterator: SymId(0),
            async_iterator: SymId(1),
            has_instance: SymId(2),
            to_primitive: SymId(3),
            to_string_tag: SymId(4),
            unscopables: SymId(5),
            species: SymId(6),
            is_concat_spreadable: SymId(7),
            match_: SymId(8),
            match_all: SymId(9),
            replace: SymId(10),
            search: SymId(11),
            split: SymId(12),
            dispose: SymId(13),
            async_dispose: SymId(14),
        };
        let names = [
            "Symbol.iterator",
            "Symbol.asyncIterator",
            "Symbol.hasInstance",
            "Symbol.toPrimitive",
            "Symbol.toStringTag",
            "Symbol.unscopables",
            "Symbol.species",
            "Symbol.isConcatSpreadable",
            "Symbol.match",
            "Symbol.matchAll",
            "Symbol.replace",
            "Symbol.search",
            "Symbol.split",
            "Symbol.dispose",
            "Symbol.asyncDispose",
        ];
        let symbols = names.iter().map(|n| SymbolInfo { description: Some(JsStr::from_str(n)), private: 0 }).collect();
        let mut vm = Vm {
            objects: Vec::new(),
            free_objects: Vec::new(),
            envs: Vec::new(),
            free_envs: Vec::new(),
            symbols,
            symbol_registry: Vec::new(),
            global: ObjId(0),
            outer: ObjId(0),
            sites: BTreeMap::new(),
            guards: BTreeMap::new(),
            global_env: EnvId(0),
            global_lex: Box::default(),
            intr: Default::default(),
            wk,
            frames: Vec::new(),
            host,
            limits,
            steps: 0,
            fatal: None,
            native_depth: 0,
            gc_base: 0,
            allocs_since_gc: 0,
            gc_after: GC_MIN,
            template_cache: Vec::new(),
            roots: Vec::new(),
            wasm: Default::default(),
            dead: Object::new(None, Kind::Ordinary),
            current_native: None,
            k_length,
            atoms,
            desc_base: core::cell::Cell::new((u32::MAX, 0)),
            iter_places: [core::cell::Cell::new(0), core::cell::Cell::new(0), core::cell::Cell::new(0), core::cell::Cell::new(0)],
            keys,
            chars: (0..256).map(|u| JsStr::from_slice(&[u])).collect(),
            names: Default::default(),
            direct: (0, 0),
            local_zone: None,
            regexps: Vec::new(),
            re_stack: Vec::new(),
            spare: Vec::new(),
            pieces: Vec::new(),
            splits: Vec::new(),
            split_units: 0,
            own_code: Vec::new(),
            static_atoms: Vec::new(),
            flag_places: Default::default(),
            htmldda: Vec::new(),
            host_objects: BTreeMap::new(),
            jobs: alloc::collections::VecDeque::new(),
            modules: Vec::new(),
            imports: Vec::new(),
            next_import: 1,
            sheet_maker: None,
            next_tag: 0,
            tagless: false,
            weak: Vec::new(),
            kept: Default::default(),
            waits: Vec::new(),
            module_async_count: 0,
            tracks_rejections: false,
            rejected: Vec::new(),
            handled_late: Vec::new(),
            last_throw: None,
            script_name: alloc::string::String::new(),
            last_thrown: None,
            stopping: None,
            lists: None,
            type_names: TYPE_NAMES.map(JsStr::from_str),
            list_names: ["items", "ids", "compute", "version", "tree", "attrs", "type", "capture"].map(JsStr::from_str),
            in_jobs: false,
            prelude: None,
            regexp_statics: Default::default(),
            cur_realm: 0,
            realms: Vec::new(),
            last_realm: 0,
            fn_realms: Vec::new(),
            released: Vec::new(),
            group_list: None,
            realm_seen: Vec::new(),
            marks: Vec::new(),
            mark_stack: Vec::new(),
            env_marks: Vec::new(),
            released_now: 0,
            free_realms: Vec::new(),
        };
        vm.global_env = vm.alloc_env(None, 0, NO_SCOPE);
        crate::builtins::setup(&mut vm);
        vm.outer = vm.global;
        vm
    }

    // ------------------------------------------------------------------ heap

    /// Approximate memory in use (objects + environments), checked against `Limits::max_memory_bytes`.
    fn over_memory(&mut self) -> bool {
        let live = (self.objects.len() - self.free_objects.len()) * 160 + (self.envs.len() - self.free_envs.len()) * 96;
        if live > self.limits.max_memory_bytes {
            if self.fatal.is_none() {
                self.fatal = Some(JsError::OutOfMemory);
            }
            return true;
        }
        false
    }

    pub fn alloc(&mut self, o: Object) -> ObjId {
        self.allocs_since_gc += 1;
        if self.free_objects.is_empty() && self.objects.len() % 4096 == 0 {
            self.over_memory();
        }
        let callable = self.cur_realm != 0 && o.is_callable();
        let id = if let Some(i) = self.free_objects.pop() {
            // The slot is empty: written without dropping what was there (part 369).
            fill_empty(&mut self.objects[i as usize], o);
            ObjId(i)
        } else {
            self.objects.push(Some(o));
            ObjId((self.objects.len() - 1) as u32)
        };
        if callable {
            let k = id.0 as usize;
            if self.fn_realms.len() <= k {
                self.fn_realms.resize(self.objects.len().max(k + 1), 0);
            }
            self.fn_realms[k] = self.cur_realm as u16;
        }
        id
    }

    // ------------------------------------------------------------------ realms (9.3)

    /// Makes realm `r` the running one (swaps the realm-specific fields).
    pub fn switch_realm(&mut self, r: u32) {
        if r == self.cur_realm || (r as usize) >= self.realms.len() {
            return;
        }
        let cur = self.cur_realm as usize;
        for idx in [cur, r as usize] {
            let st = &mut self.realms[idx];
            core::mem::swap(&mut self.intr, &mut st.intr);
            core::mem::swap(&mut self.global, &mut st.global);
            core::mem::swap(&mut self.outer, &mut st.outer);
            core::mem::swap(&mut self.global_env, &mut st.global_env);
            core::mem::swap(&mut self.global_lex, &mut st.global_lex);
            core::mem::swap(&mut self.template_cache, &mut st.template_cache);
            core::mem::swap(&mut self.regexp_statics, &mut st.regexp_statics);
        }
        self.cur_realm = r;
    }

    /// The realm of function `o` (bound functions and proxies: their target's); revoked proxies give the
    /// running realm.
    pub fn fn_realm(&self, o: ObjId) -> u32 {
        if self.realms.is_empty() {
            return 0;
        }
        let mut cur = o;
        for _ in 0..10_000 {
            match &self.obj(cur).kind {
                Kind::Bound { target, .. } => cur = *target,
                Kind::Proxy { target: Some(t), .. } => cur = *t,
                Kind::Proxy { .. } => return self.cur_realm,
                _ => return self.fn_realms.get(cur.0 as usize).copied().unwrap_or(0) as u32,
            }
        }
        self.cur_realm
    }

    /// GetFunctionRealm (7.3.24): TypeError for a revoked proxy.
    pub fn get_function_realm(&mut self, o: ObjId) -> Res<u32> {
        let mut cur = o;
        for _ in 0..10_000 {
            match &self.obj(cur).kind {
                Kind::Bound { target, .. } => cur = *target,
                Kind::Proxy { target: Some(t), .. } => cur = *t,
                Kind::Proxy { .. } => return self.type_error("Cannot get the realm of a revoked proxy"),
                _ => return Ok(if self.realms.is_empty() { 0 } else { self.fn_realms.get(cur.0 as usize).copied().unwrap_or(0) as u32 }),
            }
        }
        Ok(self.cur_realm)
    }

    /// The intrinsic objects of a realm as a flat list (the same order for every realm).
    fn intrinsic_list(i: &Intrinsics) -> Vec<Option<ObjId>> {
        let mut v = alloc::vec![
            i.object_proto, i.function_proto, i.array_proto, i.string_proto, i.number_proto, i.boolean_proto, i.symbol_proto,
            i.bigint_proto, i.error_proto, i.iterator_proto, i.array_iter_proto, i.generator_proto, i.generator_function_proto,
            i.promise_proto, i.promise_ctor, i.async_function_proto, i.async_generator_proto, i.async_generator_function_proto,
            i.async_from_sync_proto, i.async_iterator_proto, i.map_proto, i.set_proto, i.weakmap_proto, i.weakset_proto,
            i.map_iter_proto, i.set_iter_proto, i.weakref_proto, i.finreg_proto, i.arraybuffer_proto, i.arraybuffer_ctor,
            i.sab_proto, i.sab_ctor, i.typed_array_proto, i.dataview_proto, i.date_proto, i.string_iter_proto, i.regexp_proto,
            i.regexp_ctor, i.regexp_string_iter_proto, i.iterator_ctor, i.iter_helper_proto, i.wrap_valid_proto,
            i.disposable_stack_proto, i.async_disposable_stack_proto, i.array_values, i.throw_type_error, i.eval, i.array_ctor,
            i.shadow_realm_proto, i.abstract_module_source,
        ];
        v.extend(i.ta_ctors.iter().copied());
        v.extend(i.ta_protos.iter().copied());
        v.extend(i.temporal_protos.iter().copied());
        v.extend(i.wasm);
        for (_, a, b) in &i.errors {
            v.push(Some(*a));
            v.push(Some(*b));
        }
        v
    }

    /// The same intrinsic as `o` (of the running realm) in realm `r`.
    fn intrinsic_in_realm(&self, o: Option<ObjId>, r: u32) -> Option<ObjId> {
        let o = o?;
        let st = self.realms.get(r as usize)?;
        let mine = Self::intrinsic_list(&self.intr);
        let k = mine.iter().position(|x| *x == Some(o))?;
        Self::intrinsic_list(&st.intr).get(k).copied().flatten().or(Some(o))
    }

    /// $262.createRealm: a new realm with its own intrinsics and global object; returns its global.
    pub fn create_realm(&mut self) -> ObjId {
        self.create_realm_inner(true)
    }

    /// A new realm (the last of `realms`); `test262` adds the `$262` object to its global.
    pub fn create_realm_inner(&mut self, test262: bool) -> ObjId {
        if self.realms.is_empty() {
            self.realms.push(RealmState { intr: Default::default(), global: self.global, outer: self.outer, global_env: self.global_env, global_lex: Box::default(), template_cache: Vec::new(), regexp_statics: Default::default() });
        }
        let genv = self.alloc_env(None, 0, NO_SCOPE);
        let st = RealmState { intr: Default::default(), global: self.global, outer: self.outer, global_env: genv, global_lex: Box::default(), template_cache: Vec::new(), regexp_statics: Default::default() };
        let id = match self.free_realms.pop() {
            Some(k) => {
                self.realms[k as usize] = st;
                k
            }
            None => {
                self.realms.push(st);
                (self.realms.len() - 1) as u32
            }
        };
        self.last_realm = id;
        let saved = self.cur_realm;
        self.switch_realm(id);
        crate::builtins::setup(self);
        if test262 {
            crate::builtins::setup_test262(self);
        }
        let g = self.global;
        self.outer = g;
        self.switch_realm(saved);
        g
    }

    /// The realm with this global object.
    pub fn realm_of_global(&self, g: ObjId) -> Option<u32> {
        if g == self.global {
            return Some(self.cur_realm);
        }
        self.realms.iter().enumerate().find(|(i, r)| *i as u32 != self.cur_realm && r.global == g).map(|(i, _)| i as u32)
    }

    /// Runs the prelude in the running realm and calls its function with `args`.
    pub fn call_prelude(&mut self, args: &[Value]) -> Res<Value> {
        let Some(code) = self.prelude.clone() else { return self.type_error("no prelude") };
        // (The collector has to wait: only we hold the arguments, and the host is not yet holding what it is given.)
        self.native_depth += 1;
        let r = match self.run_script(code) {
            Ok(f) => self.call(&f, Value::Undefined, args),
            Err(_) => Err(self.last_thrown.take().unwrap_or(Value::Undefined)),
        };
        self.native_depth -= 1;
        r
    }

    pub fn alloc_env(&mut self, parent: Option<EnvId>, n: u32, scope: Option<Rc<ScopeInfo>>) -> EnvId {
        self.allocs_since_gc += 1;
        if self.free_envs.is_empty() && self.envs.len() % 4096 == 0 {
            self.over_memory();
        }
        if let Some(i) = self.free_envs.pop() {
            if let Some(Some(e)) = self.envs.get_mut(i as usize) {
                // Its slots were emptied when it was given back; the memory is used again (set one by one, part 369).
                e.slots.clear();
                e.slots.reserve(n as usize);
                for _ in 0..n {
                    e.slots.push(Value::Undefined);
                }
                e.parent = parent;
                e.scope = scope;
                e.free = false;
                return EnvId(i);
            }
            if let Some(slot) = self.envs.get_mut(i as usize) {
                fill_empty(slot, Env { parent, slots: undefined_slots(n), scope, with_obj: None, extra: Vec::new(), free: false });
                return EnvId(i);
            }
        }
        self.envs.push(Some(Env { parent, slots: undefined_slots(n), scope, with_obj: None, extra: Vec::new(), free: false }));
        EnvId((self.envs.len() - 1) as u32)
    }

    /// Gives back an environment nothing refers to any more; returns its parent.
    fn release_env(&mut self, id: EnvId) -> Option<EnvId> {
        let e = self.envs.get_mut(id.0 as usize)?.as_mut()?;
        if e.free {
            return None;
        }
        e.slots.clear();
        e.scope = None;
        e.with_obj = None;
        e.extra.clear();
        e.free = true;
        self.free_envs.push(id.0);
        self.allocs_since_gc = self.allocs_since_gc.saturating_sub(1);
        e.parent.take()
    }

    /// Gives back the environments from `env` out to `last`.
    fn release_envs(&mut self, env: EnvId, last: EnvId) {
        let mut cur = Some(env);
        while let Some(e) = cur {
            cur = self.release_env(e);
            if e == last {
                break;
            }
        }
    }

    /// The end of a frame: its environments (when nothing can have kept them) and its memory are used again.
    fn recycle(&mut self, frame: Frame) {
        if frame.generator.is_none() && frame.func.is_some() && !frame.code.captures {
            self.release_envs(frame.env, frame.fn_env);
        }
        self.give_back(frame.stack);
        self.give_back(frame.args);
    }

    fn give_back(&mut self, mut v: Vec<Value>) {
        if v.capacity() > 0 && v.capacity() <= 256 && self.spare.len() < 256 {
            v.clear();
            self.spare.push(v);
        }
    }

    /// From now on the machine's names and those of the compiled prelude (`t`) are the same copies (part 324).
    pub fn link_names(&mut self, t: Rc<core::cell::RefCell<crate::compiler::Strings>>) {
        self.atoms.link(t);
        (self.keys, self.k_length) = fixed_keys(&mut self.atoms);
        self.names.borrow_mut().clear();
        self.static_atoms.clear();
    }
    pub fn names_linked(&self) -> bool {
        self.atoms.linked()
    }

    /// The property key of a name written in the engine's code; made once (found again by the name's address).
    pub fn key(&self, name: &'static str) -> PropKey {
        let at = (name.as_ptr() as usize, name.len());
        let slot = at.0.wrapping_mul(31).wrapping_add(at.1) % NAME_SLOTS;
        let mut names = self.names.borrow_mut();
        if let Some(Some((a, k))) = names.get(slot) {
            if *a == at {
                return k.clone();
            }
        }
        let k = self.atoms.find(name).map_or_else(|| PropKey::from_str(name), PropKey::Str);
        if names.is_empty() {
            names.resize(NAME_SLOTS, None);
        }
        names[slot] = Some((at, k.clone()));
        k
    }

    /// The text `u`, the same one as made lately when it is short and was made by `piece` (part 301): the pieces
    /// of `split`, often the same words in every realm.
    pub fn piece(&mut self, u: &[u16]) -> JsStr {
        const PIECES: usize = 4096;
        if u.is_empty() || u.len() > 19 {
            return JsStr::from_slice(u);
        }
        let h = JsStr::hash_of(u);
        if self.pieces.is_empty() {
            self.pieces.resize(PIECES, None);
        }
        let i = (h as usize & (PIECES / 2 - 1)) * 2;
        let Some(two) = self.pieces.get_mut(i..i + 2) else { return JsStr::from_slice_hashed(u, h) };
        for j in 0..2 {
            if let Some(s) = &two[j] {
                if s.hash() == h && s.units() == u {
                    let s = s.clone();
                    two.swap(0, j);
                    return s;
                }
            }
        }
        let s = JsStr::from_slice_hashed(u, h);
        two[1] = two[0].take();
        two[0] = Some(s.clone());
        s
    }

    /// The pieces of `t` cut at every `sep`, if that same cut was kept lately by `split_keep` (part 362).
    pub fn split_memo(&mut self, t: &JsStr, sep: &JsStr) -> Option<Vec<Value>> {
        let i = split_slot(t, sep);
        let two = self.splits.get_mut(i..i + 2)?;
        for j in 0..2 {
            if let Some((a, b, parts)) = &two[j] {
                if (a.ptr_eq(t) || a == t) && (b.ptr_eq(sep) || b == sep) {
                    let out = parts.iter().map(|p| Value::Str(p.clone())).collect();
                    two.swap(0, j);
                    return Some(out);
                }
            }
        }
        None
    }

    /// Keeps the pieces of a cut for `split_memo`; when the kept memory would pass ~1 million, all is let go first.
    pub fn split_keep(&mut self, t: &JsStr, sep: &JsStr, parts: &[Value]) {
        const SLOTS: usize = 2048;
        const MAX: usize = 1 << 20;
        let cost = split_cost(t, sep, parts.len());
        if cost > MAX {
            return;
        }
        if self.splits.is_empty() {
            self.splits.resize(SLOTS, None);
        }
        if self.split_units + cost > MAX {
            self.splits.iter_mut().for_each(|s| *s = None);
            self.split_units = 0;
        }
        let i = split_slot(t, sep);
        let Some(two) = self.splits.get_mut(i..i + 2) else { return };
        if let Some((a, b, p)) = &two[1] {
            self.split_units = self.split_units.saturating_sub(split_cost(a, b, p.len()));
        }
        let kept = parts.iter().filter_map(|v| if let Value::Str(s) = v { Some(s.clone()) } else { None }).collect();
        two[1] = two[0].take();
        two[0] = Some((t.clone(), sep.clone(), kept));
        self.split_units += cost;
    }

    /// The one-unit string `u`.
    #[inline]
    pub fn unit_str(&self, u: u16) -> JsStr {
        match self.chars.get(u as usize) {
            Some(s) => s.clone(),
            None => JsStr::from_slice(&[u]),
        }
    }

    pub fn obj(&self, id: ObjId) -> &Object {
        match self.objects.get(id.0 as usize) {
            Some(Some(o)) => o,
            _ => &self.dead,
        }
    }

    pub fn obj_mut(&mut self, id: ObjId) -> Option<&mut Object> {
        self.objects.get_mut(id.0 as usize).and_then(|o| o.as_mut())
    }

    pub fn env(&self, id: EnvId) -> Option<&Env> {
        self.envs.get(id.0 as usize).and_then(|e| e.as_ref())
    }

    pub fn env_mut(&mut self, id: EnvId) -> Option<&mut Env> {
        self.envs.get_mut(id.0 as usize).and_then(|e| e.as_mut())
    }

    pub fn new_object(&mut self, proto: Option<ObjId>) -> ObjId {
        self.alloc(Object::new(proto, Kind::Ordinary))
    }

    pub fn plain_object(&mut self) -> ObjId {
        let p = self.intr.object_proto;
        self.new_object(p)
    }

    pub fn new_array(&mut self, items: Vec<Value>) -> ObjId {
        let p = self.intr.array_proto;
        let n = items.len();
        let mut arr = Object::new(p, Kind::Array(items));
        // Its `length` waits in the array itself until `unbare` puts it in `props` (part 318).
        arr.bare = crate::object::BARE;
        arr.alen = n as u32;
        self.alloc(arr)
    }

    pub fn new_symbol(&mut self, description: Option<JsStr>) -> SymId {
        self.symbols.push(SymbolInfo { description, private: 0 });
        SymId((self.symbols.len() - 1) as u32)
    }

    /// One step of work done by native code (loops over array lengths count against the step budget).
    pub fn charge(&mut self) -> Res<()> {
        self.steps += 1;
        if self.steps > self.limits.max_steps {
            return self.out_of_steps();
        }
        if self.fatal.is_some() {
            return Err(Value::Empty);
        }
        Ok(())
    }

    /// A SuppressedError { error, suppressed } (DisposeResources step 3.e.iii).
    pub fn suppressed_error(&mut self, e: Value, old: Value) -> Value {
        let err = self.make_error("SuppressedError", "");
        if let Value::Obj(eo) = err {
            if let Some(obj) = self.obj_mut(eo) {
                obj.props.remove(&PropKey::from_str("message"));
                obj.props.insert(PropKey::from_str("error"), Prop::data(e, true, false, true));
                obj.props.insert(PropKey::from_str("suppressed"), Prop::data(old, true, false, true));
            }
        }
        err
    }

    /// DisposeResources: calls the dispose methods in reverse order; errors are chained with
    /// SuppressedError. `completion` = Some(exception) when the scope is left by a throw.
    pub fn dispose_resources(&mut self, st: &Value, mut completion: Option<Value>) -> Res<()> {
        let list = match st {
            Value::Obj(o) => match self.obj_mut(*o) {
                Some(Object { kind: Kind::DisposeStack(list), .. }) => core::mem::take(list),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        for (value, method, _) in list.into_iter().rev() {
            if let Err(e) = self.call(&method, value, &[]) {
                if self.fatal.is_some() {
                    return Err(Value::Empty);
                }
                completion = Some(match completion {
                    Some(old) => self.suppressed_error(e, old),
                    None => e,
                });
            }
        }
        match completion {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// `n` steps of native work at once (big-number arithmetic).
    pub fn charge_n(&mut self, n: u64) -> Res<()> {
        self.steps = self.steps.saturating_add(n);
        self.charge()
    }

    // ------------------------------------------------------------------ errors

    pub fn make_error(&mut self, kind: &str, msg: &str) -> Value {
        let proto = self.intr.errors.iter().find(|(n, _, _)| n == kind).map(|(_, _, p)| *p).or(self.intr.error_proto);
        let trace = self.trace_here(TRACE);
        let o = self.alloc(Object::new(proto, Kind::Error(trace)));
        if let Some(obj) = self.obj_mut(o) {
            obj.props.insert(PropKey::from_str("message"), Prop::data(Value::str(msg), true, false, true));
        }
        Value::Obj(o)
    }

    /// The functions at work, the innermost first; our own code (without a name) is left out.
    pub fn trace_here(&self, most: usize) -> crate::object::Trace {
        let mut out: Vec<crate::object::Place> = Vec::new();
        for f in self.frames.iter().rev() {
            if f.code.src.name.get().is_none() {
                continue;
            }
            let name = match f.func.map(|f| &self.obj(f).kind) {
                Some(Kind::Function(c)) => c.template.name.clone(),
                _ => JsStr::from_str(""),
            };
            out.push(crate::object::Place { src: f.code.src.clone(), pos: f.code.place(f.pc.saturating_sub(1)), name });
            if out.len() == most {
                break;
            }
        }
        if out.is_empty() { None } else { Some(out.into()) }
    }

    /// What is called, as it is written in the source (for messages): `a.b.c`, `a[0]`, `f(...).g`.
    #[cold]
    #[inline(never)]
    fn callee_name(&self) -> Option<String> {
        let f = self.frames.last()?;
        f.code.src.name.get()?;
        let at = f.code.place(f.pc.saturating_sub(1)) as usize;
        written(&f.code.src.chars, at)
    }

    /// What is made by the running `new`.
    #[cold]
    #[inline(never)]
    fn made_name(&self) -> Option<String> {
        let f = self.frames.last()?;
        f.code.src.name.get()?;
        let at = f.code.place(f.pc.saturating_sub(1)) as usize;
        let mut l = f.code.src.chars.get(at..)?.iter().copied().take(300).peekable();
        if f.code.src.chars.get(at..at + 3)? == ['n', 'e', 'w'] {
            l.nth(2);
        }
        let name: String = l.skip_while(|c| c.is_whitespace()).take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '#')).collect();
        (!name.is_empty() && !name.starts_with('.')).then_some(name)
    }

    /// A value in a message, without running any code of the page: `5`, `x`, `#<Map>`, `[object Array]`.
    #[cold]
    #[inline(never)]
    pub fn shown(&self, v: &Value) -> String {
        match v {
            Value::Undefined | Value::Empty => "undefined".into(),
            Value::Null => "null".into(),
            Value::Bool(b) => (if *b { "true" } else { "false" }).into(),
            Value::Num(n) => number_to_string(*n),
            Value::Str(s) => s.to_rust(),
            Value::BigInt(_) => "bigint".into(),
            Value::Sym(_) => "Symbol()".into(),
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::Array(..) => "[object Array]".into(),
                Kind::Function(c) => alloc::format!("function {}", c.template.name.to_rust()),
                _ => alloc::format!("#<{}>", self.maker_name(*o)),
            },
        }
    }

    /// The name of the class that has made an object, as far as it can be read without running code.
    #[cold]
    #[inline(never)]
    pub fn maker_name(&self, o: ObjId) -> String {
        let (ctor, name) = (PropKey::from_str("constructor"), PropKey::from_str("name"));
        let data = |o: ObjId, k: &PropKey| self.obj(o).props.get(k).and_then(|p| if let Slot::Data(v) = &p.slot { Some(v.clone()) } else { None });
        let mut at = Some(o);
        for _ in 0..50 {
            let Some(x) = at else { break };
            if let Some(Value::Obj(c)) = data(x, &ctor) {
                return match (&self.obj(c).kind, data(c, &name)) {
                    (_, Some(Value::Str(s))) if s.len() > 0 => s.to_rust(),
                    (Kind::Function(c), _) if c.template.name.len() > 0 => c.template.name.to_rust(),
                    (Kind::Native { name: Some(n), .. }, _) if n.len() > 0 => n.to_rust(),
                    _ => "Object".into(),
                };
            }
            at = self.obj(x).proto;
        }
        "Object".into()
    }

    /// Like `shown`, with the kind of value before it: `number 5`, `string "x"`.
    #[cold]
    #[inline(never)]
    pub fn shown_with_kind(&self, v: &Value) -> String {
        match v {
            Value::Undefined | Value::Empty => "undefined".into(),
            Value::Str(s) => alloc::format!("string \"{}\"", s.to_rust()),
            Value::Obj(_) => self.shown(v),
            _ => alloc::format!("{} {}", self.type_of(v), self.shown(v)),
        }
    }

    #[cold]
    #[inline(never)]
    pub fn not_a_function<T>(&mut self, v: &Value) -> Res<T> {
        let m = alloc::format!("{} is not a function", self.shown_with_kind(v));
        self.type_error(&m)
    }

    #[cold]
    #[inline(never)]
    fn key_text(&self, k: &PropKey) -> String {
        match k {
            PropKey::Str(s) => s.to_rust(),
            PropKey::Sym(s) => alloc::format!("Symbol({})", self.symbols.get(s.0 as usize).and_then(|x| x.description.as_ref()).map(|d| d.to_rust()).unwrap_or_default()),
        }
    }

    /// `undefined[k]`, `null[k] = …`.
    #[cold]
    #[inline(never)]
    fn no_base<T>(&mut self, base: &Value, k: &Value, write: bool) -> Res<T> {
        let what = if matches!(base, Value::Null) { "null" } else { "undefined" };
        let key = match k {
            Value::Obj(_) => self.shown(k),
            _ => self.to_property_key(k).map(|k| self.key_text(&k)).unwrap_or_default(),
        };
        let m = if write { alloc::format!("Cannot set properties of {what} (setting '{key}')") } else { alloc::format!("Cannot read properties of {what} (reading '{key}')") };
        self.type_error(&m)
    }

    // (Errors are rare: what words them stays out of the way of what runs all the time.)

    #[cold]
    #[inline(never)]
    fn nothing_read<T>(&mut self, v: &Value, k: &PropKey) -> Res<T> {
        if matches!(k, PropKey::Sym(s) if *s == self.wk.iterator) {
            let m = alloc::format!("{} is not iterable (cannot read property Symbol(Symbol.iterator))", self.shown(v));
            return self.type_error(&m);
        }
        let key = self.key_text(k);
        let what = if matches!(v, Value::Null) { "null" } else { "undefined" };
        self.type_error(&alloc::format!("Cannot read properties of {what} (reading '{key}')"))
    }

    #[cold]
    #[inline(never)]
    fn not_iterable<T>(&mut self, v: &Value) -> Res<T> {
        let what = if matches!(v, Value::Obj(_)) { "object".into() } else { self.shown_with_kind(v) };
        self.type_error(&alloc::format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))"))
    }

    #[cold]
    #[inline(never)]
    fn not_deleted<T>(&mut self, o: &Value, k: &PropKey) -> Res<T> {
        let m = alloc::format!("Cannot delete property '{}' of {}", self.key_text(k), self.shown(o));
        self.type_error(&m)
    }

    #[cold]
    #[inline(never)]
    fn nothing_to_take<T>(&mut self) -> Res<T> {
        let what = if matches!(self.peek(0), Value::Null) { "null" } else { "undefined" };
        // (The first name that is taken out of it.)
        let name = self.frames.last().and_then(|f| {
            // (A written key is read as `o.name`, part 308: `GetProp` / `LocalProp`, a few ops further.)
            let ops = f.code.ops.get(f.pc..(f.pc + 6).min(f.code.ops.len()))?;
            ops.iter().find_map(|o| match o {
                Op::Const(c) | Op::GetProp(c) | Op::LocalProp { prop: c, .. } => f.code.consts.get(*c as usize).cloned(),
                _ => None,
            })
        });
        let m = match name {
            Some(Value::Str(n)) => alloc::format!("Cannot destructure property '{}' of '{what}' as it is {what}.", n.to_rust()),
            _ => alloc::format!("Cannot destructure '{what}' as it is {what}."),
        };
        self.type_error(&m)
    }

    #[cold]
    #[inline(never)]
    fn not_in<T>(&mut self, a: &Value, b: &Value) -> Res<T> {
        let k = self.to_property_key(a)?;
        let m = alloc::format!("Cannot use 'in' operator to search for '{}' in {}", self.key_text(&k), self.shown(b));
        self.type_error(&m)
    }

    #[cold]
    #[inline(never)]
    fn bad_parent<T>(&mut self, h: &Value) -> Res<T> {
        let m = alloc::format!("Class extends value {} is not a constructor or null", self.shown(h));
        self.type_error(&m)
    }

    #[cold]
    #[inline(never)]
    fn not_made<T>(&mut self, callee: &Value) -> Res<T> {
        let name = self.made_name().unwrap_or_else(|| self.shown_with_kind(callee));
        self.type_error(&alloc::format!("{name} is not a constructor"))
    }

    #[cold]
    #[inline(never)]
    fn not_called<T>(&mut self, callee: &Value) -> Res<T> {
        let name = self.callee_name().unwrap_or_else(|| self.shown_with_kind(callee));
        self.type_error(&alloc::format!("{name} is not a function"))
    }

    #[cold]
    #[inline(never)]
    fn not_defined<T>(&mut self, o: ObjId, k: &PropKey) -> Res<T> {
        let name = self.key_text(k);
        let m = if matches!(self.get_own_prop(o, k), Ok(Some(_))) { alloc::format!("Cannot redefine property: {name}") } else { alloc::format!("Cannot define property {name}, object is not extensible") };
        self.type_error(&m)
    }

    /// Why a property could not be written.
    #[cold]
    #[inline(never)]
    fn not_written<T>(&mut self, base: &Value, k: &PropKey) -> Res<T> {
        let key = self.key_text(k);
        let mut at = if let Value::Obj(o) = base { Some(*o) } else { None };
        let (first, mut found) = (at, None);
        for _ in 0..1000 {
            let Some(x) = at else { break };
            let own = match self.obj(x).bare {
                0 => self.obj(x).props.get(k).map(|p| matches!(p.slot, Slot::Accessor { .. })),
                _ => self.get_own_property(x, k).map(|d| d.is_accessor()),
            };
            if let Some(accessor) = own {
                found = Some(accessor);
                break;
            }
            // (The elements of a list are not among its properties.)
            if Some(x) == first && matches!(self.obj(x).kind, Kind::Array(..)) && matches!(self.get_own_prop(x, k), Ok(Some(_))) {
                found = Some(false);
                break;
            }
            at = self.obj(x).proto;
        }
        let what = match base {
            Value::Obj(o) if matches!(self.obj(*o).kind, Kind::Array(..)) => "[object Array]".into(),
            Value::Obj(_) => self.shown(base),
            _ => alloc::format!("{} '{}'", self.type_of(base), self.shown(base)),
        };
        let m = match found {
            Some(true) => alloc::format!("Cannot set property {key} of {what} which has only a getter"),
            Some(false) => alloc::format!("Cannot assign to read only property '{key}' of object '{what}'"),
            None if first.is_some() => alloc::format!("Cannot add property {key}, object is not extensible"),
            None => alloc::format!("Cannot create property '{key}' on {what}"),
        };
        self.type_error(&m)
    }

    /// A SyntaxError in the text `source` of the file `name`.
    pub fn syntax_error_at(&mut self, source: &str, name: &str, first_line: u32, msg: &str, pos: usize) -> Value {
        let e = self.make_error("SyntaxError", msg);
        let src = crate::lexer::Source::from(source);
        src.called(name);
        src.first_line.set(first_line);
        if let Value::Obj(o) = &e {
            if let Some(Object { kind: Kind::Error(t), .. }) = self.obj_mut(*o) {
                *t = Some([crate::object::Place { src: Rc::new(src), pos: pos as u32, name: JsStr::from_str("") }].into());
            }
        }
        e
    }

    /// The address of the script or module at work: what `eval` code and `import()` go by.
    pub fn running_name(&self) -> Rc<str> {
        match self.frames.iter().rev().find_map(|f| f.code.src.name.get()) {
            Some(n) => n.clone(),
            None => self.script_name.as_str().into(),
        }
    }

    /// The tag of the script at work (`Engine::set_script_tag`).
    pub fn running_tag(&self) -> u32 {
        if self.tagless {
            return 0;
        }
        self.frames.iter().rev().find(|f| f.code.src.name.get().is_some()).map_or(0, |f| f.code.src.tag.get())
    }

    /// `error.stack`: the usual text of browsers ("Name: message", then "    at function (address:line:column)").
    pub fn stack_text(&mut self, o: ObjId) -> Res<String> {
        let trace = match &self.obj(o).kind {
            Kind::Error(t) => t.clone(),
            _ => None,
        };
        let mut parts = Vec::new();
        for k in ["name", "message"] {
            // (Without running code of the page: only plain values count.)
            let mut at = Some(o);
            let mut text = String::new();
            while let Some(x) = at {
                if let Some(p) = self.obj(x).props.get(&PropKey::from_str(k)) {
                    if let Slot::Data(Value::Str(s)) = &p.slot {
                        text = s.to_rust();
                    }
                    break;
                }
                at = self.obj(x).proto;
            }
            parts.push(text);
        }
        let mut out = match (parts[0].as_str(), parts[1].as_str()) {
            (n, "") => String::from(n),
            ("", m) => String::from(m),
            (n, m) => alloc::format!("{n}: {m}"),
        };
        for p in trace.iter().flat_map(|t| t.iter()) {
            let (line, col) = p.src.line_col(p.pos);
            let file = p.src.shown_name().unwrap_or("");
            let name = p.name.to_rust();
            out.push_str(&if name.is_empty() { alloc::format!("\n    at {file}:{line}:{col}") } else { alloc::format!("\n    at {name} ({file}:{line}:{col})") });
        }
        Ok(out)
    }

    pub fn throw<T>(&mut self, kind: &str, msg: &str) -> Res<T> {
        Err(self.make_error(kind, msg))
    }

    pub fn type_error<T>(&mut self, msg: &str) -> Res<T> {
        self.throw("TypeError", msg)
    }

    /// A fatal stop (budget, depth, memory): unwinds everything without running handlers.
    pub fn fatal<T>(&mut self, e: JsError) -> Res<T> {
        if self.fatal.is_none() {
            self.fatal = Some(e);
        }
        Err(Value::Empty)
    }

    /// The step budget is used up. In a page (there is a prelude) the script is stopped by an error that its own handlers never
    /// see, while those of the prelude do: the browser's side of the call ends in order, with a tenth of the budget more. The
    /// second time in one task, and without a prelude, everything stops.
    #[cold]
    pub fn out_of_steps<T>(&mut self) -> Res<T> {
        if self.prelude.is_none() || self.stopping.is_some() || self.fatal.is_some() {
            return self.fatal(JsError::StepBudget);
        }
        self.steps = self.limits.max_steps - self.limits.max_steps / 10;
        let e = self.make_error("Error", "the script ran for too long");
        if let Value::Obj(o) = e {
            self.stopping = Some(o);
        }
        Err(e)
    }

    // ------------------------------------------------------------------ type conversion (7.1)

    pub fn to_primitive(&mut self, v: &Value, hint: &str) -> Res<Value> {
        let Value::Obj(o) = v else { return Ok(v.clone()) };
        let ex = self.get(*o, &PropKey::Sym(self.wk.to_primitive))?;
        if !ex.is_nullish() {
            if !self.is_callable(&ex) {
                return self.type_error("Symbol.toPrimitive is not a function");
            }
            let r = self.call(&ex, v.clone(), &[Value::str(hint)])?;
            if matches!(r, Value::Obj(_)) {
                return self.type_error("Cannot convert object to primitive value");
            }
            return Ok(r);
        }
        let order = if hint == "string" { ["toString", "valueOf"] } else { ["valueOf", "toString"] };
        for m in order {
            let f = self.get(*o, &PropKey::from_str(m))?;
            if self.is_callable(&f) {
                let r = self.call(&f, v.clone(), &[])?;
                if !matches!(r, Value::Obj(_)) {
                    return Ok(r);
                }
            }
        }
        self.type_error("Cannot convert object to primitive value")
    }

    pub fn to_number(&mut self, v: &Value) -> Res<f64> {
        Ok(match v {
            Value::Undefined | Value::Empty => f64::NAN,
            Value::Null => 0.0,
            Value::Bool(b) => *b as u8 as f64,
            Value::Num(n) => *n,
            Value::Str(s) => string_to_number(s.units()),
            Value::Sym(_) => return self.type_error("Cannot convert a Symbol value to a number"),
            Value::BigInt(_) => return self.type_error("Cannot convert a BigInt value to a number"),
            Value::Obj(_) => {
                let p = self.to_primitive(v, "number")?;
                return self.to_number(&p);
            }
        })
    }

    /// ToNumeric: a Number or a BigInt.
    pub fn to_numeric(&mut self, v: &Value) -> Res<Value> {
        let p = self.to_primitive(v, "number")?;
        if let Value::BigInt(_) = p {
            return Ok(p);
        }
        Ok(Value::Num(self.to_number(&p)?))
    }

    pub fn to_string(&mut self, v: &Value) -> Res<JsStr> {
        Ok(match v {
            Value::Undefined | Value::Empty => JsStr::from_str("undefined"),
            Value::Null => JsStr::from_str("null"),
            Value::Bool(b) => JsStr::from_str(if *b { "true" } else { "false" }),
            Value::Num(n) => JsStr::from_str(&number_to_string(*n)),
            Value::Str(s) => s.clone(),
            Value::Sym(_) => return self.type_error("Cannot convert a Symbol value to a string"),
            Value::BigInt(b) => JsStr::from_str(&b.to_string_radix(10)),
            Value::Obj(_) => {
                let p = self.to_primitive(v, "string")?;
                return self.to_string(&p);
            }
        })
    }

    pub fn to_object(&mut self, v: &Value) -> Res<ObjId> {
        let (proto, kind) = match v {
            Value::Obj(o) => return Ok(*o),
            Value::Undefined | Value::Null | Value::Empty => return self.type_error("Cannot convert undefined or null to object"),
            Value::Bool(b) => (self.intr.boolean_proto, Kind::Boolean(*b)),
            Value::Num(n) => (self.intr.number_proto, Kind::Number(*n)),
            Value::Str(s) => (self.intr.string_proto, Kind::String(s.clone())),
            Value::Sym(s) => (self.intr.symbol_proto, Kind::Symbol(*s)),
            Value::BigInt(_) => (self.intr.bigint_proto, Kind::BigInt(v.clone())),
        };
        let o = self.alloc(Object::new(proto, kind));
        if let Value::Str(s) = v {
            let len = s.len();
            if let Some(obj) = self.obj_mut(o) {
                obj.props.insert(PropKey::from_str("length"), Prop::data(Value::Num(len as f64), false, false, false));
            }
        }
        Ok(o)
    }

    pub fn to_property_key(&mut self, v: &Value) -> Res<PropKey> {
        match v {
            Value::Str(s) => Ok(PropKey::Str(s.clone())),
            Value::Sym(s) => Ok(PropKey::Sym(*s)),
            Value::Num(n) if *n >= 0.0 && *n < 4294967295.0 && n.fract() == 0.0 => Ok(PropKey::index(*n as u32)),
            _ => {
                let p = self.to_primitive(v, "string")?;
                if let Value::Sym(s) = p {
                    return Ok(PropKey::Sym(s));
                }
                Ok(PropKey::Str(self.to_string(&p)?))
            }
        }
    }

    pub fn to_length(&mut self, v: &Value) -> Res<f64> {
        let n = self.to_number(v)?;
        if n.is_nan() || n <= 0.0 {
            return Ok(0.0);
        }
        Ok(n.trunc().min(9007199254740991.0))
    }

    pub fn to_integer_or_infinity(&mut self, v: &Value) -> Res<f64> {
        let n = self.to_number(v)?;
        if n.is_nan() {
            return Ok(0.0);
        }
        Ok(n.trunc() + 0.0)
    }

    pub fn is_callable(&self, v: &Value) -> bool {
        match v {
            Value::Obj(o) => self.obj(*o).is_callable(),
            _ => false,
        }
    }

    pub fn is_constructor(&self, v: &Value) -> bool {
        match v {
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::Function(c) => c.ctor() != CtorKind::None,
                Kind::Native { ctor, .. } => *ctor,
                Kind::Bound { target, .. } => self.is_constructor(&Value::Obj(*target)),
                Kind::Proxy { ctor, .. } => *ctor,
                _ => false,
            },
            _ => false,
        }
    }

    /// IsArray (7.2.2): sees through proxies; TypeError on a revoked one.
    pub fn is_array(&mut self, v: &Value) -> Res<bool> {
        crate::proxy::is_array(self, v)
    }

    #[inline]
    pub fn undetectable(&self, o: ObjId) -> bool {
        !self.htmldda.is_empty() && self.htmldda.contains(&o)
    }

    /// ToBoolean, with the [[IsHTMLDDA]] object being falsy (B.3.6.1).
    pub fn to_boolean(&self, v: &Value) -> bool {
        match v {
            Value::Obj(o) if self.undetectable(*o) => false,
            _ => v.truthy(),
        }
    }

    pub fn type_of(&self, v: &Value) -> &'static str {
        TYPE_NAMES.get(self.type_index(v)).copied().unwrap_or("undefined")
    }

    /// The place of `typeof v` in `TYPE_NAMES`.
    pub fn type_index(&self, v: &Value) -> usize {
        match v {
            Value::Obj(o) if self.undetectable(*o) => 0,
            Value::Undefined | Value::Empty => 0,
            Value::Null => 1,
            Value::Bool(_) => 2,
            Value::Num(_) => 3,
            Value::Str(_) => 4,
            Value::Sym(_) => 5,
            Value::BigInt(_) => 6,
            Value::Obj(o) => {
                if self.obj(*o).is_callable() {
                    7
                } else {
                    1
                }
            }
        }
    }

    // ------------------------------------------------------------------ object internal methods (10.1)

    pub fn get_prototype_of(&self, o: ObjId) -> Option<ObjId> {
        self.obj(o).proto
    }

    /// [[GetPrototypeOf]], with proxies.
    pub fn get_proto(&mut self, o: ObjId) -> Res<Option<ObjId>> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::get_prototype_of(self, o);
        }
        Ok(self.obj(o).proto)
    }

    /// [[SetPrototypeOf]], with proxies.
    pub fn set_proto(&mut self, o: ObjId, p: Option<ObjId>) -> Res<bool> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::set_prototype_of(self, o, p);
        }
        if crate::module::is_namespace(self, o) {
            return Ok(p.is_none()); // SetImmutablePrototype
        }
        if Some(o) == self.intr.object_proto {
            return Ok(self.obj(o).proto == p); // %Object.prototype% is an immutable prototype exotic object
        }
        if self.obj(o).fixed != 0 && !self.prelude_works() {
            return Ok(self.obj(o).proto == p);
        }
        Ok(self.set_prototype_of(o, p))
    }

    /// [[IsExtensible]], with proxies.
    pub fn is_extensible(&mut self, o: ObjId) -> Res<bool> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::is_extensible(self, o);
        }
        Ok(self.obj(o).extensible)
    }

    /// [[PreventExtensions]], with proxies.
    pub fn prevent_ext(&mut self, o: ObjId) -> Res<bool> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::prevent_extensions(self, o);
        }
        if self.obj(o).fixed != 0 {
            return Ok(false);
        }
        Ok(self.prevent_extensions(o))
    }

    /// [[GetOwnProperty]], with proxies.
    pub fn get_own_prop(&mut self, o: ObjId, k: &PropKey) -> Res<Option<Desc>> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::get_own_property(self, o, k);
        }
        if crate::module::is_namespace(self, o) {
            return crate::module::ns_get_own(self, o, k);
        }
        self.lazy_proto(o, k);
        let own = self.get_own_property(o, k);
        if own.is_none() {
            if let Some(t) = self.tail_of(o) {
                if let Some(p) = self.obj(o).proto {
                    if self.has_property(p, k)? {
                        return Ok(None);
                    }
                }
                return crate::proxy::get_own_property(self, t, k);
            }
        }
        Ok(own)
    }

    /// Is the innermost function at work one of the host's prelude, not of a page?
    fn prelude_works(&self) -> bool {
        self.frames.last().is_none_or(|f| f.code.src.name.get().is_none())
    }

    /// OrdinarySetPrototypeOf (10.1.2.1); a proxy in the new chain ends the cycle check.
    pub fn set_prototype_of(&mut self, o: ObjId, p: Option<ObjId>) -> bool {
        if self.obj(o).proto == p {
            return true;
        }
        if !self.obj(o).extensible {
            return false;
        }
        let mut cur = p;
        while let Some(c) = cur {
            if c == o {
                return false;
            }
            if crate::proxy::is_proxy(self, c) {
                break;
            }
            cur = self.obj(c).proto;
        }
        if let Some(obj) = self.obj_mut(o) {
            obj.proto = p;
        }
        true
    }

    /// The environment slot a mapped arguments object aliases for key `k`.
    fn arg_mapping(&self, o: ObjId, k: &PropKey) -> Option<(EnvId, u32)> {
        if let Kind::MappedArguments { env, map } = &self.obj(o).kind {
            let i = k.array_index()? as usize;
            return map.get(i).copied().flatten().map(|s| (*env, s));
        }
        None
    }

    fn unmap_arg(&mut self, o: ObjId, k: &PropKey) {
        let Some(i) = k.array_index() else { return };
        if let Some(obj) = self.obj_mut(o) {
            if let Kind::MappedArguments { map, .. } = &mut obj.kind {
                if let Some(m) = map.get_mut(i as usize) {
                    *m = None;
                }
            }
        }
    }

    pub fn get_own_property(&self, o: ObjId, k: &PropKey) -> Option<Desc> {
        let obj = self.obj(o);
        if obj.bare != 0 {
            if let Some(d) = self.bare_own(obj, k) {
                return d;
            }
        }
        if let Kind::Array(e) = &obj.kind {
            if let Some(i) = k.array_index() {
                if let Some(v) = e.get(i as usize) {
                    if !matches!(v, Value::Empty) {
                        return Some(Desc::data(v.clone(), true, true, true));
                    }
                }
            }
        }
        if let Kind::TypedArray(v) = &obj.kind {
            if let Some(i) = crate::typed::canonical_numeric(k) {
                return crate::typed::ta_own_desc(self, v, i);
            }
        }
        if let Some(p) = obj.props.get(k) {
            let mut d = Desc::from_prop(p);
            if let Some((env, slot)) = self.arg_mapping(o, k) {
                d.value = Some(self.env(env).and_then(|e| e.slots.get(slot as usize).cloned()).unwrap_or(Value::Undefined));
            }
            return Some(d);
        }
        if let Kind::String(s) = &obj.kind {
            if let Some(i) = k.array_index() {
                if let Some(&u) = s.units().get(i as usize) {
                    return Some(Desc::data(Value::Str(self.unit_str(u)), false, true, false));
                }
            }
        }
        None
    }

    /// ValidateAndApplyPropertyDescriptor via OrdinaryDefineOwnProperty, with the Array exotic rules.
    pub fn define_own_property(&mut self, o: ObjId, k: PropKey, d: Desc) -> Res<bool> {
        // The kind is read once: an ordinary object goes straight to OrdinaryDefineOwnProperty (part 279).
        let ob = self.obj(o);
        if ob.fixed != 2
            && !matches!(
                ob.kind,
                Kind::Proxy { .. } | Kind::Namespace(_) | Kind::TypedArray(_) | Kind::MappedArguments { .. } | Kind::Array(_) | Kind::String(_)
            )
        {
            return Ok(self.ordinary_define(o, k, d));
        }
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::define_own_property(self, o, k, d);
        }
        self.lazy_proto(o, &k);
        self.unbare_for(o, &k);
        if crate::module::is_namespace(self, o) {
            return crate::module::ns_define(self, o, k, d);
        }
        if self.obj(o).fixed == 2 && k.array_index().is_some() && !self.prelude_works() {
            return Ok(false);
        }
        if let Some(v) = crate::typed::view_of(self, o) {
            if let Some(i) = crate::typed::canonical_numeric(&k) {
                return crate::typed::ta_define(self, &v, i, &d);
            }
        }
        if let Some((env, slot)) = self.arg_mapping(o, &k) {
            // Arguments exotic [[DefineOwnProperty]] (10.4.4.2).
            let mut nd = d.clone();
            if d.is_data() && d.value.is_none() && d.writable == Some(false) {
                nd.value = Some(self.env(env).and_then(|e| e.slots.get(slot as usize).cloned()).unwrap_or(Value::Undefined));
            }
            if !self.ordinary_define(o, k.clone(), nd) {
                return Ok(false);
            }
            if d.is_accessor() {
                self.unmap_arg(o, &k);
            } else {
                if let Some(v) = d.value.clone() {
                    if let Some(e) = self.env_mut(env) {
                        if let Some(s) = e.slots.get_mut(slot as usize) {
                            *s = v;
                        }
                    }
                }
                if d.writable == Some(false) {
                    self.unmap_arg(o, &k);
                }
            }
            return Ok(true);
        }
        if matches!(self.obj(o).kind, Kind::Array(_)) {
            if let PropKey::Str(s) = &k {
                if s.eq_str("length") {
                    return self.array_set_length(o, d);
                }
                if let Some(idx) = s.array_index() {
                    let len = self.array_len(o);
                    let len_writable = self.obj(o).props.get_at(0, &self.k_length).map(|p| p.writable).unwrap_or(true);
                    if idx as f64 >= len && !len_writable {
                        return Ok(false);
                    }
                    if !self.array_define_index(o, idx, k, d) {
                        return Ok(false);
                    }
                    if idx as f64 >= len {
                        let kl = self.k_length.clone();
                        if let Some(obj) = self.obj_mut(o) {
                            put_array_len(obj, &kl, idx as f64 + 1.0);
                        }
                    }
                    return Ok(true);
                }
            }
        }
        if let Kind::String(s) = &self.obj(o).kind {
            if let Some(i) = k.array_index() {
                if (i as usize) < s.len() {
                    let cur = self.get_own_property(o, &k);
                    return Ok(cur.is_some_and(|c| compatible_desc(&c, &d)));
                }
            }
        }
        Ok(self.ordinary_define(o, k, d))
    }

    /// [[DefineOwnProperty]] of an array element, keeping plain elements in the dense part.
    fn array_define_index(&mut self, o: ObjId, idx: u32, k: PropKey, d: Desc) -> bool {
        let i = idx as usize;
        let plain = !d.is_accessor() && d.writable != Some(false) && d.enumerable != Some(false) && d.configurable != Some(false);
        let extensible = self.obj(o).extensible;
        let in_dense = matches!(&self.obj(o).kind, Kind::Array(e) if e.get(i).is_some_and(|v| !matches!(v, Value::Empty)));
        if in_dense {
            if plain {
                if let Some(v) = d.value {
                    if let Some(Object { kind: Kind::Array(e), .. }) = self.obj_mut(o) {
                        e[i] = v;
                    }
                }
                return true;
            }
            // Leaves the dense part: becomes an ordinary property with the new attributes.
            let old = match self.obj_mut(o) {
                Some(Object { kind: Kind::Array(e), .. }) => core::mem::replace(&mut e[i], Value::Empty),
                _ => Value::Undefined,
            };
            if let Some(obj) = self.obj_mut(o) {
                obj.props.insert(k.clone(), Prop::data(old, true, true, true));
            }
            return self.ordinary_define(o, k, d);
        }
        let in_props = self.obj(o).props.get(&k).is_some();
        let new_plain = plain && d.writable == Some(true) && d.enumerable == Some(true) && d.configurable == Some(true);
        let dense_len = match &self.obj(o).kind {
            Kind::Array(e) => e.len(),
            _ => 0,
        };
        if !in_props && extensible && new_plain && i <= dense_len + 64 && i < (1 << 26) {
            let v = d.value.unwrap_or(Value::Undefined);
            if let Some(Object { kind: Kind::Array(e), .. }) = self.obj_mut(o) {
                if i >= e.len() {
                    e.resize(i + 1, Value::Empty);
                }
                e[i] = v;
            }
            return true;
        }
        self.ordinary_define(o, k, d)
    }

    /// `o[n]` without making the key string, when the answer is plain: a dense array element or a typed array
    /// element.
    fn fast_get_elem(&self, o: ObjId, n: f64) -> Option<Value> {
        match &self.obj(o).kind {
            Kind::Array(e) => {
                if n >= 0.0 && n < e.len() as f64 && n.fract() == 0.0 {
                    match &e[n as usize] {
                        Value::Empty => None,
                        v => Some(v.clone()),
                    }
                } else {
                    None
                }
            }
            Kind::TypedArray(v) => Some(crate::typed::ta_get(self, v, if n == 0.0 { 0.0 } else { n })),
            Kind::Proxy { .. } => self.quick_list_item(o, n),
            _ => None,
        }
    }

    /// The lists of the host's prelude (`vm::lists`): the array behind one of them, when it is up to date, and whether it has the numbers of
    /// the nodes instead of the nodes. Asking the proxy's traps for each `list[i]` of a loop costs ten times more.
    fn list_behind(&self, p: ObjId) -> Option<(ObjId, bool)> {
        let (clock, _) = self.lists?;
        let o = self.obj(p);
        let Kind::Proxy { target: Some(_), handler: Some(h), away: None, .. } = &o.kind else { return None };
        if self.obj(*h).fixed != 3 {
            return None;
        }
        let Some((BRAND, Slot::Data(Value::Obj(s)))) = o.private.first() else { return None };
        let state = &self.obj(*s).props;
        let [items, ids, compute, version, tree, attrs, ..] = &self.list_names;
        let read = |props: &crate::object::PropMap, k: &JsStr| match props.find_str(k) {
            Some(Prop { slot: Slot::Data(v), .. }) => Some(v.clone()),
            _ => None,
        };
        if matches!(read(state, compute), None | Some(Value::Undefined)) {
            let Some(Value::Obj(a)) = read(state, items) else { return None };
            return Some((a, false));
        }
        let now = &self.obj(clock).props;
        let Some(Value::Num(mut at)) = read(now, version) else { return None };
        if matches!(read(state, tree), Some(Value::Bool(true))) {
            let Some(Value::Num(n)) = read(now, attrs) else { return None };
            at -= n;
        }
        match (read(state, version), read(state, ids)) {
            (Some(Value::Num(seen)), Some(Value::Obj(a))) if seen == at => Some((a, true)),
            _ => None,
        }
    }

    /// `list[n]`; `None` = the traps have to say.
    pub fn quick_list_item(&self, p: ObjId, n: f64) -> Option<Value> {
        let (a, ids) = self.list_behind(p)?;
        let entry = |a: ObjId, n: f64| match &self.obj(a).kind {
            Kind::Array(e) if n >= 0.0 && n.fract() == 0.0 => e.get(n as usize).filter(|v| matches!(v, Value::Obj(_) | Value::Num(_))).cloned(),
            _ => None,
        };
        match entry(a, n)? {
            Value::Num(id) if ids => entry(self.lists?.1, id).filter(|v| matches!(v, Value::Obj(_))),
            v @ Value::Obj(_) if !ids => Some(v),
            _ => None,
        }
    }

    /// `list.length`, as long as no script has put another one in front of it.
    pub fn quick_list_length(&self, p: ObjId) -> Option<Value> {
        let (a, _) = self.list_behind(p)?;
        let Kind::Proxy { target: Some(t), .. } = &self.obj(p).kind else { return None };
        let PropKey::Str(k) = &self.k_length else { return None };
        let t = self.obj(*t);
        if t.props.find_str(k).is_some() || t.bare != 0 && matches!(t.kind, Kind::Array(_)) {
            return None;
        }
        match self.obj(t.proto?).props.find_str(k) {
            Some(Prop { slot: Slot::Accessor { get: Some(g), .. }, .. }) if self.obj(*g).fixed == 4 => {}
            _ => return None,
        }
        match &self.obj(a).kind {
            Kind::Array(e) => Some(Value::Num(e.len() as f64)),
            _ => None,
        }
    }

    /// `o[n] = v` without the key string: an existing dense element, an append to a plain array whose
    /// prototypes have no index properties, or a typed array element. False = take the general path.
    pub fn fast_set_elem(&mut self, o: ObjId, n: f64, v: &Value) -> Res<bool> {
        if let Kind::TypedArray(tv) = &self.obj(o).kind {
            let tv = *tv;
            if crate::typed::is_immutable(self, tv.buf) {
                return Ok(false);
            }
            crate::typed::ta_set(self, &tv, if n == 0.0 { 0.0 } else { n }, v)?;
            return Ok(true);
        }
        if !(n >= 0.0 && n < 4294967295.0 && n.fract() == 0.0) {
            return Ok(false);
        }
        let i = n as usize;
        // One look at the array for all that is needed of it (part 290); the same checks, in the same order.
        let ob = self.obj(o);
        let Kind::Array(e) = &ob.kind else { return Ok(false) };
        if e.get(i).is_some_and(|x| !matches!(x, Value::Empty)) {
            if let Some(Object { kind: Kind::Array(e), .. }) = self.obj_mut(o) {
                e[i] = v.clone();
            }
            return Ok(true);
        }
        if i != e.len() || !ob.extensible || i >= (1 << 26) {
            return Ok(false);
        }
        let (len, lw) = match ob.props.get_at(0, &self.k_length) {
            _ if ob.bare != 0 => (ob.alen as f64, true),
            Some(Prop { slot: Slot::Data(Value::Num(l)), writable, .. }) => (*l, *writable),
            Some(p) => (0.0, p.writable),
            None => (0.0, false),
        };
        let indexed = ob.props.index_count() > 0;
        if !lw || (i as f64) < len && indexed {
            return Ok(false);
        }
        // No prototype may have an index property (it could be a setter or read-only).
        let mut cur = ob.proto;
        while let Some(c) = cur {
            let co = self.obj(c);
            let plain = match &co.kind {
                Kind::Ordinary | Kind::Function(_) | Kind::Native { .. } => true,
                Kind::Array(e) => e.is_empty(),
                _ => false,
            };
            if !plain || co.props.index_count() > 0 {
                return Ok(false);
            }
            cur = co.proto;
        }
        if indexed && ob.props.get(&PropKey::index(i as u32)).is_some() {
            return Ok(false);
        }
        let Vm { objects, k_length, .. } = self;
        if let Some(Some(obj)) = objects.get_mut(o.0 as usize) {
            if let Kind::Array(e) = &mut obj.kind {
                // The first element of an array without room: room for 8 at once (part 323).
                if e.capacity() == 0 {
                    e.reserve_exact(8);
                }
                e.push(v.clone());
            }
            if (i as f64) >= len {
                put_array_len(obj, k_length, i as f64 + 1.0);
            }
        }
        Ok(true)
    }

    /// `o[n]`, for an index.
    pub fn elem(&mut self, o: ObjId, n: f64) -> Res<Value> {
        if let Some(v) = self.fast_get_elem(o, n) {
            return Ok(v);
        }
        let k = self.to_property_key(&Value::Num(n))?;
        self.get(o, &k)
    }

    /// HasProperty, then Get, for an index; None = there is no such property.
    pub fn elem_opt(&mut self, o: ObjId, n: f64) -> Res<Option<Value>> {
        if let Kind::Array(_) = self.obj(o).kind {
            if let Some(v) = self.fast_get_elem(o, n) {
                return Ok(Some(v));
            }
        }
        let k = self.to_property_key(&Value::Num(n))?;
        if !self.has_property(o, &k)? {
            return Ok(None);
        }
        self.get(o, &k).map(Some)
    }

    /// `o[n] = v` in strict mode, for an index.
    pub fn put_elem(&mut self, o: ObjId, n: f64, v: Value) -> Res<()> {
        if self.fast_set_elem(o, n, &v)? {
            return Ok(());
        }
        let k = self.to_property_key(&Value::Num(n))?;
        self.put(&Value::Obj(o), k, v, true)
    }

    /// Takes the last element of an array when it is a plain one; None = take the general path.
    pub fn fast_pop(&mut self, o: ObjId) -> Option<Value> {
        let len = self.array_len(o);
        let kl = self.k_length.clone();
        let obj = self.obj_mut(o)?;
        let Kind::Array(e) = &mut obj.kind else { return None };
        if e.len() as f64 != len || matches!(e.last(), None | Some(Value::Empty)) {
            return None;
        }
        if obj.bare != 0 {
            obj.alen -= 1;
        } else {
            let p = obj.props.get_at_mut(0, &kl)?;
            if !p.writable {
                return None;
            }
            p.slot = Slot::Data(Value::Num(len - 1.0));
        }
        let v = e.pop();
        // The dense part never ends with a hole.
        while matches!(e.last(), Some(Value::Empty)) {
            e.pop();
        }
        v
    }

    /// Moves every dense element of an array into its ordinary properties (before code that walks `props`).
    pub fn array_spill(&mut self, o: ObjId) {
        let elems = match self.obj_mut(o) {
            Some(Object { kind: Kind::Array(e), .. }) => core::mem::take(e),
            _ => return,
        };
        if let Some(obj) = self.obj_mut(o) {
            for (i, v) in elems.into_iter().enumerate() {
                if !matches!(v, Value::Empty) {
                    obj.props.insert(PropKey::index(i as u32), Prop::data(v, true, true, true));
                }
            }
        }
    }

    pub fn array_len(&self, o: ObjId) -> f64 {
        let ob = self.obj(o);
        // A bare array keeps it beside (part 318).
        if ob.bare != 0 && matches!(ob.kind, Kind::Array(_)) {
            return ob.alen as f64;
        }
        // `length` is the first key of a new array (part 280).
        match ob.props.get_at(0, &self.k_length) {
            Some(Prop { slot: Slot::Data(Value::Num(n)), .. }) => *n,
            _ => 0.0,
        }
    }

    fn array_set_length(&mut self, o: ObjId, d: Desc) -> Res<bool> {
        let Some(v) = d.value.clone() else {
            return Ok(self.ordinary_define(o, self.k_length.clone(), d));
        };
        // ArraySetLength converts twice: ToUint32, then ToNumber.
        let len32 = to_uint32(self.to_number(&v)?);
        let n = self.to_number(&v)?;
        if len32 as f64 != n {
            return self.throw("RangeError", "Invalid array length");
        }
        let old = self.array_len(o);
        if self.obj(o).bare != 0 && d.get.is_none() && d.set.is_none() && d.writable != Some(false) && d.enumerable != Some(true) && d.configurable != Some(true) {
            // A bare array (part 318) whose `length` keeps its kind: only the number changes, beside.
            return Ok(self.bare_set_length(o, len32, old));
        }
        let mut nd = d.clone();
        nd.value = Some(Value::Num(len32 as f64));
        if (len32 as f64) >= old {
            return Ok(self.ordinary_define(o, self.k_length.clone(), nd));
        }
        let writable = self.obj(o).props.get_at(0, &self.k_length).map(|p| p.writable).unwrap_or(true);
        if !writable {
            return Ok(false);
        }
        let new_writable = nd.writable != Some(false);
        nd.writable = Some(true);
        if !self.ordinary_define(o, self.k_length.clone(), nd) {
            return Ok(false);
        }
        // Delete indices >= new length, from the end (the dense ones are all configurable).
        let stop = self.obj_mut(o).and_then(|obj| cut_elements(obj, len32));
        if let Some(obj) = self.obj_mut(o) {
            if let Some(p) = obj.props.get_mut(&PropKey::from_str("length")) {
                if let Some(i) = stop {
                    p.slot = Slot::Data(Value::Num(i as f64 + 1.0));
                }
                if !new_writable {
                    p.writable = false;
                }
            }
        }
        if stop.is_some() {
            return Ok(false);
        }
        Ok(true)
    }

    /// ArraySetLength (10.4.2.4) steps 11–19 for a bare array (part 318), whose `length` stays writable: the elements
    /// at `len` and above go, from the end; one that cannot go stops it there (false).
    fn bare_set_length(&mut self, o: ObjId, len: u32, old: f64) -> bool {
        let Some(obj) = self.obj_mut(o) else { return false };
        if len as f64 >= old {
            obj.alen = len;
            return true;
        }
        if let Some(i) = cut_elements(obj, len) {
            obj.alen = i + 1;
            return false;
        }
        obj.alen = len;
        true
    }

    /// OrdinaryDefineOwnProperty (10.1.6.1 / 10.1.6.3).
    pub fn ordinary_define(&mut self, o: ObjId, k: PropKey, d: Desc) -> bool {
        let ob = self.obj(o);
        if ob.bare != 0 || matches!(ob.kind, Kind::Function(_)) {
            self.lazy_proto(o, &k);
            self.unbare_for(o, &k);
        }
        let extensible = self.obj(o).extensible;
        // One search for the key: a new key goes in directly, a found one is changed in its place (part 278).
        let place = self.obj(o).props.find(&k);
        let current = place.and_then(|i| self.obj(o).props.prop_at(i)).cloned();
        let (Some(i), Some(cur)) = (place, current) else {
            if !extensible {
                return false;
            }
            let p = if d.is_accessor() {
                Prop {
                    slot: Slot::Accessor { get: d.get.flatten(), set: d.set.flatten() },
                    writable: false,
                    enumerable: d.enumerable.unwrap_or(false),
                    configurable: d.configurable.unwrap_or(false),
                }
            } else {
                Prop {
                    slot: Slot::Data(d.value.clone().unwrap_or(Value::Undefined)),
                    writable: d.writable.unwrap_or(false),
                    enumerable: d.enumerable.unwrap_or(false),
                    configurable: d.configurable.unwrap_or(false),
                }
            };
            if let Some(obj) = self.obj_mut(o) {
                obj.props.insert_new(k, p);
            }
            return true;
        };
        let cd = Desc::from_prop(&cur);
        if !compatible_desc(&cd, &d) {
            return false;
        }
        let mut p = cur;
        if d.is_accessor() && matches!(p.slot, Slot::Data(_)) {
            p.slot = Slot::Accessor { get: None, set: None };
            p.writable = false;
        } else if d.is_data() && matches!(p.slot, Slot::Accessor { .. }) {
            p.slot = Slot::Data(Value::Undefined);
            p.writable = false;
        }
        if let Some(v) = d.value {
            p.slot = Slot::Data(v);
        }
        if let Some(w) = d.writable {
            p.writable = w;
        }
        if let Slot::Accessor { get, set } = &mut p.slot {
            if let Some(g) = d.get {
                *get = g;
            }
            if let Some(s) = d.set {
                *set = s;
            }
        }
        if let Some(e) = d.enumerable {
            p.enumerable = e;
        }
        if let Some(c) = d.configurable {
            p.configurable = c;
        }
        if let Some(slot) = self.obj_mut(o).and_then(|obj| obj.props.prop_at_mut(i)) {
            *slot = p;
        }
        true
    }

    pub fn define_or_throw(&mut self, o: ObjId, k: PropKey, d: Desc) -> Res<()> {
        if !self.define_own_property(o, k.clone(), d)? {
            return self.not_defined(o, &k);
        }
        Ok(())
    }

    /// CreateDataProperty.
    pub fn create_data(&mut self, o: ObjId, k: PropKey, v: Value) -> Res<bool> {
        self.define_own_property(o, k, Desc::data(v, true, true, true))
    }

    pub fn has_property(&mut self, o: ObjId, k: &PropKey) -> Res<bool> {
        let mut cur = Some(o);
        while let Some(c) = cur {
            if crate::proxy::is_proxy(self, c) {
                return crate::proxy::has(self, c, k);
            }
            if crate::module::is_namespace(self, c) {
                return crate::module::ns_has(self, c, k);
            }
            if let Kind::Host(id) = self.obj(c).kind {
                if self.host_get(id, k).is_some() {
                    return Ok(true);
                }
            }
            if let Some(v) = crate::typed::view_of(self, c) {
                if let Some(i) = crate::typed::canonical_numeric(k) {
                    return Ok(crate::typed::valid_index(self, &v, i));
                }
            }
            if self.get_own_property(c, k).is_some() {
                return Ok(true);
            }
            cur = self.obj(c).proto;
        }
        match self.tail_of(o) {
            Some(t) => crate::proxy::has(self, t, k),
            None => Ok(false),
        }
    }

    /// What is asked, after the whole prototype chain of `o`, for a property that is nowhere in it (`tail` of the prelude).
    fn tail_of(&self, o: ObjId) -> Option<ObjId> {
        self.obj(o).private.iter().find_map(|(n, slot)| match slot {
            Slot::Data(Value::Obj(t)) if *n == TAIL && crate::proxy::is_proxy(self, *t) => Some(*t),
            _ => None,
        })
    }

    pub fn get(&mut self, o: ObjId, k: &PropKey) -> Res<Value> {
        self.get_with_receiver(o, k, Value::Obj(o))
    }

    pub fn get_with_receiver(&mut self, o: ObjId, k: &PropKey, receiver: Value) -> Res<Value> {
        match k {
            PropKey::Str(name) => {
                if let Some(v) = named_get(&self.objects, o, name, None).cloned() {
                    return Ok(v);
                }
            }
            PropKey::Sym(_) => {
                if let Some(v) = symbol_get(&self.objects, o, k) {
                    return Ok(v);
                }
            }
        }
        let mut cur = Some(o);
        let mut n = 0;
        while let Some(c) = cur {
            n += 1;
            if n > 100_000 {
                return self.throw("RangeError", "prototype chain too long");
            }
            if crate::proxy::is_proxy(self, c) {
                return crate::proxy::get(self, c, k, receiver);
            }
            if crate::module::is_namespace(self, c) {
                return crate::module::ns_get(self, c, k);
            }
            if let Kind::Host(id) = self.obj(c).kind {
                if let Some(v) = self.host_get(id, k) {
                    return Ok(v);
                }
            }
            if let Some(v) = crate::typed::view_of(self, c) {
                if let Some(i) = crate::typed::canonical_numeric(k) {
                    return Ok(crate::typed::ta_get(self, &v, i));
                }
            }
            self.lazy_proto(c, k);
            if let Some(d) = self.get_own_property(c, k) {
                if let Some(v) = d.value {
                    return Ok(v);
                }
                return match d.get.flatten() {
                    Some(g) => self.call(&Value::Obj(g), receiver, &[]),
                    None => Ok(Value::Undefined),
                };
            }
            cur = self.obj(c).proto;
        }
        match self.tail_of(o) {
            Some(t) => crate::proxy::get(self, t, k, receiver),
            None => Ok(Value::Undefined),
        }
    }

    /// GetV: property of any value (primitives use their prototype).
    pub fn get_v(&mut self, v: &Value, k: &PropKey) -> Res<Value> {
        match v {
            Value::Obj(o) => self.get(*o, k),
            Value::Str(s) => {
                if let PropKey::Str(ks) = k {
                    if ks.eq_str("length") {
                        return Ok(Value::Num(s.len() as f64));
                    }
                    if let Some(i) = ks.array_index() {
                        if let Some(&u) = s.units().get(i as usize) {
                            return Ok(Value::Str(self.unit_str(u)));
                        }
                    }
                }
                let p = self.intr.string_proto;
                match p {
                    Some(p) => self.get_with_receiver(p, k, v.clone()),
                    None => Ok(Value::Undefined),
                }
            }
            Value::Undefined | Value::Null | Value::Empty => {
                self.nothing_read(v, k)
            }
            _ => {
                let proto = match v {
                    Value::Num(_) => self.intr.number_proto,
                    Value::Bool(_) => self.intr.boolean_proto,
                    Value::Sym(_) => self.intr.symbol_proto,
                    Value::BigInt(_) => self.intr.bigint_proto,
                    _ => None,
                };
                match proto {
                    Some(p) => self.get_with_receiver(p, k, v.clone()),
                    None => Ok(Value::Undefined),
                }
            }
        }
    }

    /// OrdinarySet (10.1.9.2); host objects may take the write first.
    pub fn set(&mut self, o: ObjId, k: PropKey, v: Value, receiver: Value) -> Res<bool> {
        if let (PropKey::Str(name), Value::Obj(r)) = (&k, &receiver) {
            if *r == o && named_set(&mut self.objects, o, name, &v, None) {
                return Ok(true);
            }
        }
        if let Kind::Host(id) = self.obj(o).kind {
            if let PropKey::Str(name) = &k {
                let hv = self.to_host_value(&v);
                if self.host.host_set(id, &name.to_rust(), hv) {
                    return Ok(true);
                }
            }
        }
        let mut cur = Some(o);
        let mut own_desc = None;
        while let Some(c) = cur {
            if crate::proxy::is_proxy(self, c) {
                return crate::proxy::set(self, c, k, v, receiver);
            }
            if crate::module::is_namespace(self, c) {
                return Ok(false);
            }
            if let Some(tv) = crate::typed::view_of(self, c) {
                if let Some(i) = crate::typed::canonical_numeric(&k) {
                    // TypedArray [[Set]] (10.4.5.6).
                    if crate::typed::is_immutable(self, tv.buf) {
                        return Ok(false);
                    }
                    if matches!(&receiver, Value::Obj(r) if *r == c) {
                        crate::typed::ta_set(self, &tv, i, &v)?;
                        return Ok(true);
                    }
                    if !crate::typed::valid_index(self, &tv, i) {
                        return Ok(true);
                    }
                }
            }
            self.lazy_proto(c, &k);
            if let Some(d) = self.get_own_property(c, &k) {
                own_desc = Some(d);
                break;
            }
            cur = self.obj(c).proto;
        }
        let d = own_desc.unwrap_or_else(|| Desc::data(Value::Undefined, true, true, true));
        if d.is_data() || !d.is_accessor() {
            if d.writable == Some(false) {
                return Ok(false);
            }
            let Value::Obj(r) = receiver else { return Ok(false) };
            if let Some(ed) = self.get_own_prop(r, &k)? {
                if ed.is_accessor() || ed.writable == Some(false) {
                    return Ok(false);
                }
                return self.define_own_property(r, k, Desc { value: Some(v), ..Desc::default() });
            }
            return self.create_data(r, k, v);
        }
        match d.set.flatten() {
            Some(s) => {
                self.call(&Value::Obj(s), receiver, &[v])?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// PutValue for property references: `base[k] = v`.
    pub fn put(&mut self, base: &Value, k: PropKey, v: Value, strict: bool) -> Res<()> {
        let ok = match base {
            Value::Obj(o) => self.set(*o, k.clone(), v, base.clone())?,
            Value::Undefined | Value::Null | Value::Empty => return self.no_base(base, &k.to_value(), true),
            _ => {
                let proto = self.to_object(base)?;
                self.set(proto, k.clone(), v, base.clone())?
            }
        };
        if !ok && strict {
            return self.not_written(base, &k);
        }
        Ok(())
    }

    pub fn delete(&mut self, o: ObjId, k: &PropKey) -> Res<bool> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::delete(self, o, k);
        }
        if crate::module::is_namespace(self, o) {
            return crate::module::ns_delete(self, o, k);
        }
        if self.obj(o).fixed == 2 && k.array_index().is_some() && !self.prelude_works() {
            return Ok(self.get_own_property(o, k).is_none());
        }
        if let Some(i) = k.array_index() {
            if let Some(Object { kind: Kind::Array(e), .. }) = self.obj_mut(o) {
                if let Some(v) = e.get_mut(i as usize) {
                    if !matches!(v, Value::Empty) {
                        *v = Value::Empty;
                        while matches!(e.last(), Some(Value::Empty)) {
                            e.pop();
                        }
                        return Ok(true);
                    }
                }
            }
        }
        if let Some(v) = crate::typed::view_of(self, o) {
            if let Some(i) = crate::typed::canonical_numeric(k) {
                return Ok(!crate::typed::valid_index(self, &v, i));
            }
        }
        self.lazy_proto(o, k);
        self.unbare_for(o, k);
        match self.get_own_property(o, k) {
            None => Ok(true),
            Some(d) => {
                if d.configurable == Some(true) {
                    if let Some(obj) = self.obj_mut(o) {
                        obj.props.remove(k);
                    }
                    self.unmap_arg(o, k);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    }

    pub fn own_keys(&mut self, o: ObjId) -> Res<Vec<PropKey>> {
        if crate::proxy::is_proxy(self, o) {
            return crate::proxy::own_keys(self, o);
        }
        if crate::module::is_namespace(self, o) {
            return crate::module::ns_own_keys(self, o);
        }
        if self.obj(o).bare != 0 {
            self.unbare(o);
        }
        let obj = self.obj(o);
        let mut keys = obj.props.keys();
        if let Kind::TypedArray(v) = &obj.kind {
            let mut idx = crate::typed::ta_index_keys(self, v);
            idx.extend(keys);
            return Ok(idx);
        }
        if let Kind::Array(e) = &obj.kind {
            if e.iter().any(|v| !matches!(v, Value::Empty)) {
                let mut idx: Vec<(u32, PropKey)> = e.iter().enumerate().filter(|(_, v)| !matches!(v, Value::Empty)).map(|(i, _)| (i as u32, PropKey::index(i as u32))).collect();
                let mut rest = Vec::new();
                for k in keys {
                    match k.array_index() {
                        Some(i) => idx.push((i, k)),
                        None => rest.push(k),
                    }
                }
                idx.sort_by_key(|(i, _)| *i);
                let mut out: Vec<PropKey> = idx.into_iter().map(|(_, k)| k).collect();
                out.extend(rest);
                return Ok(out);
            }
        }
        if let Kind::String(s) = &obj.kind {
            let mut idx: Vec<PropKey> = (0..s.len() as u32).map(PropKey::index).collect();
            keys.retain(|k| k.array_index().is_none_or(|i| i as usize >= s.len()));
            idx.extend(keys);
            keys = idx;
        }
        if let Some(t) = self.tail_of(o) {
            let more = crate::proxy::own_keys(self, t)?;
            let own = keys.len();
            for k in more {
                let hidden = match self.obj(o).proto {
                    Some(p) => self.has_property(p, &k)?,
                    None => false,
                };
                if !hidden && !keys[..own].contains(&k) {
                    keys.push(k);
                }
            }
        }
        Ok(keys)
    }

    pub fn prevent_extensions(&mut self, o: ObjId) -> bool {
        if let Some(v) = crate::typed::view_of(self, o) {
            if !crate::typed::ta_fixed_length(self, &v) {
                return false;
            }
        }
        if let Some(obj) = self.obj_mut(o) {
            obj.extensible = false;
        }
        true
    }

    // ------------------------------------------------------------------ host objects (N3b: the DOM)

    fn host_get(&mut self, id: u64, k: &PropKey) -> Option<Value> {
        let PropKey::Str(name) = k else { return None };
        let hv = self.host.host_get(id, &name.to_rust())?;
        Some(self.from_host_value(hv))
    }

    /// The next job to run, after looking at the asynchronous waits.
    pub fn next_job(&mut self) -> Option<crate::promise::Job> {
        crate::typed::poll_waits(self);
        self.kept.clear();
        self.jobs.pop_front()
    }

    /// The JavaScript object standing for host object `id` (the same object every time).
    pub fn host_object(&mut self, id: u64, function: bool) -> ObjId {
        if let Some(o) = self.host_objects.get(&(id, function)) {
            return *o;
        }
        let o = if function {
            let f = self.make_native("", 0, host_function_call, false);
            if let Some(obj) = self.obj_mut(f) {
                if let Kind::Native { data, .. } = &mut obj.kind {
                    *data = Value::Num(id as f64);
                }
            }
            f
        } else {
            let p = self.intr.object_proto;
            self.alloc(Object::new(p, Kind::Host(id)))
        };
        self.host_objects.insert((id, function), o);
        o
    }

    pub fn from_host_value(&mut self, v: crate::HostValue) -> Value {
        use crate::HostValue as H;
        match v {
            H::Undefined => Value::Undefined,
            H::Null => Value::Null,
            H::Bool(b) => Value::Bool(b),
            H::Number(n) => Value::Num(n),
            H::String(s) => Value::str(&s),
            H::Object(id) => Value::Obj(self.host_object(id, false)),
            H::Function(id) => Value::Obj(self.host_object(id, true)),
            H::Shared(m) => Value::Obj(crate::typed::shared_object(self, m)),
            H::Bytes(b) => Value::Obj(crate::typed::bytes_object(self, b)),
            H::List(items) => {
                let vals: Vec<Value> = items.into_iter().map(|v| self.from_host_value(v)).collect();
                Value::Obj(self.new_array(vals))
            }
            H::JsObject(o) => {
                if self.objects.get(o as usize).is_some_and(|x| x.is_some()) { Value::Obj(ObjId(o)) } else { Value::Undefined }
            }
        }
    }

    pub fn to_host_value(&mut self, v: &Value) -> crate::HostValue {
        use crate::HostValue as H;
        match v {
            Value::Undefined | Value::Empty | Value::Sym(_) => H::Undefined,
            Value::Null => H::Null,
            Value::Bool(b) => H::Bool(*b),
            Value::Num(n) => H::Number(*n),
            Value::Str(s) => H::String(s.to_rust()),
            Value::BigInt(b) => H::Number(b.to_f64()),
            Value::Obj(o) => match self.obj(*o).kind {
                Kind::Host(id) => H::Object(id),
                Kind::ArrayBuffer(ref b) if b.shared() => b.mem.clone().map_or(H::Undefined, H::Shared),
                Kind::ArrayBuffer(ref b) => H::Bytes(b.data.clone()),
                _ => H::JsObject(o.0),
            },
        }
    }

    // ------------------------------------------------------------------ functions

    pub fn make_native(&mut self, name: &str, length: u32, f: NativeFn, ctor: bool) -> ObjId {
        let name = self.atoms.get(name);
        self.make_native_named(name, length, f, ctor)
    }

    /// The text of the name `s`, written in the engine's code: found by its address first (part 305).
    pub fn static_atom(&mut self, s: &'static str) -> JsStr {
        const SLOTS: usize = 4096;
        let at = (s.as_ptr() as usize, s.len());
        let i = (at.0 >> 3 ^ at.0 >> 12 ^ at.1.wrapping_mul(0x9E37)) & (SLOTS - 1);
        if let Some(Some((a, j))) = self.static_atoms.get(i) {
            if *a == at {
                return j.clone();
            }
        }
        let j = self.atoms.get(s);
        if self.static_atoms.is_empty() {
            self.static_atoms.resize(SLOTS, None);
        }
        if let Some(slot) = self.static_atoms.get_mut(i) {
            *slot = Some((at, j.clone()));
        }
        j
    }

    /// `make_native` with its name already made.
    pub fn make_native_named(&mut self, name: JsStr, length: u32, f: NativeFn, ctor: bool) -> ObjId {
        let p = self.intr.function_proto;
        // (Its `length` and `name` wait in the function itself until `unbare` puts them in `props`, part 315.)
        let mut obj = Object::new(p, Kind::Native { f, ctor, data: Value::Undefined, name: Some(name), length });
        obj.bare = crate::object::BARE;
        self.alloc(obj)
    }

    /// The fixed text `s`, made once per machine.
    #[inline]
    pub fn atom(&mut self, s: &str) -> JsStr {
        self.atoms.get(s)
    }

    /// The property key of the fixed text `s`, made once per machine.
    #[inline]
    pub fn atom_key(&mut self, s: &str) -> PropKey {
        PropKey::Str(self.atoms.get(s))
    }

    pub fn make_closure(&mut self, t: &Rc<FuncTemplate>, env: EnvId) -> ObjId {
        let p = if t.is_generator && t.is_async {
            self.intr.async_generator_function_proto
        } else if t.is_generator {
            self.intr.generator_function_proto
        } else if t.is_async {
            self.intr.async_function_proto
        } else {
            self.intr.function_proto
        };
        let ctor = t.ctor;
        let sloppy = !t.strict && t.kind == crate::ast::FnKind::Normal && !t.is_generator && !t.is_async && !t.is_arrow;
        let o = self.alloc(Object::new(p, Kind::Function(Closure::new(t.clone(), env))));
        // Its own `length`, `name` (and, for a sloppy plain function, `arguments` / `caller` set to null, an
        // extension 17.1 allows, so reading them never reaches the throwing accessors of %Function.prototype%;
        // for a plain function or a generator, `prototype`) are put in `props` only when needed (`unbare`).
        let bits = crate::object::BARE | if sloppy { crate::object::BARE_SLOPPY } else { 0 } | if t.is_generator || ctor != CtorKind::None { crate::object::BARE_PROTO } else { 0 };
        if let Some(obj) = self.obj_mut(o) {
            obj.bare = bits;
        }
        o
    }

    /// Puts in front of the own properties of the closure `f` those of its making (`make_closure`), in their order:
    /// `length`, `name`, then `arguments` / `caller` (sloppy plain functions), then `prototype` (not made yet:
    /// `Value::Empty`, see `fill_proto`).
    #[cold]
    #[inline(never)]
    pub fn unbare(&mut self, f: ObjId) {
        let (kl, kn, kp) = (self.k_length.clone(), self.keys.name.clone(), self.keys.prototype.clone());
        let (ka, kc) = (self.keys.arguments.clone(), self.keys.caller.clone());
        let Some(obj) = self.obj_mut(f) else { return };
        if let Kind::Array(_) = &obj.kind {
            // A new array (part 318): `length`, in front.
            if obj.bare == 0 {
                return;
            }
            obj.bare = 0;
            let rest = core::mem::take(&mut obj.props);
            let m = &mut obj.props;
            m.reserve(1 + rest.places());
            m.insert_new(kl, Prop::data(Value::Num(obj.alen as f64), true, false, false));
            for (k, p) in rest.pairs() {
                m.insert(k.clone(), p.clone());
            }
            return;
        }
        if let Kind::Native { name, length, .. } = &mut obj.kind {
            // A function of the engine (part 315): `length`, `name`, in front.
            let (Some(name), length) = (name.take(), *length) else {
                obj.bare = 0;
                return;
            };
            obj.bare = 0;
            let rest = core::mem::take(&mut obj.props);
            let m = &mut obj.props;
            m.reserve(2 + rest.places());
            m.insert_new(kl, Prop::data(Value::Num(length as f64), false, false, true));
            m.insert_new(kn, Prop::data(Value::Str(name), false, false, true));
            for (k, p) in rest.pairs() {
                m.insert(k.clone(), p.clone());
            }
            return;
        }
        let bits = obj.bare;
        let Kind::Function(c) = &mut obj.kind else { return };
        if bits == 0 {
            return;
        }
        let (length, name) = (c.template.length, c.name.take().unwrap_or_else(|| c.template.name.clone()));
        obj.bare = 0;
        let rest = core::mem::take(&mut obj.props);
        let m = &mut obj.props;
        m.reserve(2 + 2 * (bits & crate::object::BARE_SLOPPY != 0) as usize + (bits & crate::object::BARE_PROTO != 0) as usize + rest.places());
        m.insert_new(kl, Prop::data(Value::Num(length as f64), false, false, true));
        m.insert_new(kn, Prop::data(Value::Str(name), false, false, true));
        if bits & crate::object::BARE_SLOPPY != 0 {
            m.insert_new(ka, Prop::data(Value::Null, false, false, false));
            m.insert_new(kc, Prop::data(Value::Undefined, false, false, false));
        }
        if bits & crate::object::BARE_PROTO != 0 {
            m.insert_new(kp, Prop::data(Value::Empty, true, false, false));
        }
        for (k, p) in rest.pairs() {
            m.insert(k.clone(), p.clone());
        }
    }

    /// The own property `k` of the bare closure `obj` (`Object::bare`) when `k` names one of those of a closure's
    /// making (`Some`: what `unbare` would put, or nothing); `None` = look in `props`.
    #[inline(never)]
    fn bare_own(&self, obj: &Object, k: &PropKey) -> Option<Option<Desc>> {
        let PropKey::Str(s) = k else { return None };
        if let Kind::Array(_) = &obj.kind {
            // A new array's `length` (part 318); any other key is in `props`.
            return (crate::object::born_key(s) == 1).then(|| Some(Desc::data(Value::Num(obj.alen as f64), true, false, false)));
        }
        if let Kind::Native { name, length, .. } = &obj.kind {
            let name = name.as_ref()?;
            return match crate::object::born_key(s) {
                1 => Some(Some(Desc::data(Value::Num(*length as f64), false, false, true))),
                2 => Some(Some(Desc::data(Value::Str(name.clone()), false, false, true))),
                _ => None,
            };
        }
        let Kind::Function(c) = &obj.kind else { return None };
        let bits = obj.bare;
        Some(match crate::object::born_key(s) {
            0 => return None,
            1 => Some(Desc::data(Value::Num(c.template.length as f64), false, false, true)),
            2 => Some(Desc::data(Value::Str(c.name.clone().unwrap_or_else(|| c.template.name.clone())), false, false, true)),
            3 if bits & crate::object::BARE_SLOPPY != 0 => Some(Desc::data(Value::Null, false, false, false)),
            4 if bits & crate::object::BARE_SLOPPY != 0 => Some(Desc::data(Value::Undefined, false, false, false)),
            5 if bits & crate::object::BARE_PROTO != 0 => Some(Desc::data(Value::Empty, true, false, false)),
            _ => None,
        })
    }

    /// Before the own property `k` of `o` is changed or removed: one of a bare closure's making is put in first.
    #[inline]
    pub fn unbare_for(&mut self, o: ObjId, k: &PropKey) {
        if self.obj(o).bare != 0 && matches!(k, PropKey::Str(s) if crate::object::born_key(s) != 0) {
            self.unbare(o);
        }
    }

    /// Makes the `prototype` object of `f` if its place still holds `Value::Empty` (a plain function's or a
    /// generator's, not yet looked at), in `f`'s realm: what MakeConstructor (10.2.5) and step 2 of 15.5.4 / 15.6.4 make at once.
    #[cold]
    #[inline(never)]
    fn fill_proto(&mut self, f: ObjId) {
        let kp = self.keys.prototype.clone();
        let obj = self.obj(f);
        let Kind::Function(c) = &obj.kind else { return };
        if !matches!(obj.props.get(&kp), Some(Prop { slot: Slot::Data(Value::Empty), .. })) {
            return;
        }
        let (generator, asynchronous) = (c.template.is_generator, c.template.is_async);
        let saved = self.cur_realm;
        let r = self.fn_realm(f);
        self.switch_realm(r);
        let proto = if generator {
            let gp = if asynchronous { self.intr.async_generator_proto } else { self.intr.generator_proto };
            self.new_object(gp)
        } else {
            let p = self.plain_object();
            let kc = self.keys.constructor.clone();
            if let Some(po) = self.obj_mut(p) {
                po.props.insert_new(kc, Prop::data(Value::Obj(f), true, false, true));
            }
            p
        };
        self.switch_realm(saved);
        if let Some(Prop { slot: Slot::Data(v @ Value::Empty), .. }) = self.obj_mut(f).and_then(|o| o.props.get_mut(&kp)) {
            *v = Value::Obj(proto);
        }
    }

    /// Before the own property `k` of `o` is read: a `prototype` not made yet is made now.
    #[inline]
    pub fn lazy_proto(&mut self, o: ObjId, k: &PropKey) {
        if matches!(self.obj(o).kind, Kind::Function(_)) && *k == self.keys.prototype {
            if self.obj(o).bare != 0 {
                self.unbare(o);
            }
            self.fill_proto(o);
        }
    }

    /// The TypeError of calling a class constructor, made in the constructor's realm (10.2.1 step 2).
    fn class_call_error(&mut self, f: ObjId) -> Value {
        let saved = self.cur_realm;
        let r = self.fn_realm(f);
        self.switch_realm(r);
        let name = match &self.obj(f).kind {
            Kind::Function(c) => c.template.name.to_rust(),
            _ => String::new(),
        };
        let m = alloc::format!("Class constructor {name} cannot be invoked without 'new'");
        let e = self.make_error("TypeError", &m);
        self.switch_realm(saved);
        e
    }

    /// Call(F, thisValue, args).
    pub fn call(&mut self, f: &Value, this: Value, args: &[Value]) -> Res<Value> {
        let Value::Obj(fo) = f else { return self.not_a_function(f) };
        let fo = *fo;
        enum K {
            Closure,
            Native(NativeFn),
            Bound(ObjId, Value, Vec<Value>),
            Proxy,
            Wrapped,
            No,
        }
        let k = match &self.obj(fo).kind {
            Kind::Function(_) => K::Closure,
            Kind::Native { f, .. } => K::Native(*f),
            Kind::Bound { target, this, args } => K::Bound(*target, this.clone(), bound_args(args).to_vec()),
            Kind::Proxy { call: true, .. } => K::Proxy,
            Kind::Wrapped { .. } => K::Wrapped,
            _ => K::No,
        };
        match k {
            K::Native(nf) => {
                if self.native_depth > 400 || self.frames.len() as u32 >= self.limits.max_call_depth {
                    return self.throw("RangeError", "Maximum call stack size exceeded");
                }
                self.native_depth += 1;
                let saved = self.current_native.replace(fo);
                let realm = self.cur_realm;
                let fr = if homeless(nf) { realm } else { self.fn_realm(fo) };
                self.switch_realm(fr);
                let r = nf(self, this, args, None);
                self.switch_realm(realm);
                self.current_native = saved;
                self.native_depth -= 1;
                r
            }
            K::Bound(t, bthis, mut bargs) => {
                bargs.extend_from_slice(args);
                self.call(&Value::Obj(t), bthis, &bargs)
            }
            K::Closure => {
                if let Kind::Function(c) = &self.obj(fo).kind {
                    if c.is_class_ctor() {
                        return Err(self.class_call_error(fo));
                    }
                }
                if self.native_depth > 400 {
                    return self.throw("RangeError", "Maximum call stack size exceeded");
                }
                let realm = self.cur_realm;
                let depth = self.frames.len();
                let mut list = self.spare.pop().unwrap_or_default();
                list.extend_from_slice(args);
                if let Err(e) = self.push_call_frame(fo, this, list, None) {
                    self.switch_realm(realm);
                    return Err(e);
                }
                self.native_depth += 1;
                let r = self.run(depth);
                self.native_depth -= 1;
                self.switch_realm(realm);
                r
            }
            K::Proxy => crate::proxy::call(self, fo, this, args),
            K::Wrapped => crate::shadow::call_wrapped(self, fo, this, args),
            K::No => self.type_error("not a function"),
        }
    }

    /// Construct(F, args, newTarget).
    pub fn construct(&mut self, f: &Value, args: &[Value], new_target: Option<ObjId>) -> Res<Value> {
        let Value::Obj(fo) = f else { return self.type_error("not a constructor") };
        let fo = *fo;
        if !self.is_constructor(f) {
            return self.type_error("not a constructor");
        }
        let nt = new_target.unwrap_or(fo);
        enum K {
            Closure,
            Native(NativeFn),
            Bound(ObjId, Vec<Value>),
            Proxy,
        }
        let k = match &self.obj(fo).kind {
            Kind::Function(_) => K::Closure,
            Kind::Native { f, .. } => K::Native(*f),
            Kind::Bound { target, args, .. } => K::Bound(*target, bound_args(args).to_vec()),
            Kind::Proxy { .. } => K::Proxy,
            _ => return self.type_error("not a constructor"),
        };
        match k {
            K::Native(nf) => {
                if self.native_depth > 400 {
                    return self.throw("RangeError", "Maximum call stack size exceeded");
                }
                self.native_depth += 1;
                let saved = self.current_native.replace(fo);
                let realm = self.cur_realm;
                let fr = self.fn_realm(fo);
                self.switch_realm(fr);
                let r = nf(self, Value::Undefined, args, Some(nt));
                self.switch_realm(realm);
                self.current_native = saved;
                self.native_depth -= 1;
                r
            }
            K::Bound(t, mut bargs) => {
                bargs.extend_from_slice(args);
                let nt2 = if nt == fo { t } else { nt };
                self.construct(&Value::Obj(t), &bargs, Some(nt2))
            }
            K::Proxy => crate::proxy::construct(self, fo, args, nt),
            K::Closure => {
                let realm = self.cur_realm;
                let depth = self.frames.len();
                if let Err(e) = self.push_call_frame(fo, Value::Undefined, args.to_vec(), Some(nt)) {
                    self.switch_realm(realm);
                    return Err(e);
                }
                self.native_depth += 1;
                let r = self.run(depth);
                self.native_depth -= 1;
                self.switch_realm(realm);
                r
            }
        }
    }

    /// GetPrototypeFromConstructor.
    pub fn proto_from_ctor(&mut self, nt: ObjId, default: Option<ObjId>) -> Res<Option<ObjId>> {
        let p = self.get(nt, &self.keys.prototype.clone())?;
        Ok(match p {
            Value::Obj(o) => Some(o),
            _ => {
                // The intrinsic default of the constructor's realm (GetFunctionRealm).
                let r = self.get_function_realm(nt)?;
                if r != self.cur_realm { self.intrinsic_in_realm(default, r) } else { default }
            }
        })
    }

    /// The code of a function, compiled now if this is its first call.
    fn template_code(&mut self, t: &Rc<FuncTemplate>) -> Res<Rc<Code>> {
        if let Some(c) = &*t.code.borrow() {
            return Ok(c.clone());
        }
        match crate::compiler::Compiler::compile_lazy(t) {
            Ok(c) => Ok(c),
            Err(e) => self.fatal(JsError::Unsupported(e.0)),
        }
    }

    /// Pushes the frame of a closure call (no host recursion: the caller runs or continues the loop).
    fn push_call_frame(&mut self, fo: ObjId, this: Value, args: Vec<Value>, new_target: Option<ObjId>) -> Res<()> {
        if self.frames.len() as u32 >= self.limits.max_call_depth {
            return self.throw("RangeError", "Maximum call stack size exceeded");
        }
        let (t, env_parent, ctor) = match &self.obj(fo).kind {
            Kind::Function(c) => (c.template.clone(), c.env, c.ctor()),
            _ => return self.type_error("not a function"),
        };
        let realm = self.fn_realm(fo);
        self.switch_realm(realm);

        let code = self.template_code(&t)?;
        let info = code.scopes.first().cloned();
        let nslots = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let env = self.alloc_env(Some(env_parent), nslots, info);
        let mut construct_this = None;
        if !t.is_arrow {
            let this_v = if let Some(nt) = new_target {
                if ctor == CtorKind::Derived {
                    Value::Empty
                } else {
                    let dp = self.intr.object_proto;
                    let proto = self.proto_from_ctor(nt, dp)?;
                    let o = self.new_object(proto);
                    construct_this = Some(Value::Obj(o));
                    Value::Obj(o)
                }
            } else if t.strict {
                this
            } else {
                match this {
                    Value::Undefined | Value::Null => Value::Obj(self.outer),
                    Value::Obj(_) => this,
                    other => Value::Obj(self.to_object(&other)?),
                }
            };
            if let Some(e) = self.env_mut(env) {
                if e.slots.len() >= 3 {
                    e.slots[0] = this_v;
                    e.slots[1] = new_target.map(Value::Obj).unwrap_or(Value::Undefined);
                    e.slots[2] = Value::Obj(fo);
                }
            }
            if t.simple_params {
                if let Some(e) = self.env_mut(env) {
                    for i in 0..t.nparams as usize {
                        if let Some(s) = e.slots.get_mut(3 + i) {
                            *s = args.get(i).cloned().unwrap_or(Value::Undefined);
                        }
                    }
                }
            }
        } else if t.simple_params {
            if let Some(e) = self.env_mut(env) {
                for i in 0..t.nparams as usize {
                    if let Some(s) = e.slots.get_mut(i) {
                        *s = args.get(i).cloned().unwrap_or(Value::Undefined);
                    }
                }
            }
        }
        self.frames.push(Frame {
            code,
            pc: 0,
            stack: self.spare.pop().unwrap_or_default(),
            env,
            func: Some(fo),
            argc: args.len() as u32,
            args,
            handlers: Vec::new(),
            construct_this,
            is_construct: new_target.is_some(),
            fn_env: env,
            generator: None,
            realm,
        });
        Ok(())
    }

    /// Runs script code compiled by the compiler.
    pub fn run_script(&mut self, code: Rc<Code>) -> Result<Value, JsError> {
        let info = code.scopes.first().cloned();
        let n = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let genv = self.global_env;
        let env = self.alloc_env(Some(genv), n, info);
        let depth = self.frames.len();
        self.frames.push(Frame { code, pc: 0, stack: Vec::new(), env, func: None, args: Vec::new(), argc: 0, handlers: Vec::new(), construct_this: None, is_construct: false, fn_env: env, generator: None, realm: self.cur_realm });
        let r = self.run(depth);
        self.frames.truncate(depth);
        match r {
            Ok(v) => Ok(v),
            Err(e) => Err(self.to_js_error(e)),
        }
    }

    pub fn to_js_error(&mut self, e: Value) -> JsError {
        if let Some(f) = self.fatal.take() {
            return f;
        }
        if matches!(e, Value::Obj(o) if Some(o) == self.stopping) {
            self.last_thrown = Some(e);
            return JsError::StepBudget;
        }
        let (name, message) = match &e {
            Value::Obj(o) => {
                let o = *o;
                let ctor = self.get(o, &self.key("constructor")).ok();
                let name = match ctor {
                    Some(Value::Obj(c)) => match self.get(c, &self.key("name")) {
                        Ok(Value::Str(s)) => s.to_rust(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let msg = match self.get(o, &self.key("message")) {
                    Ok(Value::Str(s)) => s.to_rust(),
                    _ => String::new(),
                };
                (name, msg)
            }
            other => (String::new(), self.to_string(other).map(|s| s.to_rust()).unwrap_or_default()),
        };
        self.fatal = None;
        self.last_thrown = Some(e);
        JsError::Thrown { name, message }
    }

    // ------------------------------------------------------------------ operators

    pub fn strict_equals(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
            (Value::Num(x), Value::Num(y)) => x == y,
            (Value::Str(x), Value::Str(y)) => x == y,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::Sym(x), Value::Sym(y)) => x == y,
            (Value::Obj(x), Value::Obj(y)) => x == y,
            (Value::BigInt(x), Value::BigInt(y)) => x == y,
            _ => false,
        }
    }

    pub fn same_value(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Num(x), Value::Num(y)) => {
                if x.is_nan() && y.is_nan() {
                    return true;
                }
                x == y && x.is_sign_negative() == y.is_sign_negative()
            }
            _ => self.strict_equals(a, b),
        }
    }

    pub fn loose_equals(&mut self, a: &Value, b: &Value) -> Res<bool> {
        Ok(match (a, b) {
            (Value::Undefined | Value::Null, Value::Undefined | Value::Null) => true,
            (Value::Undefined | Value::Null, Value::Obj(o)) | (Value::Obj(o), Value::Undefined | Value::Null) if self.undetectable(*o) => true,
            (Value::Num(_), Value::Str(s)) => self.strict_equals(a, &Value::Num(string_to_number(s.units()))),
            (Value::Str(s), Value::Num(_)) => self.strict_equals(&Value::Num(string_to_number(s.units())), b),
            (Value::BigInt(x), Value::Str(s)) | (Value::Str(s), Value::BigInt(x)) => {
                match string_to_bigint(s) {
                    Some(y) => **x == y,
                    None => false,
                }
            }
            (Value::Bool(x), _) => return self.loose_equals(&Value::Num(*x as u8 as f64), b),
            (_, Value::Bool(y)) => return self.loose_equals(a, &Value::Num(*y as u8 as f64)),
            (Value::Num(_) | Value::Str(_) | Value::BigInt(_) | Value::Sym(_), Value::Obj(_)) => {
                let p = self.to_primitive(b, "default")?;
                return self.loose_equals(a, &p);
            }
            (Value::Obj(_), Value::Num(_) | Value::Str(_) | Value::BigInt(_) | Value::Sym(_)) => {
                let p = self.to_primitive(a, "default")?;
                return self.loose_equals(&p, b);
            }
            (Value::BigInt(x), Value::Num(n)) | (Value::Num(n), Value::BigInt(x)) => !n.is_nan() && x.cmp_f64(*n) == core::cmp::Ordering::Equal,
            _ => self.strict_equals(a, b),
        })
    }

    pub fn binary(&mut self, op: crate::ast::BinOp, a: Value, b: Value) -> Res<Value> {
        use crate::ast::BinOp::*;
        Ok(match op {
            Add => {
                let pa = self.to_primitive(&a, "default")?;
                let pb = self.to_primitive(&b, "default")?;
                if matches!(pa, Value::Str(_)) || matches!(pb, Value::Str(_)) {
                    let sa = self.to_string(&pa)?;
                    let sb = self.to_string(&pb)?;
                    if sa.len() + sb.len() > (1 << 28) {
                        return self.throw("RangeError", "Invalid string length");
                    }
                    Value::Str(sa.concat(&sb))
                } else {
                    return self.arith(Add, pa, pb);
                }
            }
            Sub | Mul | Div | Mod | Exp | Shl | Shr | UShr | BitAnd | BitOr | BitXor => {
                let na = self.to_numeric(&a)?;
                let nb = self.to_numeric(&b)?;
                return self.arith(op, na, nb);
            }
            Eq => Value::Bool(self.loose_equals(&a, &b)?),
            Ne => Value::Bool(!self.loose_equals(&a, &b)?),
            StrictEq => Value::Bool(self.strict_equals(&a, &b)),
            StrictNe => Value::Bool(!self.strict_equals(&a, &b)),
            Lt => Value::Bool(self.less_than(&a, &b, true)? == Some(true)),
            Gt => Value::Bool(self.less_than(&b, &a, false)? == Some(true)),
            Le => Value::Bool(self.less_than(&b, &a, false)? == Some(false)),
            Ge => Value::Bool(self.less_than(&a, &b, true)? == Some(false)),
            InstanceOf => Value::Bool(self.instance_of(&a, &b)?),
            In => {
                let Value::Obj(o) = b else {
                    return self.not_in(&a, &b);
                };
                let k = self.to_property_key(&a)?;
                Value::Bool(self.has_property(o, &k)?)
            }
            And | Or | Nullish => Value::Undefined,
        })
    }

    fn arith(&mut self, op: crate::ast::BinOp, a: Value, b: Value) -> Res<Value> {
        use crate::ast::BinOp::*;
        match (&a, &b) {
            (Value::BigInt(x), Value::BigInt(y)) => {
                const MAX_BITS: u64 = 1 << 22;
                let r = match op {
                    Add => x.add(y),
                    Sub => x.sub(y),
                    Mul => {
                        if x.bit_len() + y.bit_len() > MAX_BITS {
                            return self.throw("RangeError", "Maximum BigInt size exceeded");
                        }
                        self.charge_n((x.mag.len() * y.mag.len() / 64) as u64)?;
                        x.mul(y)
                    }
                    Div | Mod => {
                        self.charge_n((x.mag.len() * y.mag.len().max(1) / 2) as u64)?;
                        let Some((q, r)) = x.div_rem(y) else { return self.throw("RangeError", "Division by zero") };
                        if op == Div { q } else { r }
                    }
                    Exp => {
                        if y.neg {
                            return self.throw("RangeError", "Exponent must be non-negative");
                        }
                        let limbs = (x.bit_len().saturating_sub(1)).saturating_mul(y.to_u64_sat()).min(MAX_BITS) / 32 + 1;
                        self.charge_n(limbs.saturating_mul(limbs) / 64)?;
                        match x.pow(y, MAX_BITS) {
                            Some(r) => r,
                            None => return self.throw("RangeError", "Maximum BigInt size exceeded"),
                        }
                    }
                    Shl | Shr => {
                        let amount = if op == Shl { (**y).clone() } else { y.negate() };
                        match x.shift_left(&amount, MAX_BITS) {
                            Some(r) => r,
                            None => return self.throw("RangeError", "Maximum BigInt size exceeded"),
                        }
                    }
                    UShr => return self.type_error("BigInts have no unsigned right shift, use >> instead"),
                    BitAnd => x.bitop(y, 0),
                    BitOr => x.bitop(y, 1),
                    BitXor => x.bitop(y, 2),
                    _ => return self.fatal(JsError::Unsupported("BigInt operator".into())),
                };
                return Ok(Value::BigInt(Rc::new(r)));
            }
            (Value::BigInt(_), _) | (_, Value::BigInt(_)) => {
                if let (Value::BigInt(_), Value::Num(_)) | (Value::Num(_), Value::BigInt(_)) = (&a, &b) {
                    return self.type_error("Cannot mix BigInt and other types, use explicit conversions");
                }
            }
            _ => {}
        }
        let x = self.to_number(&a)?;
        let y = self.to_number(&b)?;
        Ok(Value::Num(match op {
            Add => x + y,
            Sub => x - y,
            Mul => x * y,
            Div => x / y,
            Mod => {
                if y.is_infinite() && x.is_finite() {
                    x
                } else {
                    let r = x % y;
                    if r == 0.0 { if x.is_sign_negative() { -0.0 } else { 0.0 } } else { r }
                }
            }
            Exp => {
                if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) {
                    f64::NAN
                } else {
                    crate::math::js_pow(x, y)
                }
            }
            Shl => (to_int32(x).wrapping_shl(to_uint32(y) & 31)) as f64,
            Shr => (to_int32(x) >> (to_uint32(y) & 31)) as f64,
            UShr => (to_uint32(x) >> (to_uint32(y) & 31)) as f64,
            BitAnd => (to_int32(x) & to_int32(y)) as f64,
            BitOr => (to_int32(x) | to_int32(y)) as f64,
            BitXor => (to_int32(x) ^ to_int32(y)) as f64,
            _ => f64::NAN,
        }))
    }

    /// IsLessThan: Some(true / false) or None (undefined, for NaN).
    fn less_than(&mut self, a: &Value, b: &Value, left_first: bool) -> Res<Option<bool>> {
        let (pa, pb) = if left_first {
            let pa = self.to_primitive(a, "number")?;
            let pb = self.to_primitive(b, "number")?;
            (pa, pb)
        } else {
            let pb = self.to_primitive(b, "number")?;
            let pa = self.to_primitive(a, "number")?;
            (pa, pb)
        };
        if let (Value::Str(x), Value::Str(y)) = (&pa, &pb) {
            return Ok(Some(x.units() < y.units()));
        }
        match (&pa, &pb) {
            (Value::BigInt(x), Value::BigInt(y)) => return Ok(Some(x.cmp(y) == core::cmp::Ordering::Less)),
            (Value::BigInt(x), Value::Str(t)) => {
                return Ok(string_to_bigint(t).map(|y| x.cmp(&y) == core::cmp::Ordering::Less));
            }
            (Value::Str(t), Value::BigInt(y)) => {
                return Ok(string_to_bigint(t).map(|x| x.cmp(y) == core::cmp::Ordering::Less));
            }
            (Value::BigInt(x), _) => {
                let n = self.to_number(&pb)?;
                if n.is_nan() {
                    return Ok(None);
                }
                return Ok(Some(x.cmp_f64(n) == core::cmp::Ordering::Less));
            }
            (_, Value::BigInt(y)) => {
                let n = self.to_number(&pa)?;
                if n.is_nan() {
                    return Ok(None);
                }
                return Ok(Some(y.cmp_f64(n) == core::cmp::Ordering::Greater));
            }
            _ => {}
        }
        let x = self.to_number(&pa)?;
        let y = self.to_number(&pb)?;
        if x.is_nan() || y.is_nan() {
            return Ok(None);
        }
        Ok(Some(x < y))
    }

    pub fn instance_of(&mut self, v: &Value, target: &Value) -> Res<bool> {
        let Value::Obj(t) = target else { return self.type_error("Right-hand side of 'instanceof' is not an object") };
        let h = self.get(*t, &PropKey::Sym(self.wk.has_instance))?;
        if !h.is_nullish() {
            let r = self.call(&h, target.clone(), &[v.clone()])?;
            return Ok(self.to_boolean(&r));
        }
        if !self.is_callable(target) {
            return self.type_error("Right-hand side of 'instanceof' is not callable");
        }
        self.ordinary_has_instance(target, v)
    }

    pub fn ordinary_has_instance(&mut self, c: &Value, v: &Value) -> Res<bool> {
        let Value::Obj(co) = c else { return Ok(false) };
        if !self.obj(*co).is_callable() {
            return Ok(false);
        }
        if let Kind::Bound { target, .. } = &self.obj(*co).kind {
            let t = Value::Obj(*target);
            return self.instance_of(v, &t);
        }
        let Value::Obj(mut o) = v.clone() else { return Ok(false) };
        let p = self.get(*co, &self.key("prototype"))?;
        let Value::Obj(p) = p else { return self.type_error("Function has non-object prototype in instanceof check") };
        loop {
            self.charge()?;
            match self.get_proto(o)? {
                None => return Ok(false),
                Some(q) => {
                    if q == p {
                        return Ok(true);
                    }
                    o = q;
                }
            }
        }
    }

    // ------------------------------------------------------------------ iterators

    pub fn get_iterator(&mut self, v: &Value) -> Res<(Value, Value)> {
        if let Value::Obj(o) = v {
            if let Some(r) = self.array_iterator_direct(*o) {
                return Ok(r);
            }
        }
        let m = self.get_v(v, &PropKey::Sym(self.wk.iterator))?;
        if !self.is_callable(&m) {
            return self.not_iterable(v);
        }
        let it = self.call(&m, v.clone(), &[])?;
        if !matches!(it, Value::Obj(_)) {
            return self.type_error("Result of the Symbol.iterator method is not an object");
        }
        let next = self.get_v(&it, &self.keys.next.clone())?;
        Ok((it, next))
    }

    /// GetIterator of an array or an arguments object whose `Symbol.iterator` is still this realm's own
    /// `Array.prototype.values` (as a data property, own or on the realm's `Array.prototype`): what that function would
    /// give (23.1.3.38: CreateArrayIterator(O, value)), without calling it, and `next` read from the prototype of array
    /// iterators when it is a data property there (part 288). None = take the general path.
    fn array_iterator_direct(&mut self, o: ObjId) -> Option<(Value, Value)> {
        let (values, ap, ip) = (self.intr.array_values?, self.intr.array_proto?, self.intr.array_iter_proto?);
        let key = PropKey::Sym(self.wk.iterator);
        let ob = self.obj(o);
        if !matches!(ob.kind, Kind::Array(_) | Kind::Arguments) {
            return None;
        }
        let m = match ob.props.get(&key) {
            Some(p) => &p.slot,
            None if ob.proto == Some(ap) => &self.obj(ap).props.get_hinted(&key, &self.iter_places[0])?.slot,
            None => return None,
        };
        if !matches!(m, Slot::Data(Value::Obj(f)) if *f == values) {
            return None;
        }
        let next = match &self.obj(ip).props.get_hinted(&self.keys.next, &self.iter_places[1])?.slot {
            Slot::Data(n) => n.clone(),
            _ => return None,
        };
        let it = self.alloc(Object::new(Some(ip), Kind::ArrayIter { obj: Value::Obj(o), next: 0, kind: 1, done: false }));
        Some((Value::Obj(it), next))
    }

    /// IteratorStep: Some(value) or None when done.
    pub fn iter_step(&mut self, it: &Value, next: &Value) -> Res<Option<Value>> {
        if let Some(r) = crate::builtins::iter_direct(self, it, next) {
            return r;
        }
        let r = self.call(next, it.clone(), &[])?;
        let Value::Obj(ro) = r else { return self.type_error("Iterator result is not an object") };
        let done = self.get(ro, &self.keys.done.clone())?;
        if self.to_boolean(&done) {
            return Ok(None);
        }
        Ok(Some(self.get(ro, &self.keys.value.clone())?))
    }

    pub fn iter_close(&mut self, it: &Value) -> Res<()> {
        let ret = self.get_v(it, &self.keys.return_.clone())?;
        if ret.is_nullish() {
            return Ok(());
        }
        let r = self.call(&ret, it.clone(), &[])?;
        if !matches!(r, Value::Obj(_)) {
            return self.type_error("iterator result is not an object");
        }
        Ok(())
    }

    pub fn iterate_to_vec(&mut self, v: &Value) -> Res<Vec<Value>> {
        let (it, next) = self.get_iterator(v)?;
        let mut out = Vec::new();
        while let Some(x) = self.iter_step(&it, &next)? {
            self.charge()?;
            out.push(x);
            if out.len() > 50_000_000 {
                return self.fatal(JsError::OutOfMemory);
            }
        }
        Ok(out)
    }

    pub fn create_iter_result(&mut self, v: Value, done: bool) -> Value {
        let o = self.plain_object();
        let (kv, kd) = (self.keys.value.clone(), self.keys.done.clone());
        if let Some(obj) = self.obj_mut(o) {
            obj.props.insert_new(kv, Prop::data(v, true, true, true));
            obj.props.insert_new(kd, Prop::data(Value::Bool(done), true, true, true));
        }
        Value::Obj(o)
    }

    // ------------------------------------------------------------------ environments

    fn env_at(&self, mut e: EnvId, hops: u32) -> EnvId {
        for _ in 0..hops {
            match self.env(e).and_then(|x| x.parent) {
                Some(p) => e = p,
                None => break,
            }
        }
        e
    }

    /// ResolveBinding: walks the environment chain for `name`.
    pub(crate) fn resolve_binding(&mut self, env: EnvId, name: &JsStr) -> Res<Binding> {
        let mut cur = Some(env);
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            let parent = en.parent;
            if let Some(w) = en.with_obj {
                let k = PropKey::Str(name.clone());
                if self.has_property(w, &k)? && !self.unscopable(w, &k)? {
                    return Ok(Binding::Obj(w));
                }
            } else {
                if en.scope.as_ref().is_some_and(|sc| sc.names.iter().any(|(n, k, _)| n == name && *k != crate::compiler::BKind::Hidden)) {
                    return Ok(Binding::Decl(e));
                }
                if en.extra.iter().any(|(n, _)| n == name) {
                    return Ok(Binding::Decl(e));
                }
            }
            cur = parent;
        }
        if self.global_lex.contains_key(name) {
            return Ok(Binding::GlobalLex);
        }
        let k = PropKey::Str(name.clone());
        let g = self.global;
        if self.has_property(g, &k)? {
            return Ok(Binding::Obj(g));
        }
        Ok(Binding::Unresolvable)
    }

    /// GetBindingValue; None for an unresolvable reference.
    pub(crate) fn get_binding(&mut self, b: Binding, name: &JsStr, strict: bool) -> Res<Option<Value>> {
        match b {
            Binding::Unresolvable => Ok(None),
            Binding::Obj(o) => {
                let k = PropKey::Str(name.clone());
                if !self.has_property(o, &k)? {
                    if strict {
                        return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust()));
                    }
                    return Ok(Some(Value::Undefined));
                }
                Ok(Some(self.get(o, &k)?))
            }
            Binding::GlobalLex => {
                let v = self.global_lex.get(name).map(|x| x.0.clone()).unwrap_or(Value::Undefined);
                if matches!(v, Value::Empty) {
                    return self.throw("ReferenceError", &alloc::format!("Cannot access '{}' before initialization", name.to_rust()));
                }
                Ok(Some(v))
            }
            Binding::Decl(e) => {
                let Some(en) = self.env(e) else { return Ok(Some(Value::Undefined)) };
                if let Some(sc) = &en.scope {
                    if let Some((_, _, slot)) = sc.names.iter().find(|(n, k, _)| n == name && *k != crate::compiler::BKind::Hidden) {
                        let v = en.slots.get(*slot as usize).cloned().unwrap_or(Value::Undefined);
                        if matches!(v, Value::Empty) {
                            return self.throw("ReferenceError", &alloc::format!("Cannot access '{}' before initialization", name.to_rust()));
                        }
                        return Ok(Some(v));
                    }
                }
                Ok(Some(en.extra.iter().find(|(n, _)| n == name).map(|x| x.1.clone()).unwrap_or(Value::Undefined)))
            }
        }
    }

    /// SetMutableBinding / PutValue on a resolved binding.
    pub(crate) fn put_binding(&mut self, b: Binding, name: &JsStr, v: Value, strict: bool) -> Res<()> {
        match b {
            Binding::Unresolvable => {
                if strict {
                    return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust()));
                }
                let g = self.global;
                self.put(&Value::Obj(g), PropKey::Str(name.clone()), v, false)
            }
            Binding::Obj(o) => {
                let k = PropKey::Str(name.clone());
                if !self.has_property(o, &k)? && strict {
                    return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust()));
                }
                self.put(&Value::Obj(o), k, v, strict)
            }
            Binding::GlobalLex => {
                let Some((cur, is_const)) = self.global_lex.get(name).cloned() else { return Ok(()) };
                if matches!(cur, Value::Empty) {
                    return self.throw("ReferenceError", &alloc::format!("Cannot access '{}' before initialization", name.to_rust()));
                }
                if is_const {
                    return self.type_error("Assignment to constant variable.");
                }
                self.global_lex.insert(name.clone(), (v, false));
                Ok(())
            }
            Binding::Decl(e) => {
                let found = self.env(e).and_then(|en| en.scope.as_ref()).and_then(|sc| {
                    sc.names.iter().find(|(n, k, _)| n == name && *k != crate::compiler::BKind::Hidden).map(|(_, k, s)| (*k, *s as usize))
                });
                if let Some((kind, slot)) = found {
                    let cur_v = self.env(e).and_then(|x| x.slots.get(slot).cloned()).unwrap_or(Value::Undefined);
                    if matches!(cur_v, Value::Empty) {
                        return self.throw("ReferenceError", &alloc::format!("Cannot access '{}' before initialization", name.to_rust()));
                    }
                    match kind {
                        crate::compiler::BKind::Const => return self.type_error("Assignment to constant variable."),
                        crate::compiler::BKind::SelfName => {
                            if strict {
                                return self.type_error("Assignment to constant variable.");
                            }
                            return Ok(());
                        }
                        _ => {}
                    }
                    if let Some(en) = self.env_mut(e) {
                        if let Some(s) = en.slots.get_mut(slot) {
                            *s = v;
                        }
                    }
                    return Ok(());
                }
                if let Some(en) = self.env_mut(e) {
                    if let Some(x) = en.extra.iter_mut().find(|(n, _)| n == name) {
                        x.1 = v;
                    }
                }
                Ok(())
            }
        }
    }

    /// The `delete name` operator (sloppy code only).
    pub(crate) fn delete_binding(&mut self, b: Binding, name: &JsStr) -> Res<bool> {
        match b {
            Binding::Unresolvable => Ok(true),
            Binding::Obj(o) => self.delete(o, &PropKey::Str(name.clone())),
            Binding::GlobalLex => Ok(false),
            Binding::Decl(e) => {
                let in_scope = self.env(e).and_then(|en| en.scope.as_ref()).is_some_and(|sc| sc.names.iter().any(|(n, k, _)| n == name && *k != crate::compiler::BKind::Hidden));
                if in_scope {
                    return Ok(false);
                }
                // Bindings created by sloppy direct eval are deletable.
                if let Some(en) = self.env_mut(e) {
                    en.extra.retain(|(n, _)| n != name);
                }
                Ok(true)
            }
        }
    }

    fn lookup_name(&mut self, env: EnvId, name: &JsStr) -> Res<Option<Value>> {
        let b = self.resolve_binding(env, name)?;
        self.get_binding(b, name, false)
    }

    fn unscopable(&mut self, w: ObjId, k: &PropKey) -> Res<bool> {
        let u = self.get(w, &PropKey::Sym(self.wk.unscopables))?;
        if let Value::Obj(uo) = u {
            let x = self.get(uo, k)?;
            return Ok(self.to_boolean(&x));
        }
        Ok(false)
    }

    /// The value of global name `n` (a constant of the running code) when its place is known and it is plain data.
    #[inline]
    fn global_fast_get(&self, n: u32) -> Option<Value> {
        let code = &self.frames.last()?.code;
        match code.globals.get(n as usize)?.get() {
            GlobalPlace::Unknown => None,
            GlobalPlace::Lex(i) => match self.global_lex.vals.get(i as usize) {
                Some((Value::Empty, _)) | None => None,
                Some((v, _)) => Some(v.clone()),
            },
            GlobalPlace::Prop(i, lex) => {
                if lex as usize != self.global_lex.vals.len() {
                    return None;
                }
                let Some(Value::Str(name)) = code.consts.get(n as usize) else { return None };
                match &self.obj(self.global).props.at(i as usize, name)?.slot {
                    Slot::Data(v) => Some(v.clone()),
                    _ => None,
                }
            }
        }
    }

    /// Writes global name `n` the same way; false = take the general path.
    #[inline]
    fn global_fast_set(&mut self, n: u32, v: &Value) -> bool {
        let Some(frame) = self.frames.last() else { return false };
        let code = &frame.code;
        match code.globals.get(n as usize).map(|c| c.get()) {
            Some(GlobalPlace::Lex(i)) => match self.global_lex.vals.get_mut(i as usize) {
                Some((Value::Empty, _)) | Some((_, true)) | None => false,
                Some((x, _)) => {
                    *x = v.clone();
                    true
                }
            },
            Some(GlobalPlace::Prop(i, lex)) if lex as usize == self.global_lex.vals.len() => {
                let Some(Value::Str(name)) = code.consts.get(n as usize) else { return false };
                let g = self.global;
                let Some(Some(obj)) = self.objects.get_mut(g.0 as usize) else { return false };
                match obj.props.at_mut(i as usize, name) {
                    Some(Prop { slot: Slot::Data(x), writable: true, .. }) => {
                        *x = v.clone();
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Looks up global name `n` and remembers its place. Only ordinary global objects keep theirs.
    fn global_learn(&mut self, n: u32) {
        let name = self.kname(n);
        let place = if let Some(i) = self.global_lex.places.get(&name) {
            GlobalPlace::Lex(*i)
        } else {
            let g = self.obj(self.global);
            match (&g.kind, g.props.find(&PropKey::Str(name))) {
                (Kind::Ordinary, Some(i)) => GlobalPlace::Prop(i as u32, self.global_lex.vals.len() as u32),
                _ => GlobalPlace::Unknown,
            }
        };
        if let Some(c) = self.frames.last().and_then(|f| f.code.globals.get(n as usize)) {
            c.set(place);
        }
    }

    /// ResolveBinding for a name that only the global environment can have.
    fn resolve_global(&mut self, name: &JsStr) -> Res<Binding> {
        if self.global_lex.contains_key(name) {
            return Ok(Binding::GlobalLex);
        }
        let g = self.global;
        if self.has_property(g, &PropKey::Str(name.clone()))? { Ok(Binding::Obj(g)) } else { Ok(Binding::Unresolvable) }
    }

    fn assign_name(&mut self, env: EnvId, name: &JsStr, v: Value, strict: bool) -> Res<()> {
        let b = self.resolve_binding(env, name)?;
        self.put_binding(b, name, v, strict)
    }

    // ------------------------------------------------------------------ the interpreter loop

    /// Runs frames until the frame stack is back to `depth`; returns the value of the frame at `depth`.
    pub fn run(&mut self, depth: usize) -> Res<Value> {
        loop {
            match self.step_frame(depth) {
                Ok(Some(v)) => return Ok(v),
                Ok(None) => {}
                Err(exc) => {
                    if self.fatal.is_some() {
                        self.frames.truncate(depth);
                        return Err(exc);
                    }
                    // Unwind to the nearest handler at or above `depth`.
                    let mut handled = false;
                    let stopped = self.stopping.is_some() && matches!(exc, Value::Obj(o) if Some(o) == self.stopping);
                    while self.frames.len() > depth {
                        let Some(f) = self.frames.last_mut() else { break };
                        // (A script that is being stopped has no say in it; the prelude has.)
                        if stopped && f.code.src.name.get().is_some() {
                            f.handlers.clear();
                        }
                        if let Some(h) = f.handlers.pop() {
                            f.stack.truncate(h.stack);
                            f.stack.push(exc.clone());
                            f.env = h.env;
                            f.pc = h.pc as usize;
                            handled = true;
                            break;
                        }
                        let popped = self.frames.pop();
                        // An exception leaving an async function rejects its promise instead.
                        if let Some(a) = popped.and_then(|f| f.generator) {
                            if matches!(&self.obj(a).kind, Kind::Generator(gs) if gs.kind == 2) {
                                let base = self.roots.len();
                                self.roots.push(Value::Obj(a));
                                self.roots.push(exc.clone());
                                let r = self.ag_finish(a, 1, exc.clone());
                                self.roots.truncate(base);
                                if let Err(e) = r {
                                    if self.fatal.is_some() {
                                        self.frames.truncate(depth);
                                        return Err(e);
                                    }
                                }
                                if let Some(v) = self.deliver(Value::Undefined, depth) {
                                    return Ok(v);
                                }
                                handled = true;
                                break;
                            }
                            if let Some(p) = self.async_promise(a) {
                                if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(a.0 as usize).and_then(|x| x.as_mut()) {
                                    gs.state = 3;
                                    gs.frame = None;
                                }
                                crate::promise::reject_promise(self, p, exc.clone());
                                if let Some(v) = self.deliver(Value::Obj(p), depth) {
                                    return Ok(v);
                                }
                                handled = true;
                                break;
                            }
                        }
                    }
                    if !handled {
                        return Err(exc);
                    }
                }
            }
        }
    }

    /// Executes instructions of the top frame until it returns (Some) or an exception (Err).
    /// Runs the simple instructions at the top frame's position in a tight loop: the ones that only move values
    /// between the stack, the environments and plain properties, when nothing unusual is in sight (no getter, no
    /// conversion, no uninitialized binding). It stops before the first other one, which the general loop runs.
    fn run_simple(&mut self) {
        let left = self.limits.max_steps.saturating_sub(self.steps);
        let Some(Frame { code, pc, stack, env, .. }) = self.frames.last_mut() else { return };
        let (string_proto, k_length, chars) = (self.intr.string_proto, &self.k_length, &self.chars);
        let (envs, objects, lex, global) = (&mut self.envs, &mut self.objects, &mut self.global_lex, self.global);
        let (free_envs, allocs, odd, type_names) = (&mut self.free_envs, &mut self.allocs_since_gc, &self.htmldda, &self.type_names);
        let mut n = 0;
        // The environment `hops` outwards.
        fn outer(envs: &[Option<Env>], e: EnvId, hops: u32) -> Option<usize> {
            let mut i = e.0 as usize;
            for _ in 0..hops {
                i = envs.get(i)?.as_ref()?.parent?.0 as usize;
            }
            Some(i)
        }
        #[inline(always)]
        fn local(envs: &[Option<Env>], e: EnvId, hops: u32, slot: u32) -> Option<&Value> {
            match envs.get(outer(envs, e, hops)?)?.as_ref()?.slots.get(slot as usize) {
                Some(Value::Empty) => None,
                v => v,
            }
        }
        /// The value of a global whose place is known, when it is plain data.
        #[inline(always)]
        fn global_val<'a>(code: &Code, lex: &'a GlobalLex, objects: &'a [Option<Object>], global: ObjId, name: u32) -> Option<&'a Value> {
            match code.globals.get(name as usize)?.get() {
                GlobalPlace::Lex(i) => match lex.vals.get(i as usize) {
                    Some((Value::Empty, _)) | None => None,
                    Some((v, _)) => Some(v),
                },
                GlobalPlace::Prop(i, len) if len as usize == lex.vals.len() => {
                    match objects.get(global.0 as usize)?.as_ref()?.props.at(i as usize, name_at(code, name)?) {
                        Some(Prop { slot: Slot::Data(v), .. }) => Some(v),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        fn name_at(code: &Code, i: u32) -> Option<&JsStr> {
            match code.consts.get(i as usize) {
                Some(Value::Str(s)) => Some(s),
                _ => None,
            }
        }
        // Plain truth values; None for objects (one of them may be falsy for the host).
        // (`document.all` is false.)
        #[inline(always)]
        fn truth(v: Option<&Value>, odd: &[ObjId]) -> Option<bool> {
            match v? {
                Value::Obj(o) => Some(odd.is_empty() || !odd.contains(o)),
                v => Some(v.truthy()),
            }
        }
        while n < left {
            let Some(op) = code.ops.get(*pc) else { break };
            match *op {
                Op::Num(x) => stack.push(Value::Num(x)),
                Op::Undef => stack.push(Value::Undefined),
                Op::Empty => stack.push(Value::Empty),
                Op::True => stack.push(Value::Bool(true)),
                Op::False => stack.push(Value::Bool(false)),
                Op::Null => stack.push(Value::Null),
                Op::Const(i) => match code.consts.get(i as usize) {
                    Some(v) => push_copy(stack, v),
                    None => break,
                },
                Op::Pop => {
                    stack.pop();
                }
                Op::Dup => match stack.last().cloned() {
                    Some(v) => stack.push(v),
                    None => break,
                },
                Op::GetLocal { hops, slot, .. } => {
                    let v = outer(envs, *env, hops).and_then(|e| envs[e].as_ref()).and_then(|e| e.slots.get(slot as usize));
                    match v {
                        Some(Value::Empty) | None => break,
                        Some(v) => push_copy(stack, v),
                    }
                }
                Op::SetLocal { hops, slot, kind: 0, .. } => {
                    let x = outer(envs, *env, hops).and_then(|e| envs[e].as_mut()).and_then(|e| e.slots.get_mut(slot as usize));
                    let Some(x) = x.filter(|x| !matches!(x, Value::Empty)) else { break };
                    // Usually nobody needs the value after the store.
                    if let Some(Op::Pop) = code.ops.get(*pc + 1) {
                        let Some(v) = stack.pop() else { break };
                        *x = v;
                        *pc += 2;
                        n += 1;
                        continue;
                    }
                    let Some(v) = stack.last() else { break };
                    *x = v.clone();
                }
                Op::InitLocal { hops, slot } => {
                    let x = outer(envs, *env, hops).and_then(|e| envs[e].as_mut()).and_then(|e| e.slots.get_mut(slot as usize));
                    let Some(x) = x else { break };
                    let Some(v) = stack.pop() else { break };
                    *x = v;
                }
                Op::GetGlobal { name, .. } | Op::GetNameRef { name, .. } => {
                    if matches!(op, Op::GetNameRef { .. }) && !is_global_ref(stack.last(), global) {
                        break;
                    }
                    let Some(v) = global_val(code, lex, objects, global, name) else { break };
                    push_copy(stack, v);
                }
                Op::SetGlobal { name, .. } | Op::SetNameRef { name, .. } => {
                    let by_ref = matches!(op, Op::SetNameRef { .. });
                    if by_ref && !is_global_ref(stack.len().checked_sub(2).and_then(|i| stack.get(i)), global) {
                        break;
                    }
                    let Some(v) = stack.last() else { break };
                    match code.globals.get(name as usize).map(|c| c.get()) {
                        Some(GlobalPlace::Lex(i)) => match lex.vals.get_mut(i as usize) {
                            Some((Value::Empty, _)) | Some((_, true)) | None => break,
                            Some((x, _)) => *x = v.clone(),
                        },
                        Some(GlobalPlace::Prop(i, len)) if len as usize == lex.vals.len() => {
                            let (Some(k), Some(Some(g))) = (name_at(code, name), objects.get_mut(global.0 as usize)) else { break };
                            match g.props.at_mut(i as usize, k) {
                                Some(Prop { slot: Slot::Data(x), writable: true, .. }) => *x = v.clone(),
                                _ => break,
                            }
                        }
                        _ => break,
                    }
                    if let Some(Op::Pop) = code.ops.get(*pc + 1) {
                        stack.truncate(stack.len() - 1 - by_ref as usize);
                        *pc += 2;
                        n += 1;
                        continue;
                    }
                    if by_ref {
                        // ref value -> value
                        let at = stack.len() - 2;
                        stack.swap_remove(at);
                    }
                }
                Op::ResolveGlobal(name) => match code.globals.get(name as usize).map(|c| c.get()) {
                    Some(GlobalPlace::Lex(_)) => stack.push(Binding::GlobalLex.to_value()),
                    Some(GlobalPlace::Prop(i, len)) if len as usize == lex.vals.len() => {
                        let (Some(k), Some(Some(g))) = (name_at(code, name), objects.get(global.0 as usize)) else { break };
                        if g.props.at(i as usize, k).is_none() {
                            break;
                        }
                        stack.push(Binding::Obj(global).to_value());
                    }
                    _ => break,
                },
                Op::LocalLocalBin { a, hops, slot, op } => {
                    let x = local(envs, *env, a.hops as u32, a.slot as u32);
                    let y = local(envs, *env, hops as u32, slot as u32);
                    let r = match (x, y) {
                        (Some(Value::Num(x)), Some(Value::Num(y))) => number_op(op, *x, *y),
                        (Some(x), Some(y)) => simple_op(op, x, y),
                        _ => None,
                    };
                    let Some(r) = r else { break };
                    n += 1;
                    *pc = use_result(code, stack, *pc + 3, r);
                    continue;
                }
                Op::LocalNumBin { a, k, op } => {
                    let r = match local(envs, *env, a.hops as u32, a.slot as u32) {
                        Some(Value::Num(x)) => number_op(op, *x, k as f64),
                        _ => None,
                    };
                    let Some(r) = r else { break };
                    n += 1;
                    *pc = use_result(code, stack, *pc + 3, r);
                    continue;
                }
                Op::LocalLocalElem { a, hops, slot } => {
                    let (Some(Value::Obj(o)), Some(Value::Num(i))) = (local(envs, *env, a.hops as u32, a.slot as u32), local(envs, *env, hops as u32, slot as u32)) else { break };
                    let Some(v) = quick_elem(objects, *o, *i) else { break };
                    v.push_to(stack);
                    *pc += 3;
                    n += 1;
                    continue;
                }
                Op::LocalProp { a, prop } => {
                    let (Some(base), Some(k)) = (local(envs, *env, a.hops as u32, a.slot as u32), name_at(code, prop)) else { break };
                    let Some(v) = value_prop(base, k, objects, string_proto, k_length, code.hints.get(*pc)) else { break };
                    v.push_to(stack);
                    *pc += 2;
                    n += 1;
                    continue;
                }
                Op::NumBin { k, op } => {
                    let Some(Value::Num(x)) = stack.last() else { break };
                    let Some(r) = number_op(op, *x, k as f64) else { break };
                    stack.pop();
                    n += 1;
                    *pc = use_result(code, stack, *pc + 2, r);
                    continue;
                }
                Op::GlobalNumBin { name, k, op, .. } => {
                    let r = match global_val(code, lex, objects, global, name as u32) {
                        Some(Value::Num(x)) => number_op(op, *x, k as f64),
                        _ => None,
                    };
                    let Some(r) = r else { break };
                    n += 1;
                    *pc = use_result(code, stack, *pc + 3, r);
                    continue;
                }
                Op::ClearLocal { hops, slot } => {
                    let x = outer(envs, *env, hops).and_then(|e| envs[e].as_mut()).and_then(|e| e.slots.get_mut(slot as usize));
                    let Some(x) = x else { break };
                    *x = Value::Undefined;
                    *pc += 2;
                    n += 1;
                    continue;
                }
                Op::GlobalStep { name, up } => {
                    let x = match code.globals.get(name as usize).map(|c| c.get()) {
                        Some(GlobalPlace::Lex(i)) => match lex.vals.get_mut(i as usize) {
                            Some((x, false)) => x,
                            _ => break,
                        },
                        Some(GlobalPlace::Prop(i, len)) if len as usize == lex.vals.len() => {
                            let (Some(k), Some(Some(g))) = (name_at(code, name), objects.get_mut(global.0 as usize)) else { break };
                            match g.props.at_mut(i as usize, k) {
                                Some(Prop { slot: Slot::Data(x), writable: true, .. }) => x,
                                _ => break,
                            }
                        }
                        _ => break,
                    };
                    let Value::Num(x) = x else { break };
                    *x += if up { 1.0 } else { -1.0 };
                    *pc += 6;
                    n += 1;
                    continue;
                }
                Op::LocalStep { a, up } => {
                    let x = outer(envs, *env, a.hops as u32).and_then(|e| envs[e].as_mut()).and_then(|e| e.slots.get_mut(a.slot as usize));
                    let Some(Value::Num(x)) = x else { break };
                    *x += if up { 1.0 } else { -1.0 };
                    *pc += 5;
                    n += 1;
                    continue;
                }
                Op::Rot3 => {
                    let [.., a, b, c] = stack.as_mut_slice() else { break };
                    core::mem::swap(b, c);
                    core::mem::swap(a, b);
                }
                Op::GetElemKeep => {
                    let [.., Value::Obj(o), Value::Num(i)] = stack.as_slice() else { break };
                    let Some(Some(Object { kind: Kind::Array(e), .. })) = objects.get(o.0 as usize) else { break };
                    let at = *i as usize;
                    match e.get(at) {
                        Some(v) if at as f64 == *i && !matches!(v, Value::Empty) => {
                            // The key stays a number: making it a string shows nowhere.
                            let v = v.clone();
                            stack.push(v);
                        }
                        _ => break,
                    }
                }
                Op::Bin(b) => {
                    let r = match stack.as_slice() {
                        [.., Value::Num(x), Value::Num(y)] => number_op(b, *x, *y),
                        [.., x, y] => simple_op(b, x, y),
                        _ => None,
                    };
                    let Some(r) = r else { break };
                    stack.pop();
                    stack.pop();
                    n += 1;
                    *pc = use_result(code, stack, *pc + 1, r);
                    continue;
                }
                Op::Inc => match stack.last_mut() {
                    Some(Value::Num(x)) => *x += 1.0,
                    _ => break,
                },
                Op::Dec => match stack.last_mut() {
                    Some(Value::Num(x)) => *x -= 1.0,
                    _ => break,
                },
                Op::ToNumeric => {
                    if !matches!(stack.last(), Some(Value::Num(_))) {
                        break;
                    }
                }
                Op::GetLocalRaw { hops, slot } => {
                    match outer(envs, *env, hops).and_then(|e| envs[e].as_ref()).and_then(|e| e.slots.get(slot as usize)) {
                        Some(v) => push_copy(stack, v),
                        None => break,
                    }
                }
                Op::This { hops } => match outer(envs, *env, hops).and_then(|e| envs[e].as_ref()).and_then(|e| e.slots.first()) {
                    Some(Value::Empty) | None => break,
                    Some(v) => push_copy(stack, v),
                },
                Op::Dup2 => {
                    let [.., a, b] = stack.as_slice() else { break };
                    let (a, b) = (a.clone(), b.clone());
                    stack.push(a);
                    stack.push(b);
                }
                Op::Swap => {
                    let [.., a, b] = stack.as_mut_slice() else { break };
                    core::mem::swap(a, b);
                }
                Op::Nop => {}
                Op::Unary(crate::ast::UnaryOp::Not) => {
                    let Some(b) = truth(stack.last(), odd) else { break };
                    if let Some(top) = stack.last_mut() {
                        *top = Value::Bool(!b);
                    }
                }
                Op::Unary(crate::ast::UnaryOp::Neg) => match stack.last_mut() {
                    Some(Value::Num(x)) => *x = -*x,
                    _ => break,
                },
                Op::Method(name) => {
                    let (Some(base), Some(k)) = (stack.last(), name_at(code, name)) else { break };
                    let Some(v) = value_prop(base, k, objects, string_proto, k_length, code.hints.get(*pc)) else { break };
                    let at = stack.len() - 1;
                    v.push_to(stack);
                    stack.swap(at, at + 1);
                    *pc += 2;
                    n += 1;
                    continue;
                }
                Op::LocalMethod { a, prop } => {
                    let (Some(base), Some(k)) = (local(envs, *env, a.hops as u32, a.slot as u32), name_at(code, prop)) else { break };
                    let Some(v) = value_prop(base, k, objects, string_proto, k_length, code.hints.get(*pc)) else { break };
                    v.push_to(stack);
                    push_copy(stack, base);
                    *pc += 3;
                    n += 1;
                    continue;
                }
                Op::GlobalCallee { name, .. } => {
                    let Some(v) = global_val(code, lex, objects, global, name).cloned() else { break };
                    stack.push(v);
                    stack.push(Value::Undefined);
                    *pc += 2;
                    n += 1;
                    continue;
                }
                Op::GetProp(name) | Op::GetPropKeep(name) => {
                    let (Some(base), Some(k)) = (stack.last(), name_at(code, name)) else { break };
                    let Some(v) = value_prop(base, k, objects, string_proto, k_length, code.hints.get(*pc)) else { break };
                    if matches!(op, Op::GetPropKeep(_)) {
                        v.push_to(stack);
                    } else {
                        let at = stack.len() - 1;
                        v.push_to(stack);
                        stack.swap_remove(at);
                    }
                }
                Op::SetProp { name, .. } => {
                    let ([.., Value::Obj(o), v], Some(k)) = (stack.as_slice(), name_at(code, name)) else { break };
                    if !named_set(objects, *o, k, v, code.hints.get(*pc)) {
                        break;
                    }
                    if let Some(Op::Pop) = code.ops.get(*pc + 1) {
                        stack.truncate(stack.len() - 2);
                        *pc += 2;
                        n += 1;
                        continue;
                    }
                    let at = stack.len() - 2;
                    stack.swap_remove(at);
                }
                Op::DefineField(name) => {
                    let ([.., Value::Obj(o), v], Some(k)) = (stack.as_slice(), name_at(code, name)) else { break };
                    let Some(Some(obj)) = objects.get_mut(o.0 as usize) else { break };
                    if !matches!(obj.kind, Kind::Ordinary) || !obj.extensible || index_like(k) || obj.props.find_str(k).is_some() {
                        break;
                    }
                    obj.props.insert_new(PropKey::Str(k.clone()), Prop::data(v.clone(), true, true, true));
                    stack.pop();
                }
                Op::SetElem { .. } => {
                    let [.., Value::Obj(o), Value::Num(i), v] = stack.as_slice() else { break };
                    if let (Some(Some(Object { kind: Kind::TypedArray(tv), .. })), Value::Num(x)) = (objects.get(o.0 as usize), v) {
                        let tv = *tv;
                        if !crate::typed::quick_set(objects, &tv, *i, *x) {
                            break;
                        }
                        let v = Value::Num(*x);
                        stack.pop();
                        stack.pop();
                        if let Some(top) = stack.last_mut() {
                            *top = v;
                        }
                        *pc += 1;
                        n += 1;
                        continue;
                    }
                    let Some(Some(Object { kind: Kind::Array(e), .. })) = objects.get_mut(o.0 as usize) else { break };
                    let at = *i as usize;
                    match e.get_mut(at) {
                        Some(x) if at as f64 == *i && !matches!(x, Value::Empty) => *x = v.clone(),
                        _ => break,
                    }
                    if let Some(Op::Pop) = code.ops.get(*pc + 1) {
                        stack.truncate(stack.len() - 3);
                        *pc += 2;
                        n += 1;
                        continue;
                    }
                    let Some(v) = stack.pop() else { break };
                    stack.pop();
                    if let Some(top) = stack.last_mut() {
                        *top = v;
                    }
                }
                Op::GetElem => {
                    if let [.., Value::Str(s), Value::Num(i)] = stack.as_slice() {
                        let at = *i as usize;
                        let Some(&u) = s.units().get(at).filter(|_| at as f64 == *i) else { break };
                        let c = chars.get(u as usize).cloned().unwrap_or_else(|| JsStr::from_slice(&[u]));
                        stack.pop();
                        if let Some(top) = stack.last_mut() {
                            *top = Value::Str(c);
                        }
                        *pc += 1;
                        n += 1;
                        continue;
                    }
                    let [.., Value::Obj(o), Value::Num(i)] = stack.as_slice() else { break };
                    let Some(v) = quick_elem(objects, *o, *i) else { break };
                    let at = stack.len() - 2;
                    v.push_to(stack);
                    stack.swap_remove(at);
                    stack.pop();
                }
                Op::Jump(t) => {
                    *pc = t as usize;
                    n += 1;
                    continue;
                }
                Op::JumpIfFalse(t) | Op::JumpIfTrue(t) => {
                    let Some(b) = truth(stack.last(), odd) else { break };
                    stack.pop();
                    if b == matches!(op, Op::JumpIfTrue(_)) {
                        *pc = t as usize;
                        n += 1;
                        continue;
                    }
                }
                Op::JumpIfFalseKeep(t) | Op::JumpIfTrueKeep(t) => {
                    let Some(b) = truth(stack.last(), odd) else { break };
                    if b == matches!(op, Op::JumpIfTrueKeep(_)) {
                        *pc = t as usize;
                        n += 1;
                        continue;
                    }
                    stack.pop();
                }
                Op::JumpIfNullishUndef(t) => {
                    let Some(top) = stack.last_mut() else { break };
                    if top.is_nullish() {
                        *top = Value::Undefined;
                        *pc = t as usize;
                        n += 1;
                        continue;
                    }
                }
                Op::JumpIfNotNullishKeep(t) => {
                    let Some(top) = stack.last() else { break };
                    if !top.is_nullish() {
                        *pc = t as usize;
                        n += 1;
                        continue;
                    }
                    stack.pop();
                }
                Op::RequireObjectCoercible => {
                    if stack.last().is_none_or(|v| v.is_nullish()) {
                        break;
                    }
                }
                Op::TypeOf => {
                    let Some(top) = stack.last_mut() else { break };
                    let i = match top {
                        Value::Undefined | Value::Empty => 0,
                        Value::Null => 1,
                        Value::Bool(_) => 2,
                        Value::Num(_) => 3,
                        Value::Str(_) => 4,
                        Value::Sym(_) => 5,
                        Value::BigInt(_) => 6,
                        Value::Obj(o) if odd.contains(o) => 0,
                        Value::Obj(o) => match objects.get(o.0 as usize) {
                            Some(Some(x)) => if x.is_callable() { 7 } else { 1 },
                            _ => break,
                        },
                    };
                    *top = Value::Str(type_names[i].clone());
                }
                // A block with its own names, when an environment given back before can be used again.
                Op::PushEnv(i) => {
                    let Some(&at) = free_envs.last() else { break };
                    let Some(Some(e)) = envs.get_mut(at as usize) else { break };
                    let scope = code.scopes.get(i as usize).cloned();
                    // (Its places one by one, without `clone`: part 368. Given back, it was emptied.)
                    let n = scope.as_ref().map_or(0, |s| s.nslots) as usize;
                    if e.slots.len() > n {
                        e.slots.truncate(n);
                    } else {
                        // (Kept memory: there is room nearly always.)
                        while e.slots.len() < n {
                            e.slots.push(Value::Undefined);
                        }
                    }
                    e.parent = Some(*env);
                    e.scope = scope;
                    e.free = false;
                    free_envs.pop();
                    *allocs += 1;
                    *env = EnvId(at);
                }
                Op::FreeEnv => {
                    let Some(Some(e)) = envs.get_mut(env.0 as usize) else { break };
                    if e.free || e.parent.is_none() {
                        break;
                    }
                    e.slots.clear();
                    e.scope = None;
                    e.with_obj = None;
                    e.extra.clear();
                    e.free = true;
                    free_envs.push(env.0);
                    *allocs = allocs.saturating_sub(1);
                    if let Some(p) = e.parent.take() {
                        *env = p;
                    }
                }
                // `state(x)` of the host's prelude, by far its most frequent call.
                Op::Call(1) => {
                    let [.., Value::Obj(f), _, Value::Obj(x)] = stack.as_slice() else { break };
                    let Some(Some(Object { kind: Kind::Native { data: Value::Empty, .. }, .. })) = objects.get(f.0 as usize) else { break };
                    let Some(Some(o)) = objects.get(x.0 as usize) else { break };
                    let Some((BRAND, Slot::Data(v))) = o.private.first() else { break };
                    let at = stack.len() - 3;
                    push_copy(stack, v);
                    stack.swap_remove(at);
                    stack.truncate(at + 1);
                }
                _ => break,
            }
            *pc += 1;
            n += 1;
        }
        self.steps += n;
    }

    fn step_frame(&mut self, depth: usize) -> Res<Option<Value>> {
        loop {
            self.steps += 1;
            if self.steps > self.limits.max_steps {
                return self.out_of_steps();
            }
            if self.fatal.is_some() {
                return Err(Value::Empty);
            }
            // (Past 24 realms let go, `gc_after` is 0: one question, part 351.)
            if self.allocs_since_gc > self.gc_after && self.native_depth <= self.gc_base + 1 {
                self.gc();
            }
            let fi = self.frames.len().wrapping_sub(1);
            if let Some(f) = self.frames.get(fi) {
                if f.realm != self.cur_realm {
                    let r = f.realm;
                    self.switch_realm(r);
                }
            }
            self.run_simple();
            let Some(frame) = self.frames.get_mut(fi) else { return Ok(Some(Value::Undefined)) };
            let Some(op) = frame.code.ops.get(frame.pc).copied() else {
                return self.do_return(Value::Undefined, depth);
            };
            let op = op.first();
            frame.pc += 1;
            match op {
                Op::Return => {
                    let v = self.pop();
                    if let Some(r) = self.do_return(v, depth)? {
                        return Ok(Some(r));
                    }
                }
                Op::InitialYield => {
                    if let Some(r) = self.initial_yield(depth)? {
                        return Ok(Some(r));
                    }
                }
                Op::Await => {
                    let v = self.pop();
                    let pc = self.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
                    let p = crate::promise::promise_resolve(self, &pc, v)?;
                    let a = self.frames.last().and_then(|f| f.generator);
                    let (Some(a), Value::Obj(po)) = (a, p) else { return self.type_error("await outside an async function") };
                    let kind = match &self.obj(a).kind {
                        Kind::Generator(gs) => gs.kind,
                        _ => 0,
                    };
                    if kind == 0 {
                        return self.type_error("await outside an async function");
                    }
                    // The caller of an async function gets its promise; an async generator's resumer gets nothing.
                    let out = match self.async_promise(a) {
                        Some(ap) => Value::Obj(ap),
                        None => Value::Undefined,
                    };
                    crate::promise::perform_then(self, po, crate::promise::Handler::Await(a), crate::promise::Handler::Await(a), None);
                    let Some(frame) = self.frames.pop() else { return Ok(Some(Value::Undefined)) };
                    if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(a.0 as usize).and_then(|x| x.as_mut()) {
                        gs.frame = Some(frame);
                        if kind == 1 {
                            gs.state = 1;
                        }
                    }
                    if let Some(r) = self.deliver(out, depth) {
                        return Ok(Some(r));
                    }
                }
                Op::AsyncGenYield => {
                    let v = self.pop();
                    let Some(g) = self.frames.last().and_then(|f| f.generator) else { return self.type_error("yield outside a generator") };
                    self.ag_complete_step(g, 0, v, false)?;
                    let head = match &self.obj(g).kind {
                        Kind::Generator(gs) => gs.queue.first().map(|(m, v, _)| (*m, v.clone())),
                        _ => None,
                    };
                    match head {
                        Some((m, v)) => {
                            // Execution continues without suspending the generator.
                            self.push(v);
                            self.push(Value::Num(m as f64));
                        }
                        None => {
                            let Some(frame) = self.frames.pop() else { return Ok(Some(Value::Undefined)) };
                            if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
                                gs.frame = Some(frame);
                                gs.state = 1;
                            }
                            if let Some(r) = self.deliver(Value::Undefined, depth) {
                                return Ok(Some(r));
                            }
                        }
                    }
                }
                Op::Yield | Op::YieldDelegate => {
                    let v = self.pop();
                    let depth_now = self.frames.len();
                    let v = if matches!(op, Op::Yield) { self.generator_result(v, false, depth_now) } else { v };
                    if let Some(r) = self.suspend_generator(v, depth) {
                        return Ok(Some(r));
                    }
                }
                other => self.exec(other)?,
            }
        }
    }

    /// Delivers the result of a frame that just left the stack to its caller.
    fn deliver(&mut self, v: Value, depth: usize) -> Option<Value> {
        if self.frames.len() <= depth {
            return Some(v);
        }
        if let Some(f) = self.frames.last_mut() {
            f.stack.push(v);
        }
        None
    }

    /// The start of a generator body (after FunctionDeclarationInstantiation): the generator object is
    /// created, the frame is kept in it and the object is returned to the caller.
    fn initial_yield(&mut self, depth: usize) -> Res<Option<Value>> {
        let fo = self.frames.last().and_then(|f| f.func);
        let is_async = fo.is_some_and(|f| matches!(&self.obj(f).kind, Kind::Function(c) if c.template.is_async && !c.template.is_generator));
        if is_async {
            // AsyncFunctionStart: the body goes on now; the caller gets the promise at the first await.
            let pp = self.intr.promise_proto;
            let p = crate::promise::new_promise(self, pp);
            let a = self.alloc(Object::new(None, Kind::Generator(Box::new(GenState { frame: None, state: 2, kind: 1, promise: Some(p), queue: Vec::new() }))));
            if let Some(f) = self.frames.last_mut() {
                f.generator = Some(a);
            }
            return Ok(None);
        }
        let is_async_gen = fo.is_some_and(|f| matches!(&self.obj(f).kind, Kind::Function(c) if c.template.is_async));
        let default = if is_async_gen { self.intr.async_generator_proto } else { self.intr.generator_proto };
        let proto = match fo {
            Some(f) => match self.get(f, &self.keys.prototype.clone())? {
                Value::Obj(p) => Some(p),
                _ => default,
            },
            None => default,
        };
        let Some(mut frame) = self.frames.pop() else { return Ok(Some(Value::Undefined)) };
        let g = self.alloc(Object::new(proto, Kind::Generator(Box::new(GenState { frame: None, state: 0, kind: if is_async_gen { 2 } else { 0 }, promise: None, queue: Vec::new() }))));
        frame.generator = Some(g);
        if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
            gs.frame = Some(frame);
        }
        Ok(self.deliver(Value::Obj(g), depth))
    }

    /// A yield: the frame goes back into its generator object; `v` is the result of the resumption.
    fn suspend_generator(&mut self, v: Value, depth: usize) -> Option<Value> {
        let frame = self.frames.pop()?;
        if let Some(g) = frame.generator {
            if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
                gs.frame = Some(frame);
                gs.state = 1;
            }
        }
        self.deliver(v, depth)
    }

    /// `next()` on a generator for a loop of the engine: the value, or None when it is done. The result object
    /// is not made when the generator itself would make it.
    pub fn generator_step(&mut self, g: &Value) -> Res<Option<Value>> {
        let saved = core::mem::replace(&mut self.direct, (self.frames.len() + 1, 0));
        let r = self.generator_resume(g, Value::Undefined, 0);
        let (_, how) = core::mem::replace(&mut self.direct, saved);
        let v = r?;
        match how {
            1 => return Ok(Some(v)),
            2 => return Ok(None),
            _ => {}
        }
        let Value::Obj(ro) = v else { return self.type_error("Iterator result is not an object") };
        let done = self.get(ro, &self.keys.done.clone())?;
        if self.to_boolean(&done) {
            return Ok(None);
        }
        Ok(Some(self.get(ro, &self.keys.value.clone())?))
    }

    /// The result of a generator's `next`: an iterator result object, or the bare value for `generator_step`.
    fn generator_result(&mut self, v: Value, done: bool, frames: usize) -> Value {
        if self.direct == (frames, 0) {
            self.direct.1 = 1 + done as u8;
            return v;
        }
        self.create_iter_result(v, done)
    }

    /// GeneratorResume / GeneratorResumeAbrupt: `mode` 0 next, 1 throw, 2 return.
    pub fn generator_resume(&mut self, this: &Value, v: Value, mode: u8) -> Res<Value> {
        let g = match this {
            Value::Obj(o) if matches!(&self.obj(*o).kind, Kind::Generator(gs) if gs.kind == 0) => *o,
            _ => return self.type_error("next method called on incompatible receiver"),
        };
        let state = match &self.obj(g).kind {
            Kind::Generator(gs) => gs.state,
            _ => 3,
        };
        let set_state = |vm: &mut Vm, st: u8| {
            if let Some(Object { kind: Kind::Generator(gs), .. }) = vm.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
                gs.state = st;
                if st == 3 {
                    gs.frame = None;
                }
            }
        };
        match (state, mode) {
            (2, _) => return self.type_error("Generator is already running"),
            (3, 0) => return Ok(self.create_iter_result(Value::Undefined, true)),
            (3, 1) => return Err(v),
            (3, _) => return Ok(self.create_iter_result(v, true)),
            (0, 1) => {
                set_state(self, 3);
                return Err(v);
            }
            (0, 2) => {
                set_state(self, 3);
                return Ok(self.create_iter_result(v, true));
            }
            _ => {}
        }
        if self.native_depth > 400 || self.frames.len() as u32 >= self.limits.max_call_depth {
            return self.throw("RangeError", "Maximum call stack size exceeded");
        }
        let frame = match self.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
            Some(Object { kind: Kind::Generator(gs), .. }) => {
                gs.state = 2;
                gs.frame.take()
            }
            _ => None,
        };
        let Some(mut frame) = frame else { return self.type_error("Generator is already running") };
        if state == 1 {
            frame.stack.push(v);
            frame.stack.push(Value::Num(mode as f64));
        }
        let depth = self.frames.len();
        self.frames.push(frame);
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        if r.is_err() {
            let st = match &self.obj(g).kind {
                Kind::Generator(gs) => gs.state,
                _ => 3,
            };
            if st == 2 {
                set_state(self, 3);
            }
        }
        r
    }

    /// The promise of an async function state object (None for generators).
    fn async_promise(&self, a: ObjId) -> Option<ObjId> {
        match &self.obj(a).kind {
            Kind::Generator(gs) if gs.kind == 1 => gs.promise,
            _ => None,
        }
    }

    /// Resumes a suspended async function after an await (a job): `mode` 0 fulfilled, 1 rejected.
    pub fn async_resume(&mut self, a: ObjId, v: Value, mode: u8) -> Res<()> {
        let frame = match self.objects.get_mut(a.0 as usize).and_then(|x| x.as_mut()) {
            Some(Object { kind: Kind::Generator(gs), .. }) if gs.kind != 0 => {
                gs.state = 2;
                gs.frame.take()
            }
            _ => None,
        };
        let Some(mut frame) = frame else { return Ok(()) };
        frame.stack.push(v);
        frame.stack.push(Value::Num(mode as f64));
        let depth = self.frames.len();
        self.frames.push(frame);
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        r.map(|_| ())
    }

    // ------------------------------------------------------------------ async generators (27.6.3)

    /// AsyncGeneratorCompleteStep: settles the first request (`mode` 0 normal, 1 throw).
    pub fn ag_complete_step(&mut self, g: ObjId, mode: u8, v: Value, done: bool) -> Res<()> {
        let req = match self.obj_mut(g) {
            Some(Object { kind: Kind::Generator(gs), .. }) if !gs.queue.is_empty() => Some(gs.queue.remove(0)),
            _ => None,
        };
        let Some((_, _, cap)) = req else { return Ok(()) };
        if mode == 1 {
            self.call(&cap.reject, Value::Undefined, &[v])?;
        } else {
            let r = self.create_iter_result(v, done);
            self.call(&cap.resolve, Value::Undefined, &[r])?;
        }
        Ok(())
    }

    /// The end of an async generator body (AsyncGeneratorStart closure): complete, then drain the queue.
    fn ag_finish(&mut self, g: ObjId, mode: u8, v: Value) -> Res<()> {
        if let Some(Object { kind: Kind::Generator(gs), .. }) = self.obj_mut(g) {
            gs.state = 4;
            gs.frame = None;
        }
        self.ag_complete_step(g, mode, v, true)?;
        self.ag_drain_queue(g)
    }

    /// AsyncGeneratorDrainQueue.
    pub fn ag_drain_queue(&mut self, g: ObjId) -> Res<()> {
        loop {
            let head = match &self.obj(g).kind {
                Kind::Generator(gs) => gs.queue.first().map(|(m, v, _)| (*m, v.clone())),
                _ => None,
            };
            let Some((m, v)) = head else { break };
            if m == 2 {
                return self.ag_await_return(g);
            }
            if m == 1 {
                self.ag_complete_step(g, 1, v, true)?;
            } else {
                self.ag_complete_step(g, 0, Value::Undefined, true)?;
            }
        }
        if let Some(Object { kind: Kind::Generator(gs), .. }) = self.obj_mut(g) {
            gs.state = 3;
        }
        Ok(())
    }

    /// AsyncGeneratorAwaitReturn.
    pub fn ag_await_return(&mut self, g: ObjId) -> Res<()> {
        let v = match &self.obj(g).kind {
            Kind::Generator(gs) => gs.queue.first().map(|(_, v, _)| v.clone()).unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        };
        let pc = self.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
        match crate::promise::promise_resolve(self, &pc, v) {
            Ok(Value::Obj(p)) => {
                crate::promise::perform_then(self, p, crate::promise::Handler::AgReturn(g), crate::promise::Handler::AgReturn(g), None);
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(e) => {
                if self.fatal.is_some() {
                    return Err(e);
                }
                self.ag_complete_step(g, 1, e, true)?;
                self.ag_drain_queue(g)
            }
        }
    }

    /// %AsyncGeneratorPrototype%.next / throw / return (`mode` 0 / 1 / 2).
    pub fn ag_enqueue(&mut self, this: &Value, v: Value, mode: u8) -> Res<Value> {
        let pc = self.intr.promise_ctor.map(Value::Obj).unwrap_or(Value::Undefined);
        let cap = crate::promise::new_capability(self, &pc)?;
        let g = match this {
            Value::Obj(o) if matches!(&self.obj(*o).kind, Kind::Generator(gs) if gs.kind == 2) => *o,
            _ => {
                let e = self.make_error("TypeError", "not an async generator");
                self.call(&cap.reject, Value::Undefined, &[e])?;
                return Ok(cap.promise);
            }
        };
        let mut state = match &self.obj(g).kind {
            Kind::Generator(gs) => gs.state,
            _ => 3,
        };
        if mode == 1 && state == 0 {
            if let Some(Object { kind: Kind::Generator(gs), .. }) = self.obj_mut(g) {
                gs.state = 3;
                gs.frame = None;
            }
            state = 3;
        }
        if state == 3 && mode != 2 {
            if mode == 1 {
                self.call(&cap.reject, Value::Undefined, &[v])?;
            } else {
                let r = self.create_iter_result(Value::Undefined, true);
                self.call(&cap.resolve, Value::Undefined, &[r])?;
            }
            return Ok(cap.promise);
        }
        let promise = cap.promise.clone();
        if let Some(Object { kind: Kind::Generator(gs), .. }) = self.obj_mut(g) {
            gs.queue.push((mode, v.clone(), cap));
        }
        let base = self.roots.len();
        self.roots.push(promise.clone());
        let r = match (state, mode) {
            (0 | 3, 2) => {
                if let Some(Object { kind: Kind::Generator(gs), .. }) = self.obj_mut(g) {
                    gs.state = 4;
                    gs.frame = None;
                }
                self.ag_await_return(g)
            }
            (0, _) | (1, _) => self.ag_resume(g, v, mode, state),
            _ => Ok(()),
        };
        self.roots.truncate(base);
        r?;
        Ok(promise)
    }

    /// AsyncGeneratorResume.
    fn ag_resume(&mut self, g: ObjId, v: Value, mode: u8, state: u8) -> Res<()> {
        if self.native_depth > 400 || self.frames.len() as u32 >= self.limits.max_call_depth {
            return self.throw("RangeError", "Maximum call stack size exceeded");
        }
        let frame = match self.obj_mut(g) {
            Some(Object { kind: Kind::Generator(gs), .. }) => {
                gs.state = 2;
                gs.frame.take()
            }
            _ => None,
        };
        let Some(mut frame) = frame else { return Ok(()) };
        if state == 1 {
            frame.stack.push(v);
            frame.stack.push(Value::Num(mode as f64));
        }
        let depth = self.frames.len();
        self.frames.push(frame);
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        r.map(|_| ())
    }

    /// GetIterator(obj, async): the async iterator and its `next` (CreateAsyncFromSyncIterator if needed).
    pub fn get_async_iterator(&mut self, v: &Value) -> Res<(Value, Value)> {
        let m = self.get_v(v, &PropKey::Sym(self.wk.async_iterator))?;
        if m.is_nullish() {
            let (si, sn) = self.get_iterator(v)?;
            let p = self.intr.async_from_sync_proto;
            let o = self.new_object(p);
            if let Some(obj) = self.obj_mut(o) {
                obj.props.insert(PropKey::from_str("%iter"), Prop::data(si, false, false, false));
                obj.props.insert(PropKey::from_str("%next"), Prop::data(sn, false, false, false));
            }
            let next = self.get(o, &self.keys.next.clone())?;
            return Ok((Value::Obj(o), next));
        }
        if !self.is_callable(&m) {
            return self.type_error("object is not async iterable");
        }
        let it = self.call(&m, v.clone(), &[])?;
        if !matches!(it, Value::Obj(_)) {
            return self.type_error("Result of the Symbol.asyncIterator method is not an object");
        }
        let next = self.get_v(&it, &self.keys.next.clone())?;
        Ok((it, next))
    }

    fn do_return(&mut self, v: Value, depth: usize) -> Res<Option<Value>> {
        // An ordinary call: its frame goes away where it is.
        if self.frames.len() > depth + 1 {
            if let Some(f) = self.frames.last_mut() {
                if f.generator.is_none() && !f.is_construct {
                    let (stack, args, env, fn_env) = (core::mem::take(&mut f.stack), core::mem::take(&mut f.args), f.env, f.fn_env);
                    let free = f.func.is_some() && !f.code.captures;
                    self.frames.truncate(self.frames.len() - 1);
                    if free {
                        self.release_envs(env, fn_env);
                    }
                    self.give_back(stack);
                    self.give_back(args);
                    if let Some(f) = self.frames.last_mut() {
                        f.stack.push(v);
                    }
                    return Ok(None);
                }
            }
        }
        let Some(mut frame) = self.frames.pop() else { return Ok(Some(v)) };
        let mut result = v;
        if let Some(g) = frame.generator {
            if matches!(&self.obj(g).kind, Kind::Generator(gs) if gs.kind == 2) {
                let base = self.roots.len();
                self.roots.push(Value::Obj(g));
                self.roots.push(result.clone());
                let r = self.ag_finish(g, 0, result);
                self.roots.truncate(base);
                r?;
                return Ok(self.deliver(Value::Undefined, depth));
            }
            let promise = self.async_promise(g);
            if let Some(Object { kind: Kind::Generator(gs), .. }) = self.objects.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
                gs.state = 3;
                gs.frame = None;
            }
            match promise {
                Some(p) => {
                    // The frame is gone: keep the value alive while resolving (it may run getters).
                    let base = self.roots.len();
                    self.roots.push(result.clone());
                    self.roots.push(Value::Obj(p));
                    let r = crate::promise::resolve_promise(self, p, result);
                    self.roots.truncate(base);
                    r?;
                    result = Value::Obj(p);
                }
                None => {
                    let depth_now = self.frames.len() + 1;
                    result = self.generator_result(result, true, depth_now)
                }
            }
        }
        if frame.is_construct {
            if !matches!(result, Value::Obj(_)) {
                // The callee's context is gone: errors below belong to the caller's realm.
                if let Some(r) = self.frames.last().map(|f| f.realm) {
                    self.switch_realm(r);
                }
                // Base: the created object. Derived: `this` from the environment (after super()).
                let this = match frame.construct_this.take() {
                    Some(t) => t,
                    None => {
                        if !result.is_undefined() {
                            return self.type_error("Derived constructors may only return object or undefined");
                        }
                        let t2 = self.env(frame.fn_env).and_then(|e| e.slots.first().cloned()).unwrap_or(Value::Undefined);
                        if matches!(t2, Value::Empty) {
                            return self.throw("ReferenceError", "Must call super constructor in derived class before accessing 'this' or returning from derived constructor");
                        }
                        t2
                    }
                };
                result = this;
            }
        }
        self.recycle(frame);
        if self.frames.len() <= depth {
            return Ok(Some(result));
        }
        if let Some(f) = self.frames.last_mut() {
            f.stack.push(result);
        }
        Ok(None)
    }

    fn pop(&mut self) -> Value {
        self.frames.last_mut().and_then(|f| f.stack.pop()).unwrap_or(Value::Undefined)
    }

    /// Pushes onto the running frame's operand stack (for native helpers of instructions).
    pub fn push_value(&mut self, v: Value) {
        self.push(v);
    }

    fn push(&mut self, v: Value) {
        if let Some(f) = self.frames.last_mut() {
            f.stack.push(v);
        }
    }

    fn peek(&self, n: usize) -> Value {
        self.frames.last().and_then(|f| f.stack.len().checked_sub(n + 1).and_then(|i| f.stack.get(i).cloned())).unwrap_or(Value::Undefined)
    }

    fn cur_env(&self) -> EnvId {
        self.frames.last().map(|f| f.env).unwrap_or(self.global_env)
    }

    fn code(&self) -> Rc<Code> {
        match self.frames.last() {
            Some(f) => f.code.clone(),
            None => Rc::new(Code { ops: Vec::new(), consts: Vec::new(), globals: Vec::new(), funcs: Vec::new(), scopes: Vec::new(), templates: Vec::new(), fn_scope: 0, captures: true, needs_args: true, hints: Vec::new(), marks: Vec::new(), src: Rc::default() }),
        }
    }

    fn konst(&self, i: u32) -> Value {
        self.frames.last().and_then(|f| f.code.consts.get(i as usize).cloned()).unwrap_or(Value::Undefined)
    }

    fn kname(&self, i: u32) -> JsStr {
        match self.konst(i) {
            Value::Str(s) => s,
            _ => JsStr::from_str(""),
        }
    }

    fn jump(&mut self, t: u32) {
        if let Some(f) = self.frames.last_mut() {
            f.pc = t as usize;
        }
    }

    fn get_slot(&self, hops: u32, slot: u32) -> Value {
        let e = self.env_at(self.cur_env(), hops);
        self.env(e).and_then(|x| x.slots.get(slot as usize).cloned()).unwrap_or(Value::Undefined)
    }

    fn set_slot(&mut self, hops: u32, slot: u32, v: Value) {
        let e = self.env_at(self.cur_env(), hops);
        if let Some(en) = self.env_mut(e) {
            let s = slot as usize;
            if s >= en.slots.len() {
                en.slots.resize(s + 1, Value::Undefined);
            }
            en.slots[s] = v;
        }
    }

    fn hidden(&self, code: u32) -> Value {
        self.get_slot(code >> 24, code & 0xFF_FFFF)
    }

    fn set_hidden(&mut self, code: u32, v: Value) {
        self.set_slot(code >> 24, code & 0xFF_FFFF, v)
    }

    fn exec(&mut self, op: Op) -> Res<()> {
        match op {
            // Only their first instruction is run here (`step_frame`).
            Op::LocalLocalBin { .. } | Op::LocalNumBin { .. } | Op::LocalLocalElem { .. } | Op::LocalProp { .. } | Op::LocalStep { .. } => return self.exec(op.first()),
            Op::NumBin { .. } | Op::GlobalNumBin { .. } | Op::ClearLocal { .. } | Op::GlobalStep { .. } | Op::Method(_) | Op::LocalMethod { .. } | Op::GlobalCallee { .. } => return self.exec(op.first()),
            Op::Undef => self.push(Value::Undefined),
            Op::Null => self.push(Value::Null),
            Op::True => self.push(Value::Bool(true)),
            Op::False => self.push(Value::Bool(false)),
            Op::Empty => self.push(Value::Empty),
            Op::Num(n) => self.push(Value::Num(n)),
            Op::Const(i) => {
                let v = self.konst(i);
                self.push(v);
            }
            Op::Pop => {
                self.pop();
            }
            Op::Dup => {
                let v = self.peek(0);
                self.push(v);
            }
            Op::Dup2 => {
                let a = self.peek(1);
                let b = self.peek(0);
                self.push(a);
                self.push(b);
            }
            Op::Swap => {
                let b = self.pop();
                let a = self.pop();
                self.push(b);
                self.push(a);
            }
            Op::Rot3 => {
                let c = self.pop();
                let b = self.pop();
                let a = self.pop();
                self.push(c);
                self.push(a);
                self.push(b);
            }
            Op::Rot5 => {
                let e = self.pop();
                let d = self.pop();
                let c = self.pop();
                let b = self.pop();
                let a = self.pop();
                self.push(e);
                self.push(a);
                self.push(b);
                self.push(c);
                self.push(d);
            }
            Op::Dup3 => {
                let c = self.peek(0);
                let b = self.peek(1);
                let a = self.peek(2);
                self.push(a);
                self.push(b);
                self.push(c);
            }
            Op::SuperBase => {
                let f = self.pop();
                let home = match f {
                    Value::Obj(fo) => match &self.obj(fo).kind {
                        Kind::Function(c) => c.home(),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(h) = home else { return self.type_error("'super' keyword unexpected here") };
                let base = match self.obj(h).proto {
                    Some(p) => Value::Obj(p),
                    None => Value::Null,
                };
                self.push(base);
            }
            Op::SuperGetBase => {
                let base = self.pop();
                let k = self.pop();
                let this = self.pop();
                let key = self.to_property_key(&k)?;
                let Value::Obj(p) = base else { return self.type_error("Cannot read properties of null (super)") };
                let v = self.get_with_receiver(p, &key, this)?;
                self.push(v);
            }
            Op::SuperSetBase { strict } => {
                let v = self.pop();
                let base = self.pop();
                let k = self.pop();
                let this = self.pop();
                let key = self.to_property_key(&k)?;
                let Value::Obj(p) = base else { return self.type_error("Cannot set properties of null (super)") };
                let ok = self.set(p, key, v.clone(), this)?;
                if !ok && strict {
                    return self.type_error("Cannot assign to read only property");
                }
                self.push(v);
            }
            Op::Rot4 => {
                let d = self.pop();
                let c = self.pop();
                let b = self.pop();
                let a = self.pop();
                self.push(d);
                self.push(a);
                self.push(b);
                self.push(c);
            }
            Op::GetLocal { hops, slot, name } => {
                let v = self.get_slot(hops, slot);
                if matches!(v, Value::Empty) {
                    let n = self.kname(name).to_rust();
                    return self.throw("ReferenceError", &alloc::format!("Cannot access '{n}' before initialization"));
                }
                self.push(v);
            }
            Op::GetImport { hops, slot, name } => {
                let v = self.get_slot(hops, slot);
                let n = self.kname(name).to_rust();
                let v = crate::module::deref(self, v, &n)?;
                self.push(v);
            }
            Op::ImportMeta(m) => {
                let v = crate::module::import_meta(self, m);
                self.push(v);
            }
            Op::DynImport { referrer, has_opts, phase } => {
                let opts = if has_opts { Some(self.pop()) } else { None };
                let spec = self.pop();
                let r = if referrer == u32::MAX {
                    String::from(&*self.running_name())
                } else {
                    match self.konst(referrer) {
                        Value::Str(s) => s.to_rust(),
                        _ => String::from(&*self.running_name()),
                    }
                };
                let p = crate::module::dynamic_import(self, r, spec, opts, phase)?;
                self.push(p);
            }
            Op::GetLocalRaw { hops, slot } => {
                let v = self.get_slot(hops, slot);
                self.push(v);
            }
            Op::SetLocal { hops, slot, name, kind } => {
                let cur = self.get_slot(hops, slot);
                if matches!(cur, Value::Empty) {
                    let n = self.kname(name).to_rust();
                    return self.throw("ReferenceError", &alloc::format!("Cannot access '{n}' before initialization"));
                }
                match kind {
                    1 => return self.type_error("Assignment to constant variable."),
                    2 => {}
                    _ => {
                        let v = self.peek(0);
                        self.set_slot(hops, slot, v);
                    }
                }
            }
            Op::InitLocal { hops, slot } => {
                let v = self.pop();
                self.set_slot(hops, slot, v);
            }
            Op::GetName(n) => {
                let name = self.kname(n);
                let env = self.cur_env();
                match self.lookup_name(env, &name)? {
                    Some(v) => self.push(v),
                    None => return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust())),
                }
            }
            Op::GetGlobal { name: n, strict } => {
                if let Some(v) = self.global_fast_get(n) {
                    self.push(v);
                    return Ok(());
                }
                let name = self.kname(n);
                let b = self.resolve_global(&name)?;
                match self.get_binding(b, &name, strict)? {
                    Some(v) => self.push(v),
                    None => return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust())),
                }
                self.global_learn(n);
            }
            Op::SetGlobal { name: n, strict } => {
                let v = self.peek(0);
                if self.global_fast_set(n, &v) {
                    return Ok(());
                }
                let name = self.kname(n);
                let b = self.resolve_global(&name)?;
                self.put_binding(b, &name, v, strict)?;
                self.global_learn(n);
            }
            Op::ResolveGlobal(n) => {
                let b = match self.frames.last().and_then(|f| f.code.globals.get(n as usize)).map(|c| c.get()) {
                    Some(GlobalPlace::Lex(_)) => Binding::GlobalLex,
                    _ if self.global_fast_get(n).is_some() => Binding::Obj(self.global),
                    _ => {
                        let name = self.kname(n);
                        self.global_learn(n);
                        self.resolve_global(&name)?
                    }
                };
                self.push(b.to_value());
            }
            Op::GetNameStrict(n) => {
                let name = self.kname(n);
                let env = self.cur_env();
                let b = self.resolve_binding(env, &name)?;
                match self.get_binding(b, &name, true)? {
                    Some(v) => self.push(v),
                    None => return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust())),
                }
            }
            Op::SetName { name, strict } => {
                let name = self.kname(name);
                let v = self.peek(0);
                let env = self.cur_env();
                self.assign_name(env, &name, v, strict)?;
            }
            Op::TypeofName(n) => {
                let name = self.kname(n);
                let env = self.cur_env();
                let i = match self.lookup_name(env, &name)? {
                    Some(v) => self.type_index(&v),
                    None => 0,
                };
                let t = match self.type_names.get(i) {
                    Some(t) => t.clone(),
                    None => self.atoms.get("undefined"),
                };
                self.push(Value::Str(t));
            }
            Op::DeleteName(n) => {
                let name = self.kname(n);
                let env = self.cur_env();
                let b = self.resolve_binding(env, &name)?;
                let r = self.delete_binding(b, &name)?;
                self.push(Value::Bool(r));
            }
            Op::CheckGlobalLex(n) => {
                let name = self.kname(n);
                if self.global_lex.contains_key(&name) {
                    return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                }
                let g = self.global;
                if self.get_own_property(g, &PropKey::Str(name.clone())).is_some_and(|d| d.configurable == Some(false)) {
                    return self.throw("SyntaxError", &alloc::format!("Cannot redeclare restricted global property '{}'", name.to_rust()));
                }
            }
            Op::CheckGlobalVarName(n) => {
                let name = self.kname(n);
                if self.global_lex.contains_key(&name) {
                    return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                }
            }
            Op::CheckGlobalFn(n) => {
                let name = self.kname(n);
                if !self.can_declare_global_fn(&name) {
                    return self.type_error(&alloc::format!("Cannot declare global function '{}'", name.to_rust()));
                }
            }
            Op::CheckGlobalVar(n) => {
                let name = self.kname(n);
                if !self.can_declare_global_var(&name) {
                    return self.type_error(&alloc::format!("Cannot declare global variable '{}'", name.to_rust()));
                }
            }
            Op::AnnexBDeclare { name, declared, eval } => {
                let name = self.kname(name);
                let ok = self.annex_b_declare(&name, declared, eval)?;
                self.push(Value::Bool(ok));
            }
            Op::AnnexBSetVar(n) => {
                let v = self.pop();
                let name = self.kname(n);
                self.annex_b_set_var(&name, v)?;
            }
            Op::EvalCheckVar { name, in_params } => {
                let name = self.kname(name);
                self.eval_check_var(&name, in_params)?;
            }
            Op::EvalCheckGlobalFn(n) | Op::EvalCheckGlobalVar(n) => {
                let name = self.kname(n);
                if self.eval_var_env_is_global() {
                    let ok = if matches!(op, Op::EvalCheckGlobalFn(_)) { self.can_declare_global_fn(&name) } else { self.can_declare_global_var(&name) };
                    if !ok {
                        return self.type_error(&alloc::format!("Cannot declare global binding '{}'", name.to_rust()));
                    }
                }
            }
            Op::DeclareGlobalVar(n) => {
                let name = self.kname(n);
                let k = PropKey::Str(name);
                let g = self.global;
                if self.get_own_property(g, &k).is_none() {
                    self.define_own_property(g, k, Desc::data(Value::Undefined, true, true, false))?;
                }
            }
            Op::DeclareGlobalFn(n) => {
                let f = self.pop();
                let name = self.kname(n);
                let k = PropKey::Str(name);
                let g = self.global;
                let existing = self.get_own_property(g, &k);
                let d = match existing {
                    Some(e) if e.configurable == Some(false) => Desc { value: Some(f), ..Desc::default() },
                    _ => Desc::data(f, true, true, false),
                };
                if !self.define_own_property(g, k, d)? {
                    return self.type_error("Cannot redefine global function");
                }
            }
            Op::DeclareGlobalLex { name, is_const } => {
                let name = self.kname(name);
                if self.global_lex.contains_key(&name) {
                    return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                }
                let g = self.global;
                if let Some(d) = self.get_own_property(g, &PropKey::Str(name.clone())) {
                    if d.configurable == Some(false) {
                        return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                    }
                }
                self.global_lex.insert(name, (Value::Empty, is_const));
            }
            Op::InitGlobalLex(n) => {
                let v = self.pop();
                let name = self.kname(n);
                match self.global_lex.get(&name).cloned() {
                    Some((_, c)) => {
                        self.global_lex.insert(name, (v, c));
                    }
                    None => {
                        let env = self.cur_env();
                        self.assign_name(env, &name, v, false)?;
                    }
                }
            }
            Op::GetProp(n) | Op::GetPropKeep(n) if self.getter_call(n, matches!(op, Op::GetPropKeep(_)))? => {}
            Op::GetProp(n) => {
                let o = self.pop();
                let k = PropKey::Str(self.kname(n));
                let v = self.get_v(&o, &k)?;
                self.push(v);
            }
            Op::GetPropKeep(n) => {
                let o = self.peek(0);
                let k = PropKey::Str(self.kname(n));
                let v = self.get_v(&o, &k)?;
                self.push(v);
            }
            Op::SetProp { name, strict } => {
                let v = self.pop();
                let o = self.pop();
                let k = PropKey::Str(self.kname(name));
                self.put(&o, k, v.clone(), strict)?;
                self.push(v);
            }
            Op::GetElem => {
                let kv = self.pop();
                let o = self.pop();
                if let (Value::Obj(oo), Value::Num(n)) = (&o, &kv) {
                    if let Some(v) = self.fast_get_elem(*oo, *n) {
                        self.push(v);
                        return Ok(());
                    }
                }
                if o.is_nullish() {
                    return self.no_base(&o.clone(), &kv, false);
                }
                let k = self.to_property_key(&kv)?;
                let v = self.get_v(&o, &k)?;
                self.push(v);
            }
            Op::GetElemKeep => {
                let kv = self.pop();
                let o = self.peek(0);
                if o.is_nullish() {
                    return self.no_base(&o.clone(), &kv, false);
                }
                if let (Value::Obj(oo), Value::Num(n)) = (&o, &kv) {
                    if let Some(v) = self.fast_get_elem(*oo, *n) {
                        self.push(kv);
                        self.push(v);
                        return Ok(());
                    }
                }
                let k = self.to_property_key(&kv)?;
                self.push(k.to_value());
                let v = self.get_v(&o, &k)?;
                self.push(v);
            }
            Op::SetElem { strict } => {
                let v = self.pop();
                let kv = self.pop();
                let o = self.pop();
                if let (Value::Obj(oo), Value::Num(n)) = (&o, &kv) {
                    if self.fast_set_elem(*oo, *n, &v)? {
                        self.push(v);
                        return Ok(());
                    }
                }
                if o.is_nullish() {
                    return self.no_base(&o, &kv, true);
                }
                let k = self.to_property_key(&kv)?;
                self.put(&o, k, v.clone(), strict)?;
                self.push(v);
            }
            Op::DeleteProp { name, strict } => {
                let o = self.pop();
                let oo = self.to_object(&o)?;
                let k = PropKey::Str(self.kname(name));
                let r = self.delete(oo, &k)?;
                if !r && strict {
                    return self.not_deleted(&o, &k);
                }
                self.push(Value::Bool(r));
            }
            Op::DeleteElem { strict } => {
                let kv = self.pop();
                let o = self.pop();
                let oo = self.to_object(&o)?;
                let k = self.to_property_key(&kv)?;
                let r = self.delete(oo, &k)?;
                if !r && strict {
                    return self.not_deleted(&o, &k);
                }
                self.push(Value::Bool(r));
            }
            Op::Call(argc) => {
                let n = argc as usize;
                if self.fast_call(n, false)? || self.native_call(n)? {
                    return Ok(());
                }
                let args = self.pop_args(n);
                let this = self.pop();
                let callee = self.pop();
                self.call_value(callee, this, args)?;
            }
            Op::TailCall(argc) => {
                let n = argc as usize;
                // Replacing the frame matters only when calls go deep; an ordinary call (a `Return` follows) is cheaper.
                if self.frames.len() < 100 && (self.fast_call(n, false)? || self.native_call(n)?) {
                    return Ok(());
                }
                let args = self.pop_args(n);
                let this = self.pop();
                let callee = self.pop();
                self.tail_call_value(callee, this, args)?;
            }
            Op::CallSpread => {
                let arr = self.pop();
                let this = self.pop();
                let callee = self.pop();
                let args = self.array_to_vec(&arr)?;
                self.call_value(callee, this, args)?;
            }
            Op::New(argc) => {
                let n = argc as usize;
                if self.fast_call(n, true)? {
                    return Ok(());
                }
                let args = self.pop_args(n);
                let callee = self.pop();
                self.new_value(callee, args)?;
            }
            Op::NewSpread => {
                let arr = self.pop();
                let callee = self.pop();
                let args = self.array_to_vec(&arr)?;
                self.new_value(callee, args)?;
            }
            Op::Throw => {
                let v = self.pop();
                if !matches!(&v, Value::Obj(o) if matches!(self.obj(*o).kind, Kind::Error(_))) {
                    self.last_throw = self.trace_here(1);
                }
                return Err(v);
            }
            Op::Jump(t) => self.jump(t),
            Op::JumpIfFalse(t) => {
                let v = self.pop();
                if !self.to_boolean(&v) {
                    self.jump(t);
                }
            }
            Op::JumpIfTrue(t) => {
                let v = self.pop();
                if self.to_boolean(&v) {
                    self.jump(t);
                }
            }
            Op::JumpIfFalseKeep(t) => {
                if !self.to_boolean(&self.peek(0)) {
                    self.jump(t);
                } else {
                    self.pop();
                }
            }
            Op::JumpIfTrueKeep(t) => {
                if self.to_boolean(&self.peek(0)) {
                    self.jump(t);
                } else {
                    self.pop();
                }
            }
            Op::JumpIfNotNullishKeep(t) => {
                if !self.peek(0).is_nullish() {
                    self.jump(t);
                } else {
                    self.pop();
                }
            }
            Op::JumpIfNullishUndef(t) => {
                if self.peek(0).is_nullish() {
                    self.pop();
                    self.push(Value::Undefined);
                    self.jump(t);
                }
            }
            Op::Bin(op) => {
                if let Some(f) = self.frames.last_mut() {
                    if let [.., Value::Num(a), Value::Num(b)] = f.stack.as_slice() {
                        if let Some(r) = number_op(op, *a, *b) {
                            f.stack.pop();
                            if let Some(top) = f.stack.last_mut() {
                                *top = r;
                            }
                            return Ok(());
                        }
                    }
                }
                let b = self.pop();
                let a = self.pop();
                let r = self.binary(op, a, b)?;
                self.push(r);
            }
            Op::Unary(op) => {
                let v = self.pop();
                let r = self.unary(op, v)?;
                self.push(r);
            }
            Op::Inc | Op::Dec => {
                if let Some(Value::Num(n)) = self.frames.last_mut().and_then(|f| f.stack.last_mut()) {
                    *n += if matches!(op, Op::Inc) { 1.0 } else { -1.0 };
                    return Ok(());
                }
                let v = self.pop();
                let inc = matches!(op, Op::Inc);
                let r = match v {
                    Value::BigInt(b) => {
                        let one = crate::bigint::BigInt::from_i64(1);
                        Value::BigInt(Rc::new(if inc { b.add(&one) } else { b.sub(&one) }))
                    }
                    other => {
                        let n = self.to_number(&other)?;
                        Value::Num(if inc { n + 1.0 } else { n - 1.0 })
                    }
                };
                self.push(r);
            }
            Op::ToNumeric => {
                if matches!(self.frames.last().and_then(|f| f.stack.last()), Some(Value::Num(_))) {
                    return Ok(());
                }
                let v = self.pop();
                let r = self.to_numeric(&v)?;
                self.push(r);
            }
            Op::ToPropertyKey => {
                let v = self.pop();
                let k = self.to_property_key(&v)?;
                self.push(k.to_value());
            }
            Op::ToStr => {
                let v = self.pop();
                let s = self.to_string(&v)?;
                self.push(Value::Str(s));
            }
            Op::TypeOf => {
                let v = self.pop();
                let i = self.type_index(&v);
                let t = match self.type_names.get(i) {
                    Some(t) => t.clone(),
                    None => self.atoms.get(self.type_of(&v)),
                };
                self.push(Value::Str(t));
            }
            Op::NewObject(n) => {
                let o = self.plain_object();
                if n > 0 {
                    if let Some(obj) = self.obj_mut(o) {
                        obj.props.reserve(n as usize);
                    }
                }
                self.push(Value::Obj(o));
            }
            Op::NewArray => {
                let a = self.new_array(Vec::new());
                self.push(Value::Obj(a));
            }
            Op::ArrayPush => {
                let v = self.pop();
                let a = self.peek(0);
                if let Value::Obj(ao) = a {
                    if let Err(v) = self.push_literal(ao, v) {
                        let len = self.array_len(ao);
                        if !self.fast_set_elem(ao, len, &v)? {
                            self.create_data(ao, PropKey::index(len as u32), v)?;
                        }
                    }
                }
            }
            Op::ArrayHole => {
                let a = self.peek(0);
                if let Value::Obj(ao) = a {
                    let len = self.array_len(ao);
                    let kl = self.k_length.clone();
                    if let Some(o) = self.obj_mut(ao) {
                        put_array_len(o, &kl, len + 1.0);
                    }
                }
            }
            Op::ArraySpread => {
                let src = self.pop();
                let a = self.peek(0);
                let items = self.iterate_to_vec(&src)?;
                if let Value::Obj(ao) = a {
                    for v in items {
                        // As for `[a, b]` (`ArrayPush`): the fast ways when the array is a plain one (parts 341, 342).
                        if let Err(v) = self.push_literal(ao, v) {
                            let len = self.array_len(ao);
                            if !self.fast_set_elem(ao, len, &v)? {
                                self.create_data(ao, PropKey::index(len as u32), v)?;
                            }
                        }
                    }
                }
            }
            Op::DefineField(n) => {
                let v = self.pop();
                let o = self.peek(0);
                if let Value::Obj(oo) = o {
                    let k = PropKey::Str(self.kname(n));
                    if let Err((k, v)) = self.put_field(oo, k, v) {
                        self.create_data(oo, k, v)?;
                    }
                }
            }
            Op::DefineFieldElem => {
                let v = self.pop();
                let kv = self.pop();
                let o = self.peek(0);
                if let Value::Obj(oo) = o {
                    let k = self.to_property_key(&kv)?;
                    if let Err((k, v)) = self.put_field(oo, k, v) {
                        self.create_data(oo, k, v)?;
                    }
                }
            }
            Op::DefineGetter(n) | Op::DefineSetter(n) => {
                let f = self.pop();
                let o = self.peek(0);
                let k = PropKey::Str(self.kname(n));
                self.define_accessor(&o, k, f, matches!(op, Op::DefineGetter(_)))?;
            }
            Op::DefineGetterElem | Op::DefineSetterElem => {
                let f = self.pop();
                let kv = self.pop();
                let o = self.peek(0);
                let k = self.to_property_key(&kv)?;
                self.define_accessor(&o, k, f, matches!(op, Op::DefineGetterElem))?;
            }
            Op::CopyDataProps => {
                let src = self.pop();
                let t = self.peek(0);
                if let Value::Obj(to) = t {
                    self.copy_data_properties(to, &src, &[])?;
                }
            }
            Op::CopyDataPropsExcept => {
                let ex = self.pop();
                let src = self.pop();
                let t = self.peek(0);
                let excluded = self.array_to_vec(&ex)?;
                let mut keys = Vec::new();
                for e in excluded {
                    keys.push(self.to_property_key(&e)?);
                }
                if let Value::Obj(to) = t {
                    self.copy_data_properties(to, &src, &keys)?;
                }
            }
            Op::SetProtoLit => {
                let p = self.pop();
                let o = self.peek(0);
                if let Value::Obj(oo) = o {
                    match p {
                        Value::Obj(po) => {
                            self.set_prototype_of(oo, Some(po));
                        }
                        Value::Null => {
                            self.set_prototype_of(oo, None);
                        }
                        _ => {}
                    }
                }
            }
            Op::Closure(i) => {
                let code = self.code();
                let Some(t) = code.funcs.get(i as usize).cloned() else { return self.type_error("bad function") };
                let env = self.cur_env();
                let f = self.make_closure(&t, env);
                self.push(Value::Obj(f));
            }
            Op::SetHome => {
                let f = self.peek(0);
                let o = self.peek(1);
                self.set_home(&f, &o);
            }
            Op::SetHome2 => {
                let f = self.peek(0);
                let o = self.peek(2);
                self.set_home(&f, &o);
            }
            Op::SetFnName(prefix) => {
                let f = self.peek(0);
                let k = self.peek(1);
                if let Value::Obj(fo) = f {
                    let mut name = match &k {
                        Value::Sym(s) => match self.symbols.get(s.0 as usize).and_then(|i| i.description.clone()) {
                            Some(d) => JsStr::from_str("[").concat(&d).concat(&JsStr::from_str("]")),
                            None => JsStr::from_str(""),
                        },
                        other => self.to_string(other)?,
                    };
                    if prefix == 1 || prefix == 2 {
                        // "get " / "set " and the key, found again when short (part 302).
                        let p: &[u16; 4] = if prefix == 1 { &[103, 101, 116, 32] } else { &[115, 101, 116, 32] };
                        let k = name.units();
                        name = if k.len() <= 15 {
                            let mut buf = [0u16; 19];
                            buf[..4].copy_from_slice(p);
                            buf[4..4 + k.len()].copy_from_slice(k);
                            self.piece(&buf[..4 + k.len()])
                        } else {
                            JsStr::from_slice(p).concat(&name)
                        };
                    }
                    let kn = self.keys.name.clone();
                    match self.obj_mut(fo) {
                        // Still bare: the name waits in the rare part (part 309).
                        Some(Object { bare, kind: Kind::Function(c), .. }) if *bare != 0 => {
                            c.name = Some(name);
                        }
                        Some(o) => {
                            o.props.insert(kn, Prop::data(Value::Str(name), false, false, true));
                        }
                        None => {}
                    }
                }
            }
            Op::PushEnv(i) => {
                let code = self.code();
                let info = code.scopes.get(i as usize).cloned();
                let n = info.as_ref().map(|s| s.nslots).unwrap_or(0);
                let cur = self.cur_env();
                let e = self.alloc_env(Some(cur), n, info);
                if let Some(f) = self.frames.last_mut() {
                    f.env = e;
                }
            }
            Op::PopEnv => {
                let cur = self.cur_env();
                let p = self.env(cur).and_then(|e| e.parent).unwrap_or(cur);
                if let Some(f) = self.frames.last_mut() {
                    f.env = p;
                }
            }
            Op::FreeEnv => {
                let cur = self.cur_env();
                let p = self.release_env(cur);
                if let (Some(f), Some(p)) = (self.frames.last_mut(), p) {
                    f.env = p;
                }
            }
            Op::CopyEnv => {
                let cur = self.cur_env();
                let (parent, slots, scope) = match self.env(cur) {
                    Some(e) => (e.parent, e.slots.clone(), e.scope.clone()),
                    None => return Ok(()),
                };
                let e = self.alloc_env(parent, 0, scope);
                if let Some(en) = self.env_mut(e) {
                    en.slots = slots;
                }
                if let Some(f) = self.frames.last_mut() {
                    f.env = e;
                }
            }
            Op::PushWith => {
                let v = self.pop();
                let o = self.to_object(&v)?;
                let cur = self.cur_env();
                let e = self.alloc_env(Some(cur), 0, None);
                if let Some(en) = self.env_mut(e) {
                    en.with_obj = Some(o);
                }
                if let Some(f) = self.frames.last_mut() {
                    f.env = e;
                }
            }
            Op::PushHandler(pc) => {
                if let Some(f) = self.frames.last_mut() {
                    let h = Handler { pc, stack: f.stack.len(), env: f.env };
                    f.handlers.push(h);
                }
            }
            Op::PopHandler => {
                if let Some(f) = self.frames.last_mut() {
                    f.handlers.pop();
                }
            }
            Op::This { hops } => {
                let v = self.get_slot(hops, 0);
                if matches!(v, Value::Empty) {
                    return self.throw("ReferenceError", "Must call super constructor in derived class before accessing 'this' or returning from derived constructor");
                }
                self.push(v);
            }
            Op::GlobalThis => {
                let g = self.outer;
                self.push(Value::Obj(g));
            }
            Op::NewTarget { hops } => {
                let v = self.get_slot(hops, 1);
                self.push(v);
            }
            Op::GetIterator => {
                let v = self.pop();
                let (it, next) = self.get_iterator(&v)?;
                self.push(it);
                self.push(next);
            }
            Op::IterStep { it, exit } => {
                let iter = self.hidden(it);
                let next = self.hidden(it + 1);
                match self.iter_step(&iter, &next)? {
                    Some(v) => self.push(v),
                    None => self.jump(exit),
                }
            }
            Op::IterNextOrUndef { it } => {
                let done = self.hidden(it + 2).truthy();
                if done {
                    self.push(Value::Undefined);
                } else {
                    let iter = self.hidden(it);
                    let next = self.hidden(it + 1);
                    self.set_hidden(it + 2, Value::Bool(true));
                    match self.iter_step(&iter, &next)? {
                        Some(v) => {
                            self.set_hidden(it + 2, Value::Bool(false));
                            self.push(v)
                        }
                        None => self.push(Value::Undefined),
                    }
                }
            }
            Op::IterRest { it } => {
                let mut items = Vec::new();
                if !self.hidden(it + 2).truthy() {
                    let iter = self.hidden(it);
                    let next = self.hidden(it + 1);
                    self.set_hidden(it + 2, Value::Bool(true));
                    while let Some(v) = self.iter_step(&iter, &next)? {
                        items.push(v);
                    }
                }
                let a = self.new_array(items);
                self.push(Value::Obj(a));
            }
            Op::IterClose { it } => {
                if !self.hidden(it + 2).truthy() {
                    let iter = self.hidden(it);
                    self.set_hidden(it + 2, Value::Bool(true));
                    self.iter_close(&iter)?;
                }
            }
            Op::DisposeNew { slot } => {
                let o = self.alloc(Object::new(None, Kind::DisposeStack(Vec::new())));
                self.set_hidden(slot, Value::Obj(o));
            }
            Op::DisposeAdd { slot, is_async: true } => {
                let v = self.frames.last().and_then(|f| f.stack.last().cloned()).unwrap_or(Value::Undefined);
                let m = if v.is_nullish() {
                    Value::Undefined
                } else {
                    let Value::Obj(o) = v else { return self.type_error("await using declarations need an object with a [Symbol.asyncDispose] or [Symbol.dispose] method") };
                    let m = crate::disposable::async_dispose_method(self, o)?;
                    if m.is_undefined() {
                        return self.type_error("await using declarations need an object with a [Symbol.asyncDispose] or [Symbol.dispose] method");
                    }
                    m
                };
                if let Value::Obj(st) = self.hidden(slot) {
                    if let Some(Object { kind: Kind::DisposeStack(list), .. }) = self.obj_mut(st) {
                        list.push((v, m, true));
                    }
                }
            }
            Op::DisposeAsyncStep { slot, end } => {
                if crate::disposable::async_step(self, slot_obj(&self.hidden(slot)))? {
                    self.jump(end);
                }
            }
            Op::DisposeAsyncError { slot } => {
                let e = self.pop();
                crate::disposable::async_error(self, slot_obj(&self.hidden(slot)), e);
            }
            Op::DisposeAsyncEnd { slot } => {
                if let Some(e) = crate::disposable::async_end(self, slot_obj(&self.hidden(slot))) {
                    return Err(e);
                }
            }
            Op::DisposeAdd { slot, is_async: false } => {
                let v = self.frames.last().and_then(|f| f.stack.last().cloned()).unwrap_or(Value::Undefined);
                if !v.is_nullish() {
                    let Value::Obj(o) = v else { return self.type_error("using declarations need an object with a [Symbol.dispose] method") };
                    let m = self.get(o, &PropKey::Sym(self.wk.dispose))?;
                    if m.is_nullish() {
                        return self.type_error("using declarations need an object with a [Symbol.dispose] method");
                    }
                    if !self.is_callable(&m) {
                        return self.type_error("[Symbol.dispose] is not a function");
                    }
                    if let Value::Obj(st) = self.hidden(slot) {
                        if let Some(Object { kind: Kind::DisposeStack(list), .. }) = self.obj_mut(st) {
                            list.push((v, m, false));
                        }
                    }
                }
            }
            Op::Dispose { slot } => {
                let st = self.hidden(slot);
                self.dispose_resources(&st, None)?;
            }
            Op::DisposeThrow { slot } => {
                let exc = self.pop();
                let st = self.hidden(slot);
                self.dispose_resources(&st, Some(exc))?;
            }
            Op::IterCloseThrow { it } => {
                let exc = self.pop();
                if !self.hidden(it + 2).truthy() {
                    let iter = self.hidden(it);
                    self.set_hidden(it + 2, Value::Bool(true));
                    let _ = self.iter_close(&iter);
                    if self.fatal.is_some() {
                        return Err(Value::Empty);
                    }
                }
                return Err(exc);
            }
            Op::ForInStart => {
                let v = self.pop();
                let en = if v.is_nullish() {
                    let p = self.intr.object_proto;
                    let dummy = self.new_object(p);
                    self.alloc(Object::new(None, Kind::ForIn { keys: Vec::new(), obj: dummy, next: 0 }))
                } else {
                    let o = self.to_object(&v)?;
                    let keys = self.for_in_keys(o)?;
                    self.alloc(Object::new(None, Kind::ForIn { keys, obj: o, next: 0 }))
                };
                self.push(Value::Obj(en));
            }
            Op::ForInNext { slot, exit } => {
                let en = self.hidden(slot);
                let Value::Obj(eo) = en else {
                    self.jump(exit);
                    return Ok(());
                };
                loop {
                    let (k, obj) = match &mut self.obj_mut(eo).map(|o| &mut o.kind) {
                        Some(Kind::ForIn { keys, obj, next }) => {
                            match keys.get(*next as usize) {
                                None => (None, *obj),
                                Some(k) => {
                                    *next += 1;
                                    (Some(k.clone()), *obj)
                                }
                            }
                        }
                        _ => (None, ObjId(0)),
                    };
                    match k {
                        None => {
                            self.jump(exit);
                            break;
                        }
                        Some(k) => {
                            // Skip keys deleted during the enumeration.
                            if self.has_property(obj, &k)? {
                                self.push(k.to_value());
                                break;
                            }
                        }
                    }
                }
            }
            Op::RequireObjectCoercible => {
                if self.peek(0).is_nullish() {
                    return self.nothing_to_take();
                }
            }
            Op::RegExpLit(b, f) => {
                let (Value::Str(body), Value::Str(flags)) = (self.konst(b), self.konst(f)) else { return self.type_error("bad regular expression literal") };
                let r = crate::regexp_builtins::literal(self, &body, &flags)?;
                self.push(r);
            }
            Op::TemplateObject(i) => {
                let code = self.code();
                let key = Rc::as_ptr(&code) as usize ^ ((i as usize) << 48);
                if let Some((_, o)) = self.template_cache.iter().find(|(k, _)| *k == key) {
                    let o = *o;
                    self.push(Value::Obj(o));
                } else {
                    let Some(t) = code.templates.get(i as usize).cloned() else { return self.type_error("bad template") };
                    let cooked: Vec<Value> = t.cooked.iter().map(|c| match c {
                        Some(s) => Value::Str(JsStr::from_slice(s)),
                        None => Value::Undefined,
                    }).collect();
                    let raw: Vec<Value> = t.raw.iter().map(|s| Value::Str(JsStr::from_slice(s))).collect();
                    let ro = self.new_array(raw);
                    self.freeze(ro);
                    let co = self.new_array(cooked);
                    if let Some(o) = self.obj_mut(co) {
                        o.props.insert(PropKey::from_str("raw"), Prop::data(Value::Obj(ro), false, false, false));
                    }
                    self.freeze(co);
                    self.template_cache.push((key, co));
                    self.push(Value::Obj(co));
                }
            }
            Op::Arguments => {
                let args = self.frames.last().map(|f| f.args.clone()).unwrap_or_default();
                let func = self.frames.last().and_then(|f| f.func);
                let strict = match func.map(|f| &self.obj(f).kind) {
                    Some(Kind::Function(c)) => c.template.strict || !c.template.simple_params,
                    _ => true,
                };
                let a = self.make_arguments(args.clone(), func, strict);
                if !strict {
                    // Map each index to its parameter's slot (the last parameter of a name wins).
                    let names: Vec<String> = match func.map(|f| &self.obj(f).kind) {
                        Some(Kind::Function(c)) => c.template.ast.params.iter().map(|p| match &p.pattern {
                            crate::ast::Pattern::Ident(n) => n.clone(),
                            _ => String::new(),
                        }).collect(),
                        _ => Vec::new(),
                    };
                    let n = names.len().min(args.len());
                    let mut map = vec![None; n];
                    let mut seen: Vec<&String> = Vec::new();
                    for i in (0..n).rev() {
                        if !seen.contains(&&names[i]) {
                            seen.push(&names[i]);
                            map[i] = Some(3 + i as u32);
                        }
                    }
                    let env = self.frames.last().map(|f| f.fn_env).unwrap_or(self.global_env);
                    if let Some(o) = self.obj_mut(a) {
                        o.kind = Kind::MappedArguments { env, map };
                    }
                }
                self.push(Value::Obj(a));
            }
            Op::GetArg(i) => {
                let v = self.frames.last().and_then(|f| f.args.get(i as usize).cloned()).unwrap_or(Value::Undefined);
                self.push(v);
            }
            Op::ArgCount => {
                let n = self.frames.last().map_or(0, |f| f.argc);
                self.push(Value::Num(n as f64));
            }
            Op::RestArgs(i) => {
                let v: Vec<Value> = self.frames.last().map(|f| f.args.iter().skip(i as usize).cloned().collect()).unwrap_or_default();
                let a = self.new_array(v);
                self.push(Value::Obj(a));
            }
            Op::ThrowRef(k) => {
                let m = self.kname(k).to_rust();
                return self.throw("ReferenceError", &m);
            }
            Op::SuperGet => {
                let f = self.pop();
                let k = self.pop();
                let this = self.pop();
                let home = match f {
                    Value::Obj(fo) => match &self.obj(fo).kind {
                        Kind::Function(c) => c.home(),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(h) = home else { return self.type_error("'super' keyword unexpected here") };
                let key = self.to_property_key(&k)?;
                let v = match self.obj(h).proto {
                    Some(p) => self.get_with_receiver(p, &key, this)?,
                    None => return self.type_error("super: no prototype"),
                };
                self.push(v);
            }
            Op::SuperSet { strict } => {
                let f = self.pop();
                let v = self.pop();
                let k = self.pop();
                let this = self.pop();
                let home = match f {
                    Value::Obj(fo) => match &self.obj(fo).kind {
                        Kind::Function(c) => c.home(),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(h) = home else { return self.type_error("'super' keyword unexpected here") };
                let key = self.to_property_key(&k)?;
                let ok = match self.obj(h).proto {
                    Some(p) => self.set(p, key, v.clone(), this)?,
                    None => return self.type_error("super: no prototype"),
                };
                if !ok && strict {
                    return self.type_error("Cannot assign to read only property");
                }
                self.push(v);
            }
            Op::CallEval { argc, flags } => {
                let n = argc as usize;
                let args = self.pop_args(n);
                let this = self.pop();
                let callee = self.pop();
                if callee.as_obj().is_some() && callee.as_obj() == self.intr.eval {
                    self.direct_eval(args, flags & !TAIL_EVAL)?;
                } else if flags & TAIL_EVAL != 0 {
                    self.tail_call_value(callee, this, args)?;
                } else {
                    self.call_value(callee, this, args)?;
                }
            }
            Op::CallEvalSpread { flags } => {
                let arr = self.pop();
                let this = self.pop();
                let callee = self.pop();
                let args = self.array_to_vec(&arr)?;
                if callee.as_obj().is_some() && callee.as_obj() == self.intr.eval {
                    self.direct_eval(args, flags)?;
                } else {
                    self.call_value(callee, this, args)?;
                }
            }
            Op::DeclareEvalVar(n) | Op::DeclareEvalFn(n) => {
                let name = self.kname(n);
                let is_fn = matches!(op, Op::DeclareEvalFn(_));
                let value = if is_fn { Some(self.pop()) } else { None };
                self.declare_eval_binding(name, value)?;
            }
            Op::ThisDynamic | Op::NewTargetDynamic | Op::FnDynamic => {
                let slot = match op {
                    Op::ThisDynamic => 0,
                    Op::NewTargetDynamic => 1,
                    _ => 2,
                };
                let mut cur = Some(self.cur_env());
                let mut found = None;
                while let Some(e) = cur {
                    let Some(en) = self.env(e) else { break };
                    if en.scope.as_ref().is_some_and(|s| s.has_this) {
                        found = Some(en.slots.get(slot).cloned().unwrap_or(Value::Undefined));
                        break;
                    }
                    cur = en.parent;
                }
                let v = match (found, slot) {
                    (Some(v), _) => v,
                    (None, 0) => Value::Obj(self.outer),
                    (None, _) => Value::Undefined,
                };
                if slot == 0 && matches!(v, Value::Empty) {
                    return self.throw("ReferenceError", "Must call super constructor in derived class before accessing 'this' or returning from derived constructor");
                }
                self.push(v);
            }
            Op::ResolveRef(n) => {
                let name = self.kname(n);
                let env = self.cur_env();
                let b = self.resolve_binding(env, &name)?;
                self.push(b.to_value());
            }
            Op::RefThis => {
                let r = self.pop();
                let t = match Binding::from_value(&r) {
                    Binding::Obj(o) if o != self.global => Value::Obj(o),
                    _ => Value::Undefined,
                };
                self.push(t);
            }
            Op::GetNameRef { name: n, strict } => {
                let b = Binding::from_value(&self.peek(0));
                if b == Binding::GlobalLex || b == Binding::Obj(self.global) {
                    if let Some(v) = self.global_fast_get(n) {
                        self.push(v);
                        return Ok(());
                    }
                }
                let name = self.kname(n);
                let v = match self.get_binding(b, &name, strict)? {
                    Some(v) => v,
                    None => return self.throw("ReferenceError", &alloc::format!("{} is not defined", name.to_rust())),
                };
                self.push(v);
            }
            Op::SetNameRef { name, strict } => {
                let v = self.pop();
                let r = self.pop();
                let b = Binding::from_value(&r);
                if (b == Binding::GlobalLex || b == Binding::Obj(self.global)) && self.global_fast_set(name, &v) {
                    self.push(v);
                    return Ok(());
                }
                let name = self.kname(name);
                self.put_binding(Binding::from_value(&r), &name, v.clone(), strict)?;
                self.push(v);
            }
            Op::Debugger | Op::Nop => {}
            Op::GetAsyncIterator => {
                let v = self.pop();
                let (it, next) = self.get_async_iterator(&v)?;
                self.push(it);
                self.push(next);
            }
            Op::AgAwaitIfReturn { skip } => {
                let mode = self.peek(0);
                if matches!(mode, Value::Num(m) if m == 2.0) {
                    self.pop();
                } else {
                    self.jump(skip);
                }
            }
            Op::AsyncYieldStarCall { it, ret_await, close_await } => {
                let iter = self.hidden(it);
                let next = self.hidden(it + 1);
                let received = self.hidden(it + 2);
                let mode = match self.hidden(it + 3) {
                    Value::Num(m) => m as u8,
                    _ => 0,
                };
                match mode {
                    0 => {
                        let r = self.call(&next, iter, &[received])?;
                        self.push(r);
                    }
                    1 => {
                        let m = self.get_method(&iter, "throw")?;
                        if m.is_undefined() {
                            let rm = self.get_method(&iter, "return")?;
                            if rm.is_undefined() {
                                return self.type_error("The iterator does not provide a 'throw' method");
                            }
                            let r = self.call(&rm, iter, &[])?;
                            self.push(r);
                            self.jump(close_await);
                        } else {
                            let r = self.call(&m, iter, &[received])?;
                            self.push(r);
                        }
                    }
                    _ => {
                        let m = self.get_method(&iter, "return")?;
                        if m.is_undefined() {
                            self.push(received);
                            self.jump(ret_await);
                        } else {
                            let r = self.call(&m, iter, &[received])?;
                            self.push(r);
                        }
                    }
                }
            }
            Op::AsyncYieldStarResult { it, exit, ret } => {
                let inner = self.pop();
                let mode = match self.hidden(it + 3) {
                    Value::Num(m) => m as u8,
                    _ => 0,
                };
                let Value::Obj(io) = inner else { return self.type_error("Iterator result is not an object") };
                let done = self.get(io, &self.keys.done.clone())?;
                let v = self.get(io, &self.keys.value.clone())?;
                self.push(v);
                if self.to_boolean(&done) {
                    self.jump(if mode == 2 { ret } else { exit });
                }
            }
            Op::AsyncYieldStarCloseCheck => {
                let r = self.pop();
                if !matches!(r, Value::Obj(_)) {
                    return self.type_error("Iterator result is not an object");
                }
                return self.type_error("The iterator does not provide a 'throw' method");
            }
            Op::AsyncIterNext { it } => {
                let iter = self.hidden(it);
                let next = self.hidden(it + 1);
                let r = self.call(&next, iter, &[])?;
                self.push(r);
            }
            Op::AsyncIterResult { it, exit } => {
                let r = self.pop();
                let Value::Obj(ro) = r else { return self.type_error("Iterator result is not an object") };
                let done = self.get(ro, &self.keys.done.clone())?;
                if self.to_boolean(&done) {
                    self.set_hidden(it + 2, Value::Bool(true));
                    self.jump(exit);
                } else {
                    let v = self.get(ro, &self.keys.value.clone())?;
                    self.push(v);
                }
            }
            Op::AsyncIterReturn { it, skip } => {
                if self.hidden(it + 2).truthy() {
                    self.jump(skip);
                    return Ok(());
                }
                self.set_hidden(it + 2, Value::Bool(true));
                let iter = self.hidden(it);
                let m = self.get_method(&iter, "return")?;
                if m.is_undefined() {
                    self.jump(skip);
                } else {
                    let r = self.call(&m, iter, &[])?;
                    self.push(r);
                }
            }
            Op::AsyncIterCheckObj => {
                let r = self.pop();
                if !matches!(r, Value::Obj(_)) {
                    return self.type_error("Iterator result is not an object");
                }
            }
            Op::AsyncIterReturnThrow { it, skip } => {
                if self.hidden(it + 2).truthy() {
                    self.jump(skip);
                    return Ok(());
                }
                self.set_hidden(it + 2, Value::Bool(true));
                let iter = self.hidden(it);
                let r = match self.get_method(&iter, "return") {
                    Ok(m) if !m.is_undefined() => self.call(&m, iter, &[]),
                    Ok(_) => {
                        self.jump(skip);
                        return Ok(());
                    }
                    Err(e) => Err(e),
                };
                match r {
                    Ok(v) => self.push(v),
                    Err(e) => {
                        if self.fatal.is_some() {
                            return Err(e);
                        }
                        self.jump(skip);
                    }
                }
            }
            Op::GenResume { ret } => {
                let mode = self.pop();
                let v = self.pop();
                match mode {
                    Value::Num(m) if m == 1.0 => return Err(v),
                    Value::Num(m) if m == 2.0 => {
                        self.push(v);
                        self.jump(ret);
                    }
                    _ => self.push(v),
                }
            }
            Op::YieldStarStep { it, exit, ret } => {
                let iter = self.hidden(it);
                let next = self.hidden(it + 1);
                let received = self.hidden(it + 2);
                let mode = match self.hidden(it + 3) {
                    Value::Num(m) => m as u8,
                    _ => 0,
                };
                let inner = match mode {
                    0 => self.call(&next, iter.clone(), &[received])?,
                    1 => {
                        let m = self.get_method(&iter, "throw")?;
                        if m.is_undefined() {
                            self.iter_close(&iter)?;
                            return self.type_error("The iterator does not provide a 'throw' method");
                        }
                        self.call(&m, iter.clone(), &[received])?
                    }
                    _ => {
                        let m = self.get_method(&iter, "return")?;
                        if m.is_undefined() {
                            self.push(received);
                            self.jump(ret);
                            return Ok(());
                        }
                        self.call(&m, iter.clone(), &[received])?
                    }
                };
                let Value::Obj(io) = inner else { return self.type_error("Iterator result is not an object") };
                let done = self.get(io, &self.keys.done.clone())?;
                if self.to_boolean(&done) {
                    let v = self.get(io, &self.keys.value.clone())?;
                    self.push(v);
                    self.jump(if mode == 2 { ret } else { exit });
                } else {
                    self.push(inner);
                }
            }
            Op::MakeClass { has_heritage, name, name_from_stack, proto_n, static_n } => {
                let ctor = self.pop();
                let heritage = if has_heritage { Some(self.pop()) } else { None };
                let name_v = if name_from_stack { self.peek(0) } else { self.konst(name) };
                self.make_class(ctor, heritage, name_v, (proto_n, static_n))?;
            }
            Op::DefineMethod { name, kind } => {
                let f = self.pop();
                let o = self.peek(0);
                let k = PropKey::Str(self.kname(name));
                self.define_method(&o, k, f, kind)?;
            }
            Op::DefineMethodElem { kind } => {
                let f = self.pop();
                let k = self.pop();
                let o = self.peek(0);
                let k = self.to_property_key(&k)?;
                self.define_method(&o, k, f, kind)?;
            }
            Op::AddField { kind, is_static } => {
                let init = self.pop();
                let key = self.pop();
                let proto = self.peek(0);
                let fc = self.peek(1);
                let home = if is_static { fc.clone() } else { proto };
                if let Value::Obj(io) = init {
                    self.set_home(&init, &home);
                    if let Some(Object { kind: Kind::Function(c), .. }) = self.objects.get_mut(io.0 as usize).and_then(|x| x.as_mut()) {
                        c.set_field_key(key.clone());
                    }
                }
                let def = FieldDef { key, init: init.as_obj(), setter: None, kind, is_static };
                self.push_field_def(&fc, def);
            }
            Op::AddPrivateMethod { hops, slot, kind, is_static } => {
                let f = self.pop();
                let proto = self.peek(0);
                let fc = self.peek(1);
                let home = if is_static { fc.clone() } else { proto };
                self.set_home(&f, &home);
                let pn = self.get_slot(hops, slot);
                let Value::Obj(fco) = fc else { return Ok(()) };
                if let Some(Object { kind: Kind::Function(c), .. }) = self.objects.get_mut(fco.0 as usize).and_then(|x| x.as_mut()) {
                    let fo = f.as_obj();
                    if kind == 0 {
                        c.fields_mut().push(FieldDef { key: pn, init: fo, setter: None, kind: 2, is_static });
                    } else {
                        let existing = c.fields_mut().iter_mut().find(|d| d.kind == 3 && d.is_static == is_static && matches!((&d.key, &pn), (Value::Sym(a), Value::Sym(b)) if a == b));
                        let d = match existing {
                            Some(d) => d,
                            None => {
                                c.fields_mut().push(FieldDef { key: pn, init: None, setter: None, kind: 3, is_static });
                                match c.fields_mut().last_mut() {
                                    Some(d) => d,
                                    None => return Ok(()),
                                }
                            }
                        };
                        if kind == 1 {
                            d.init = fo;
                        } else {
                            d.setter = fo;
                        }
                    }
                }
            }
            Op::FinishClass => {
                let f = self.peek(0);
                self.finish_class(&f)?;
            }
            Op::InitFields => {
                let this = self.get_slot(0, 0);
                let f = self.get_slot(0, 2);
                self.initialize_instance_elements(&this, &f)?;
            }
            Op::FieldKey => {
                let fo = self.frames.last().and_then(|f| f.func);
                let k = match fo.map(|o| &self.obj(o).kind) {
                    Some(Kind::Function(c)) => c.field_key(),
                    _ => Value::Undefined,
                };
                self.push(k);
            }
            Op::GetSuperCtor => {
                let f = self.pop();
                let p = match f {
                    Value::Obj(o) => match self.obj(o).proto {
                        Some(p) => Value::Obj(p),
                        None => Value::Null,
                    },
                    _ => Value::Null,
                };
                self.push(p);
            }
            Op::SuperCall { argc, hops } => {
                let n = argc as usize;
                let mut args = Vec::with_capacity(n);
                for _ in 0..n {
                    args.push(self.pop());
                }
                args.reverse();
                let func = self.pop();
                let r = self.super_call(func, args, hops)?;
                self.push(r);
            }
            Op::SuperCallSpread { hops } => {
                let arr = self.pop();
                let func = self.pop();
                let args = self.array_to_vec(&arr)?;
                let r = self.super_call(func, args, hops)?;
                self.push(r);
            }
            Op::SuperCallDefault => {
                let f = self.get_slot(0, 2);
                let func = match f {
                    Value::Obj(o) => match self.obj(o).proto {
                        Some(p) => Value::Obj(p),
                        None => Value::Null,
                    },
                    _ => Value::Null,
                };
                let args = self.frames.last().map(|f| f.args.clone()).unwrap_or_default();
                let r = self.super_call(func, args, 0)?;
                self.push(r);
            }
            Op::NewPrivateName { hops, slot, name, kind } => {
                let d = self.kname(name);
                let id = self.new_symbol(Some(d));
                if let Some(si) = self.symbols.get_mut(id.0 as usize) {
                    si.private = kind;
                }
                self.set_slot(hops, slot, Value::Sym(id));
            }
            Op::GetPrivate { hops, slot, keep } => {
                let o = self.pop();
                let pn = self.private_name(hops, slot);
                let v = self.private_get(&o, &pn)?;
                if keep {
                    self.push(o);
                }
                self.push(v);
            }
            Op::SetPrivate { hops, slot } => {
                let v = self.pop();
                let o = self.pop();
                let pn = self.private_name(hops, slot);
                self.private_set(&o, &pn, v.clone())?;
                self.push(v);
            }
            Op::HasPrivate { hops, slot } => {
                let o = self.pop();
                let pn = self.private_name(hops, slot);
                let Value::Obj(oo) = o else { return self.type_error("Cannot use 'in' operator to search for a private field in a non-object") };
                let Value::Sym(p) = pn else { return self.type_error("bad private name") };
                let found = self.obj(oo).private.iter().any(|(n, _)| *n == p);
                self.push(Value::Bool(found));
            }
            other => {
                let what = match other {
                    Op::Yield | Op::YieldDelegate | Op::Await | Op::InitialYield => "generators / async",
                    _ => "operation",
                };
                return self.fatal(JsError::Unsupported(what.into()));
            }
        }
        Ok(())
    }

    /// PerformEval for a direct call: compiles the code in the caller's context and pushes its frame.
    fn direct_eval(&mut self, args: Vec<Value>, flags: u32) -> Res<()> {
        let x = args.into_iter().next().unwrap_or(Value::Undefined);
        let (src, given) = match x {
            Value::Str(s) => (s, Vec::new()),
            x => match self.code_of(&x)? {
                Some(s) => (s, alloc::vec![Value::str("eval"), x]),
                None => {
                    self.push(x);
                    return Ok(());
                }
            },
        };
        self.may_compile(&src, &given)?;
        let ctx = crate::parser::EvalCtx {
            strict: flags & 1 != 0,
            new_target: flags & 4 != 0,
            super_prop: flags & 8 != 0,
            super_call: flags & 16 != 0,
            no_arguments: flags & 32 != 0,
        };
        let privates = self.visible_private_names();
        let prog = match crate::parser::parse_eval_privates(src.units(), ctx, self.limits.max_nesting, privates) {
            Ok(p) => p,
            Err(e) if e.unsupported => return self.fatal(JsError::Unsupported(e.msg)),
            Err(e) => return self.throw("SyntaxError", &e.msg),
        };
        prog.text.called(&self.running_name());
        prog.text.tag.set(self.running_tag());
        prog.text.evaluated.set(true);
        prog.text.find_source_url();
        let global = flags & 2 != 0 && !prog.strict;
        let code = match crate::compiler::Compiler::new().compile_eval(&prog, global, flags & 64 != 0) {
            Ok(c) => c,
            Err(e) if e.0.starts_with('!') => return self.throw("SyntaxError", &e.0[1..]),
            Err(e) => return self.fatal(JsError::Unsupported(e.0)),
        };
        let info = code.scopes.first().cloned();
        let n = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let cur = self.cur_env();
        let env = self.alloc_env(Some(cur), n, info);
        if self.frames.len() as u32 >= self.limits.max_call_depth {
            return self.throw("RangeError", "Maximum call stack size exceeded");
        }
        self.frames.push(Frame { code, pc: 0, stack: Vec::new(), env, func: None, args: Vec::new(), argc: 0, handlers: Vec::new(), construct_this: None, is_construct: false, fn_env: env, generator: None, realm: self.cur_realm });
        Ok(())
    }

    /// HostEnsureCanCompileStrings: the prelude may forbid it in this realm (it throws). `given` = what it is for ("eval",
    /// "Function") and the values it was made of, when they are not just the text.
    pub fn may_compile(&mut self, text: &JsStr, given: &[Value]) -> Res<()> {
        match self.guards.get(&self.global).copied() {
            None => Ok(()),
            Some(None) => self.throw("EvalError", "The page is gone"),
            Some(Some(f)) => {
                let mut args = alloc::vec![Value::Str(text.clone())];
                args.extend_from_slice(given);
                self.call(&Value::Obj(f), Value::Undefined, &args).map(|_| ())
            }
        }
    }

    /// HostGetCodeForEval: an object that the host takes for the text of a program (a `TrustedScript`).
    pub fn code_of(&mut self, x: &Value) -> Res<Option<JsStr>> {
        let (Value::Obj(_), Some(Some(f))) = (x, self.guards.get(&self.global).copied()) else { return Ok(None) };
        match self.call(&Value::Obj(f), Value::Undefined, &[x.clone(), Value::str("code")])? {
            Value::Str(s) => Ok(Some(s)),
            _ => Ok(None),
        }
    }

    /// The same for a module of WebAssembly: the prelude's function is called with undefined and "wasm".
    pub fn may_compile_wasm(&mut self) -> Res<()> {
        match self.guards.get(&self.global).copied() {
            Some(Some(f)) => self.call(&Value::Obj(f), Value::Undefined, &[Value::Undefined, Value::str("wasm")]).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// Indirect eval and other global code from a string (the Function constructor): runs to completion.
    pub fn eval_global(&mut self, text: impl Into<crate::lexer::Source>, strict: bool) -> Res<Value> {
        let ctx = crate::parser::EvalCtx { strict, ..Default::default() };
        let prog = match crate::parser::parse_eval(text, ctx, self.limits.max_nesting) {
            Ok(p) => p,
            Err(e) if e.unsupported => return self.fatal(JsError::Unsupported(e.msg)),
            Err(e) => return self.throw("SyntaxError", &e.msg),
        };
        prog.text.called(&self.running_name());
        prog.text.tag.set(self.running_tag());
        prog.text.evaluated.set(true);
        prog.text.find_source_url();
        let global = !prog.strict;
        let code = match crate::compiler::Compiler::new().compile_eval(&prog, global, false) {
            Ok(c) => c,
            Err(e) => return self.fatal(JsError::Unsupported(e.0)),
        };
        let info = code.scopes.first().cloned();
        let n = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let genv = self.global_env;
        let env = self.alloc_env(Some(genv), n, info);
        let depth = self.frames.len();
        self.frames.push(Frame { code, pc: 0, stack: Vec::new(), env, func: None, args: Vec::new(), argc: 0, handlers: Vec::new(), construct_this: None, is_construct: false, fn_env: env, generator: None, realm: self.cur_realm });
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        r
    }

    /// `eval_global(text, true)` of one of the engine's own scripts, read and translated only the first time
    /// (part 303); each realm runs the same code in its own global environment.
    pub fn eval_own(&mut self, text: &'static str) -> Res<Value> {
        let code = match self.own_code.iter().find(|(t, _)| core::ptr::eq(*t, text)) {
            Some((_, c)) => c.clone(),
            None => {
                let ctx = crate::parser::EvalCtx { strict: true, ..Default::default() };
                let prog = match crate::parser::parse_eval(text, ctx, self.limits.max_nesting) {
                    Ok(p) => p,
                    Err(e) if e.unsupported => return self.fatal(JsError::Unsupported(e.msg)),
                    Err(e) => return self.throw("SyntaxError", &e.msg),
                };
                prog.text.evaluated.set(true);
                let code = match crate::compiler::Compiler::new().compile_eval(&prog, false, false) {
                    Ok(c) => c,
                    Err(e) => return self.fatal(JsError::Unsupported(e.0)),
                };
                self.own_code.push((text, code.clone()));
                code
            }
        };
        let info = code.scopes.first().cloned();
        let n = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let genv = self.global_env;
        let env = self.alloc_env(Some(genv), n, info);
        let depth = self.frames.len();
        self.frames.push(Frame { code, pc: 0, stack: Vec::new(), env, func: None, args: Vec::new(), argc: 0, handlers: Vec::new(), construct_this: None, is_construct: false, fn_env: env, generator: None, realm: self.cur_realm });
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        r
    }

    /// Runs `text` as a new Script (global declarations), from native code; returns its completion value.
    pub fn eval_script_text(&mut self, text: impl Into<crate::lexer::Source>) -> Res<Value> {
        let prog = match crate::parser::parse_program(text, false, self.limits.max_nesting) {
            Ok(p) => p,
            Err(e) if e.unsupported => return self.fatal(JsError::Unsupported(e.msg)),
            Err(e) => return self.throw("SyntaxError", &e.msg),
        };
        prog.text.called(&self.running_name());
        prog.text.tag.set(self.running_tag());
        prog.text.evaluated.set(true);
        prog.text.find_source_url();
        self.run_program(&prog)
    }

    /// Runs a parsed Script from native code.
    fn run_program(&mut self, prog: &crate::ast::Program) -> Res<Value> {
        let code = match crate::compiler::Compiler::new().compile_script(prog, true) {
            Ok(c) => c,
            Err(e) => return self.fatal(JsError::Unsupported(e.0)),
        };
        let info = code.scopes.first().cloned();
        let n = info.as_ref().map(|i| i.nslots).unwrap_or(0);
        let genv = self.global_env;
        let env = self.alloc_env(Some(genv), n, info);
        let depth = self.frames.len();
        self.frames.push(Frame { code, pc: 0, stack: Vec::new(), env, func: None, args: Vec::new(), argc: 0, handlers: Vec::new(), construct_this: None, is_construct: false, fn_env: env, generator: None, realm: self.cur_realm });
        self.native_depth += 1;
        let r = self.run(depth);
        self.native_depth -= 1;
        r
    }

    /// A `var` or function declared by sloppy direct eval code, in the nearest var scope.
    fn can_declare_global_fn(&self, name: &JsStr) -> bool {
        let g = self.global;
        match self.get_own_property(g, &PropKey::Str(name.clone())) {
            None => self.obj(g).extensible,
            Some(d) if d.configurable == Some(true) => true,
            Some(d) => !d.is_accessor() && d.writable == Some(true) && d.enumerable == Some(true),
        }
    }

    fn can_declare_global_var(&self, name: &JsStr) -> bool {
        let g = self.global;
        self.get_own_property(g, &PropKey::Str(name.clone())).is_some() || self.obj(g).extensible
    }

    /// Whether the running eval code's variable environment is the global one (no function scope around it).
    fn eval_var_env_is_global(&self) -> bool {
        let mut cur = self.env(self.cur_env()).and_then(|e| e.parent);
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            if en.scope.as_ref().is_some_and(|s| s.var_scope) {
                return false;
            }
            cur = en.parent;
        }
        true
    }

    /// EvalDeclarationInstantiation step 3: a `var` in sloppy eval may not hoist over a lexical binding between
    /// the eval and its variable environment (Annex B.3.4: simple catch parameters excepted).
    fn eval_check_var(&mut self, name: &JsStr, in_params: bool) -> Res<()> {
        use crate::compiler::BKind;
        let mut cur = self.env(self.cur_env()).and_then(|e| e.parent);
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            let parent = en.parent;
            if en.with_obj.is_none() {
                if let Some(sc) = &en.scope {
                    let found = sc.names.iter().find(|(n, k, _)| n == name && *k != BKind::Hidden).map(|x| x.1);
                    if sc.var_scope {
                        let clash = match found {
                            Some(BKind::Let | BKind::Const) => true,
                            Some(_) => in_params && ((sc.has_this && name.to_rust() == "arguments") || matches!(found, Some(BKind::Param))),
                            None => false,
                        };
                        if clash {
                            return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                        }
                        return Ok(());
                    }
                    if matches!(found, Some(k) if k != BKind::CatchParam && k != BKind::SelfName) {
                        return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
                    }
                }
            }
            cur = parent;
        }
        if self.global_lex.contains_key(name) {
            return self.throw("SyntaxError", &alloc::format!("Identifier '{}' has already been declared", name.to_rust()));
        }
        Ok(())
    }

    /// Annex B.3.3.2 (script) / B.3.3.3 (sloppy eval): whether a block function `name` gets a var binding in
    /// the variable environment; creates it when needed (`declared` = already declared by a var / function).
    fn annex_b_declare(&mut self, name: &JsStr, declared: bool, eval: bool) -> Res<bool> {
        use crate::compiler::BKind;
        let mut cur = self.env(self.cur_env()).and_then(|e| e.parent);
        let mut var_env = None;
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            let parent = en.parent;
            if en.with_obj.is_none() {
                if let Some(sc) = &en.scope {
                    if sc.var_scope {
                        var_env = Some(e);
                        break;
                    }
                    if sc.names.iter().any(|(n, k, _)| n == name && *k != BKind::Hidden && *k != BKind::CatchParam) {
                        return Ok(false);
                    }
                }
            }
            cur = parent;
        }
        match var_env {
            Some(e) => {
                if !declared {
                    let has = self.env(e).is_some_and(|en| {
                        en.scope.as_ref().is_some_and(|sc| sc.names.iter().any(|(n, k, _)| n == name && *k != BKind::Hidden))
                            || en.extra.iter().any(|(n, _)| n == name)
                    });
                    if !has {
                        if let Some(en) = self.env_mut(e) {
                            en.extra.push((name.clone(), Value::Undefined));
                        }
                    }
                }
                Ok(true)
            }
            None => {
                if self.global_lex.contains_key(name) || !self.can_declare_global_var(name) {
                    return Ok(false);
                }
                if !declared {
                    let g = self.global;
                    let k = PropKey::Str(name.clone());
                    if self.get_own_property(g, &k).is_none() {
                        self.define_own_property(g, k, Desc::data(Value::Undefined, true, true, eval))?;
                    }
                }
                Ok(true)
            }
        }
    }

    /// Stores a block function's value in the variable environment's binding (Annex B.3.3).
    fn annex_b_set_var(&mut self, name: &JsStr, v: Value) -> Res<()> {
        let mut cur = Some(self.cur_env());
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            let parent = en.parent;
            if en.with_obj.is_none() && en.scope.as_ref().is_some_and(|s| s.var_scope) {
                let slot = en.scope.as_ref().and_then(|sc| sc.names.iter().find(|(n, k, _)| n == name && *k != crate::compiler::BKind::Hidden).map(|x| x.2 as usize));
                if let Some(en) = self.env_mut(e) {
                    match slot {
                        Some(s) => {
                            if let Some(x) = en.slots.get_mut(s) {
                                *x = v;
                            }
                        }
                        None => match en.extra.iter_mut().find(|(n, _)| n == name) {
                            Some(x) => x.1 = v,
                            None => en.extra.push((name.clone(), v)),
                        },
                    }
                }
                return Ok(());
            }
            cur = parent;
        }
        let g = self.global;
        self.put(&Value::Obj(g), PropKey::Str(name.clone()), v, false)
    }

    fn declare_eval_binding(&mut self, name: JsStr, value: Option<Value>) -> Res<()> {
        let mut cur = Some(self.cur_env());
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            let parent = en.parent;
            if en.scope.as_ref().is_some_and(|s| s.var_scope) {
                let sc = en.scope.clone();
                if let Some(sc) = sc {
                    if let Some((_, _, slot)) = sc.names.iter().find(|(n, k, _)| *n == name && *k != crate::compiler::BKind::Hidden) {
                        if let Some(v) = value {
                            if let Some(en) = self.env_mut(e) {
                                if let Some(s) = en.slots.get_mut(*slot as usize) {
                                    *s = v;
                                }
                            }
                        }
                        return Ok(());
                    }
                }
                if let Some(en) = self.env_mut(e) {
                    match en.extra.iter_mut().find(|(n, _)| *n == name) {
                        Some(x) => {
                            if let Some(v) = value {
                                x.1 = v;
                            }
                        }
                        None => en.extra.push((name, value.unwrap_or(Value::Undefined))),
                    }
                }
                return Ok(());
            }
            cur = parent;
        }
        // No function scope: the global object.
        let g = self.global;
        let k = PropKey::Str(name);
        match value {
            Some(v) => {
                let existing = self.get_own_property(g, &k);
                let d = match existing {
                    Some(e) if e.configurable == Some(false) => Desc { value: Some(v), ..Desc::default() },
                    _ => Desc::data(v, true, true, true),
                };
                self.define_or_throw(g, k, d)?;
            }
            None => {
                if self.get_own_property(g, &k).is_none() {
                    self.define_own_property(g, k, Desc::data(Value::Undefined, true, true, true))?;
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ classes (15.7)

    /// ClassDefinitionEvaluation steps for the constructor: [[Prototype]]s, `prototype`, `constructor`, name.
    /// Pushes F and the prototype object.
    /// `sizes`: how many methods the body puts on the prototype and on the constructor (part 339).
    fn make_class(&mut self, ctor: Value, heritage: Option<Value>, name: Value, sizes: (u8, u8)) -> Res<()> {
        let Value::Obj(f) = ctor else { return self.type_error("bad class constructor") };
        let (proto_parent, ctor_parent) = match heritage.clone() {
            None => (self.intr.object_proto, self.intr.function_proto),
            Some(Value::Null) => (None, self.intr.function_proto),
            Some(h) => {
                if !self.is_constructor(&h) {
                    return self.bad_parent(&h);
                }
                let Value::Obj(ho) = h else { return self.type_error("Class extends value is not a constructor or null") };
                let pp = self.get(ho, &self.keys.prototype.clone())?;
                match pp {
                    Value::Obj(p) => (Some(p), Some(ho)),
                    Value::Null => (None, Some(ho)),
                    _ => return self.type_error("Class extends value does not have valid prototype property"),
                }
            }
        };
        let proto = self.new_object(proto_parent);
        let name = match &name {
            Value::Sym(s) => match self.symbols.get(s.0 as usize).and_then(|i| i.description.clone()) {
                Some(d) if self.symbols.get(s.0 as usize).is_some_and(|i| i.private != 0) => d,
                Some(d) => JsStr::from_str("[").concat(&d).concat(&JsStr::from_str("]")),
                None => JsStr::from_str(""),
            },
            Value::Str(s) => s.clone(),
            other => self.to_string(other)?,
        };
        let (kn, kp, kc) = (self.keys.name.clone(), self.keys.prototype.clone(), self.keys.constructor.clone());
        if self.obj(f).bare != 0 {
            self.unbare(f);
        }
        if let Some(o) = self.obj_mut(f) {
            o.proto = ctor_parent;
            if let Kind::Function(c) = &mut o.kind {
                c.set_home(proto);
            }
            o.props.insert(kn, Prop::data(Value::Str(name), false, false, true));
            o.props.insert(kp, Prop::data(Value::Obj(proto), false, false, false));
            if sizes.1 != 0 {
                o.props.reserve_total(o.props.places() + sizes.1 as usize);
            }
        }
        if let Some(po) = self.obj_mut(proto) {
            // One place more than `constructor` and the methods: a prototype often gets one more key next (`Symbol.toStringTag`).
            po.props.reserve_total(2 + sizes.0 as usize);
            po.props.insert(kc, Prop::data(Value::Obj(f), true, false, true));
        }
        self.push(Value::Obj(f));
        self.push(Value::Obj(proto));
        Ok(())
    }

    fn define_method(&mut self, o: &Value, k: PropKey, f: Value, kind: u8) -> Res<()> {
        let Value::Obj(oo) = o else { return Ok(()) };
        let k = match self.put_method(*oo, k, &f, kind, false) {
            Ok(()) => return Ok(()),
            Err(k) => k,
        };
        let d = match kind {
            1 => Desc { get: Some(f.as_obj()), enumerable: Some(false), configurable: Some(true), ..Desc::default() },
            2 => Desc { set: Some(f.as_obj()), enumerable: Some(false), configurable: Some(true), ..Desc::default() },
            _ => Desc::data(f, true, false, true),
        };
        self.define_or_throw(*oo, k, d)
    }

    /// An element of an array literal at its end (part 342): CreateDataPropertyOrThrow (13.2.4.1), so no prototype
    /// matters, put at once when all the elements so far are in the dense part (no holes, no index keys in the table),
    /// the array is extensible and its `length` writable. Otherwise the value is given back, for the whole way.
    fn push_literal(&mut self, o: ObjId, v: Value) -> Result<(), Value> {
        let Vm { objects, k_length, .. } = self;
        let Some(Some(obj)) = objects.get_mut(o.0 as usize) else { return Err(v) };
        if !obj.extensible || obj.props.index_count() != 0 {
            return Err(v);
        }
        let len = if obj.bare != 0 {
            obj.alen as f64
        } else {
            match obj.props.get_at(0, k_length) {
                Some(Prop { slot: Slot::Data(Value::Num(n)), writable: true, .. }) => *n,
                _ => return Err(v),
            }
        };
        let Kind::Array(e) = &mut obj.kind else { return Err(v) };
        if e.len() as f64 != len || e.len() >= 1 << 26 {
            return Err(v);
        }
        // The first element of an array without room: room for 8 at once (as `fast_set_elem`, part 323).
        if e.capacity() == 0 {
            e.reserve_exact(8);
        }
        e.push(v);
        put_array_len(obj, k_length, len + 1.0);
        Ok(())
    }

    /// CreateDataProperty (7.3.5) of an object literal's field, straight on an ordinary, extensible object (part 341):
    /// an absent key is added, a configurable one becomes `{ value: v, writable, enumerable, configurable: true }`.
    /// Any other case gives the key and value back, for the whole way.
    fn put_field(&mut self, o: ObjId, k: PropKey, v: Value) -> Result<(), (PropKey, Value)> {
        let Some(ob) = self.obj_mut(o) else { return Err((k, v)) };
        if ob.bare != 0 || ob.fixed == 2 || !ob.extensible || !matches!(ob.kind, Kind::Ordinary) {
            return Err((k, v));
        }
        match ob.props.find(&k) {
            None => ob.props.insert_new(k, Prop::data(v, true, true, true)),
            Some(i) => match ob.props.prop_at_mut(i) {
                Some(p) if p.configurable => *p = Prop::data(v, true, true, true),
                _ => return Err((k, v)),
            },
        }
        Ok(())
    }

    /// A method (`kind` 0), getter (1) or setter (2) of a class or an object literal put straight on an ordinary,
    /// extensible object (part 340): the result of OrdinaryDefineOwnProperty (10.1.6.3) with the descriptor
    /// `{ value: f, writable: true, enumerable, configurable: true }` or `{ get / set: f, enumerable, configurable: true }`,
    /// for a key that is absent or configurable. Any other case gives the key back, for the whole way.
    fn put_method(&mut self, o: ObjId, k: PropKey, f: &Value, kind: u8, enumerable: bool) -> Result<(), PropKey> {
        let Some(ob) = self.obj_mut(o) else { return Err(k) };
        if ob.bare != 0 || ob.fixed == 2 || !ob.extensible || !matches!(ob.kind, Kind::Ordinary) {
            return Err(k);
        }
        let Some(i) = ob.props.find(&k) else {
            let slot = match kind {
                0 => Slot::Data(f.clone()),
                1 => Slot::Accessor { get: f.as_obj(), set: None },
                _ => Slot::Accessor { get: None, set: f.as_obj() },
            };
            ob.props.insert_new(k, Prop { slot, writable: kind == 0, enumerable, configurable: true });
            return Ok(());
        };
        let Some(p) = ob.props.prop_at_mut(i).filter(|p| p.configurable) else { return Err(k) };
        match (kind, &mut p.slot) {
            (0, _) => {
                p.slot = Slot::Data(f.clone());
                p.writable = true;
            }
            (1, Slot::Accessor { get, .. }) => *get = f.as_obj(),
            (_, Slot::Accessor { set, .. }) if kind == 2 => *set = f.as_obj(),
            // A data property becomes an accessor with only this half.
            (1, _) => {
                p.slot = Slot::Accessor { get: f.as_obj(), set: None };
                p.writable = false;
            }
            _ => {
                p.slot = Slot::Accessor { get: None, set: f.as_obj() };
                p.writable = false;
            }
        }
        p.enumerable = enumerable;
        Ok(())
    }

    fn push_field_def(&mut self, f: &Value, def: FieldDef) {
        let Value::Obj(fo) = f else { return };
        if let Some(o) = self.obj_mut(*fo) {
            if let Kind::Function(c) = &mut o.kind {
                c.fields_mut().push(def);
            }
        }
    }

    fn class_fields(&self, f: &Value) -> Vec<FieldDef> {
        match f {
            Value::Obj(fo) => match &self.obj(*fo).kind {
                Kind::Function(c) => c.fields().to_vec(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// The end of ClassDefinitionEvaluation: static private methods, then static fields and blocks.
    fn finish_class(&mut self, f: &Value) -> Res<()> {
        let Value::Obj(fo) = f else { return Ok(()) };
        let mut statics = Vec::new();
        if let Some(o) = self.obj_mut(*fo) {
            // No rare part: no fields, nothing to sort (part 345).
            if let Kind::Function(c @ Closure { extra: Some(_), .. }) = &mut o.kind {
                let all = core::mem::take(c.fields_mut());
                for d in all {
                    if d.is_static {
                        statics.push(d);
                    } else {
                        c.fields_mut().push(d);
                    }
                }
            }
        }
        let base = self.roots.len();
        for d in &statics {
            d.trace(&mut self.roots);
        }
        let r = self.finish_class_inner(f, &statics);
        self.roots.truncate(base);
        r
    }

    fn finish_class_inner(&mut self, f: &Value, statics: &[FieldDef]) -> Res<()> {
        for d in statics.iter().filter(|d| d.kind == 2 || d.kind == 3) {
            self.private_method_add(f, d)?;
        }
        for d in statics.iter().filter(|d| d.kind != 2 && d.kind != 3) {
            if d.kind == 5 {
                if let Some(b) = d.init {
                    self.call(&Value::Obj(b), f.clone(), &[])?;
                }
            } else {
                self.define_field(f, d)?;
            }
        }
        Ok(())
    }

    /// InitializeInstanceElements(O, constructor).
    pub fn initialize_instance_elements(&mut self, o: &Value, ctor: &Value) -> Res<()> {
        let defs = self.class_fields(ctor);
        if defs.is_empty() {
            return Ok(());
        }
        for d in defs.iter().filter(|d| d.kind == 2 || d.kind == 3) {
            self.private_method_add(o, d)?;
        }
        for d in defs.iter().filter(|d| d.kind == 0 || d.kind == 1) {
            self.define_field(o, d)?;
        }
        Ok(())
    }

    fn private_method_add(&mut self, o: &Value, d: &FieldDef) -> Res<()> {
        let (Value::Obj(oo), Value::Sym(pn)) = (o, &d.key) else { return Ok(()) };
        if self.obj(*oo).private.iter().any(|(n, _)| n == pn) {
            return self.type_error("Cannot initialize private methods of class twice on the same object");
        }
        if !self.obj(*oo).extensible {
            return self.type_error("Cannot add private methods to a non-extensible object");
        }
        let slot = if d.kind == 2 {
            Slot::Data(d.init.map(Value::Obj).unwrap_or(Value::Undefined))
        } else {
            Slot::Accessor { get: d.init, set: d.setter }
        };
        let pn = *pn;
        if let Some(obj) = self.obj_mut(*oo) {
            obj.private.push((pn, slot));
        }
        Ok(())
    }

    /// DefineField(receiver, fieldRecord).
    fn define_field(&mut self, o: &Value, d: &FieldDef) -> Res<()> {
        let v = match d.init {
            Some(i) => self.call(&Value::Obj(i), o.clone(), &[])?,
            None => Value::Undefined,
        };
        let Value::Obj(oo) = o else { return Ok(()) };
        if d.kind == 1 {
            let Value::Sym(pn) = d.key else { return Ok(()) };
            if self.obj(*oo).private.iter().any(|(n, _)| *n == pn) {
                return self.type_error("Cannot initialize a private field twice on the same object");
            }
            if !self.obj(*oo).extensible {
                return self.type_error("Cannot add private fields to a non-extensible object");
            }
            if let Some(obj) = self.obj_mut(*oo) {
                obj.private.push((pn, Slot::Data(v)));
            }
            return Ok(());
        }
        let k = self.to_property_key(&d.key)?;
        if !self.create_data(*oo, k, v)? {
            return self.type_error("Cannot define class field");
        }
        Ok(())
    }

    fn private_desc(&self, pn: &Value) -> String {
        match pn {
            Value::Sym(s) => self.symbols.get(s.0 as usize).and_then(|i| i.description.clone()).map(|d| d.to_rust()).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// PrivateGet(O, P).
    fn private_get(&mut self, o: &Value, pn: &Value) -> Res<Value> {
        let (Value::Obj(oo), Value::Sym(p)) = (o, pn) else {
            let m = alloc::format!("Cannot read private member {} from a non-object", self.private_desc(pn));
            return self.type_error(&m);
        };
        let slot = self.obj(*oo).private.iter().find(|(n, _)| n == p).map(|(_, s)| s.clone());
        match slot {
            None => {
                let m = alloc::format!("Cannot read private member {} from an object whose class did not declare it", self.private_desc(pn));
                self.type_error(&m)
            }
            Some(Slot::Data(v)) => Ok(v),
            Some(Slot::Accessor { get: Some(g), .. }) => self.call(&Value::Obj(g), o.clone(), &[]),
            Some(Slot::Accessor { get: None, .. }) => {
                let m = alloc::format!("'{}' was defined without a getter", self.private_desc(pn));
                self.type_error(&m)
            }
        }
    }

    /// PrivateSet(O, P, value).
    fn private_set(&mut self, o: &Value, pn: &Value, v: Value) -> Res<()> {
        let (Value::Obj(oo), Value::Sym(p)) = (o, pn) else {
            let m = alloc::format!("Cannot write private member {} to a non-object", self.private_desc(pn));
            return self.type_error(&m);
        };
        let p = *p;
        let kind = self.symbols.get(p.0 as usize).map(|i| i.private).unwrap_or(0);
        let oo = *oo;
        let Some(i) = self.obj(oo).private.iter().position(|(n, _)| *n == p) else {
            let m = alloc::format!("Cannot write private member {} to an object whose class did not declare it", self.private_desc(pn));
            return self.type_error(&m);
        };
        match self.obj(oo).private.get(i).map(|(_, s)| s.clone()) {
            Some(Slot::Data(_)) if kind == 2 => {
                let m = alloc::format!("Private method {} is not writable", self.private_desc(pn));
                self.type_error(&m)
            }
            Some(Slot::Data(_)) => {
                if let Some(obj) = self.obj_mut(oo) {
                    if let Some(e) = obj.private.get_mut(i) {
                        e.1 = Slot::Data(v);
                    }
                }
                Ok(())
            }
            Some(Slot::Accessor { set: Some(s), .. }) => {
                self.call(&Value::Obj(s), o.clone(), &[v])?;
                Ok(())
            }
            _ => {
                let m = alloc::format!("'{}' was defined without a setter", self.private_desc(pn));
                self.type_error(&m)
            }
        }
    }

    /// GetMethod(V, @@sym).
    pub fn get_method_sym(&mut self, v: &Value, sym: SymId) -> Res<Value> {
        let m = self.get_v(v, &PropKey::Sym(sym))?;
        if m.is_nullish() {
            return Ok(Value::Undefined);
        }
        if !self.is_callable(&m) {
            return self.type_error("method is not a function");
        }
        Ok(m)
    }

    /// GetMethod(V, P): undefined when absent, TypeError when not callable.
    pub fn get_method(&mut self, v: &Value, name: &str) -> Res<Value> {
        let k = self.atom_key(name);
        let m = self.get_v(v, &k)?;
        if m.is_nullish() {
            return Ok(Value::Undefined);
        }
        if !self.is_callable(&m) {
            let msg = alloc::format!("{name} is not a function");
            return self.type_error(&msg);
        }
        Ok(m)
    }

    /// Private names of the classes around the running code (for direct eval), without `#`.
    fn visible_private_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(self.cur_env());
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            if let Some(sc) = &en.scope {
                for (n, k, _) in &sc.names {
                    if *k == crate::compiler::BKind::Private {
                        let r = n.to_rust();
                        let r = r.strip_prefix('#').unwrap_or(&r).into();
                        if !out.contains(&r) {
                            out.push(r);
                        }
                    }
                }
            }
            cur = en.parent;
        }
        out
    }

    /// The private name bound at (hops, slot); hops = u32::MAX: looked up by the name constant `slot`.
    fn private_name(&self, hops: u32, slot: u32) -> Value {
        if hops != u32::MAX {
            return self.get_slot(hops, slot);
        }
        let name = self.kname(slot);
        let mut cur = Some(self.cur_env());
        while let Some(e) = cur {
            let Some(en) = self.env(e) else { break };
            if let Some(sc) = &en.scope {
                if let Some((_, _, s)) = sc.names.iter().find(|(n, k, _)| *k == crate::compiler::BKind::Private && *n == name) {
                    return en.slots.get(*s as usize).cloned().unwrap_or(Value::Undefined);
                }
            }
            cur = en.parent;
        }
        Value::Undefined
    }

    /// The function environment `hops` up (u32::MAX: the nearest one, found at run time).
    fn fn_env_at(&self, hops: u32) -> Option<EnvId> {
        if hops != u32::MAX {
            return Some(self.env_at(self.cur_env(), hops));
        }
        let mut cur = Some(self.cur_env());
        while let Some(e) = cur {
            let en = self.env(e)?;
            if en.scope.as_ref().is_some_and(|s| s.has_this) {
                return Some(e);
            }
            cur = en.parent;
        }
        None
    }

    /// SuperCall evaluation (13.3.7.1) after the arguments: Construct, BindThisValue, InitializeInstanceElements.
    fn super_call(&mut self, func: Value, args: Vec<Value>, hops: u32) -> Res<Value> {
        let Some(fe) = self.fn_env_at(hops) else { return self.throw("SyntaxError", "'super' keyword unexpected here") };
        let (nt, active) = match self.env(fe) {
            Some(e) => (e.slots.get(1).cloned().unwrap_or(Value::Undefined), e.slots.get(2).cloned().unwrap_or(Value::Undefined)),
            None => (Value::Undefined, Value::Undefined),
        };
        if !self.is_constructor(&func) {
            return self.type_error("Super constructor is not a constructor");
        }
        let Value::Obj(nto) = nt else { return self.throw("SyntaxError", "'super' keyword unexpected here") };
        let result = self.construct(&func, &args, Some(nto))?;
        let bound = self.env(fe).and_then(|e| e.slots.first().cloned()).unwrap_or(Value::Undefined);
        if !matches!(bound, Value::Empty) {
            return self.throw("ReferenceError", "Super constructor may only be called once");
        }
        if let Some(e) = self.env_mut(fe) {
            if let Some(s) = e.slots.first_mut() {
                *s = result.clone();
            }
        }
        self.initialize_instance_elements(&result, &active)?;
        Ok(result)
    }

    fn set_home(&mut self, f: &Value, o: &Value) {
        if let (Value::Obj(fo), Value::Obj(oo)) = (f, o) {
            let oo = *oo;
            if let Some(obj) = self.obj_mut(*fo) {
                if let Kind::Function(c) = &mut obj.kind {
                    c.set_home(oo);
                }
            }
        }
    }

    fn define_accessor(&mut self, o: &Value, k: PropKey, f: Value, getter: bool) -> Res<()> {
        let Value::Obj(oo) = o else { return Ok(()) };
        let k = match self.put_method(*oo, k, &f, if getter { 1 } else { 2 }, true) {
            Ok(()) => return Ok(()),
            Err(k) => k,
        };
        let fo = f.as_obj();
        let d = if getter {
            Desc { get: Some(fo), enumerable: Some(true), configurable: Some(true), ..Desc::default() }
        } else {
            Desc { set: Some(fo), enumerable: Some(true), configurable: Some(true), ..Desc::default() }
        };
        self.define_or_throw(*oo, k, d)
    }

    pub fn freeze(&mut self, o: ObjId) {
        self.array_spill(o);
        if self.obj(o).bare != 0 {
            self.unbare(o);
        }
        if let Some(obj) = self.obj_mut(o) {
            obj.extensible = false;
            let keys = obj.props.keys();
            for k in keys {
                if let Some(p) = obj.props.get_mut(&k) {
                    p.configurable = false;
                    if matches!(p.slot, Slot::Data(_)) {
                        p.writable = false;
                    }
                }
            }
        }
    }

    pub fn copy_data_properties(&mut self, target: ObjId, src: &Value, excluded: &[PropKey]) -> Res<()> {
        if src.is_nullish() {
            return Ok(());
        }
        let from = self.to_object(src)?;
        // An ordinary object with nothing but plain values: no code runs, so all of them at once.
        if excluded.is_empty() && from != target {
            let o = self.obj(from);
            if matches!(o.kind, Kind::Ordinary) && o.props.all_plain() {
                let copy = o.props.clone();
                if let Some(t) = self.obj_mut(target).filter(|t| matches!(t.kind, Kind::Ordinary) && t.extensible && t.props.is_empty()) {
                    t.props = copy;
                    return Ok(());
                }
            }
        }
        let keys = self.own_keys(from)?;
        for k in keys {
            if excluded.contains(&k) {
                continue;
            }
            if let Some(d) = self.get_own_prop(from, &k)? {
                if d.enumerable == Some(true) {
                    let v = self.get(from, &k)?;
                    self.create_data(target, k, v)?;
                }
            }
        }
        Ok(())
    }

    fn for_in_keys(&mut self, o: ObjId) -> Res<Vec<PropKey>> {
        let mut out: Vec<PropKey> = Vec::new();
        let mut seen: Vec<PropKey> = Vec::new();
        let mut cur = Some(o);
        while let Some(c) = cur {
            let keys = self.own_keys(c)?;
            for k in keys {
                if let PropKey::Sym(_) = k {
                    continue;
                }
                if seen.contains(&k) {
                    continue;
                }
                seen.push(k.clone());
                if let Some(d) = self.get_own_prop(c, &k)? {
                    if d.enumerable == Some(true) {
                        out.push(k);
                    }
                }
            }
            cur = self.get_proto(c)?;
        }
        Ok(out)
    }

    pub fn make_arguments(&mut self, args: Vec<Value>, func: Option<ObjId>, strict: bool) -> ObjId {
        let p = self.intr.object_proto;
        let a = self.alloc(Object::new(p, Kind::Arguments));
        let n = args.len();
        let values = self.intr.array_values;
        let tte = self.intr.throw_type_error;
        let iter = self.wk.iterator;
        if let Some(o) = self.obj_mut(a) {
            for (i, v) in args.into_iter().enumerate() {
                o.props.insert(PropKey::index(i as u32), Prop::data(v, true, true, true));
            }
            o.props.insert(PropKey::from_str("length"), Prop::data(Value::Num(n as f64), true, false, true));
            if let Some(v) = values {
                o.props.insert(PropKey::Sym(iter), Prop::data(Value::Obj(v), true, false, true));
            }
            if strict {
                o.props.insert(PropKey::from_str("callee"), Prop { slot: Slot::Accessor { get: tte, set: tte }, writable: false, enumerable: false, configurable: false });
            } else if let Some(f) = func {
                o.props.insert(PropKey::from_str("callee"), Prop::data(Value::Obj(f), true, false, true));
            }
        }
        a
    }

    pub fn array_to_vec(&mut self, a: &Value) -> Res<Vec<Value>> {
        let Value::Obj(o) = a else { return Ok(Vec::new()) };
        let len = self.array_len(*o) as u32;
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len {
            out.push(self.get(*o, &PropKey::index(i))?);
        }
        Ok(out)
    }

    fn unary(&mut self, op: crate::ast::UnaryOp, v: Value) -> Res<Value> {
        use crate::ast::UnaryOp::*;
        Ok(match op {
            Not => Value::Bool(!self.to_boolean(&v)),
            Void => Value::Undefined,
            Plus => Value::Num(self.to_number(&v)?),
            Neg => match self.to_numeric(&v)? {
                Value::BigInt(b) => Value::BigInt(Rc::new(b.negate())),
                Value::Num(n) => Value::Num(-n),
                _ => Value::Num(f64::NAN),
            },
            BitNot => match self.to_numeric(&v)? {
                Value::BigInt(b) => Value::BigInt(Rc::new(b.negate().sub(&crate::bigint::BigInt::from_i64(1)))),
                Value::Num(n) => Value::Num(!to_int32(n) as f64),
                _ => Value::Num(f64::NAN),
            },
            TypeOf => Value::str(self.type_of(&v)),
            Delete => Value::Bool(true),
        })
    }

    /// A call from the interpreter: closures get a new frame (no host recursion).
    /// A call in tail position: when the callee is a plain function, its frame replaces the current one.
    fn tail_call_value(&mut self, callee: Value, this: Value, args: Vec<Value>) -> Res<()> {
        let plain = match &callee {
            Value::Obj(fo) => matches!(&self.obj(*fo).kind, Kind::Function(c) if !c.is_class_ctor() && !c.template.is_generator && !c.template.is_async),
            _ => false,
        };
        let replace = plain && self.frames.last().is_some_and(|f| !f.is_construct && f.handlers.is_empty());
        let before = self.frames.len();
        self.call_value(callee, this, args)?;
        if replace && self.frames.len() == before + 1 && before >= 1 {
            if let Some(new) = self.frames.pop() {
                if let Some(old) = self.frames.pop() {
                    self.recycle(old);
                }
                self.frames.push(new);
            }
        }
        Ok(())
    }

    /// A call (or `new`) of an ordinary function with plain parameters, whose operands are on the stack: they move
    /// straight to its environment. False = nothing was done, take the general path.
    fn fast_call(&mut self, n: usize, construct: bool) -> Res<bool> {
        if self.frames.len() as u32 >= self.limits.max_call_depth {
            return Ok(false);
        }
        let below = n + 1 + !construct as usize;
        let Some(f) = self.frames.last() else { return Ok(false) };
        let Some(at) = f.stack.len().checked_sub(below) else { return Ok(false) };
        let Some(Value::Obj(fo)) = f.stack.get(at) else { return Ok(false) };
        let fo = *fo;
        if !self.realms.is_empty() && self.fn_realms.get(fo.0 as usize).copied().unwrap_or(0) as u32 != self.cur_realm {
            return Ok(false);
        }
        let Some(Some(Object { kind: Kind::Function(c), .. })) = self.objects.get(fo.0 as usize) else { return Ok(false) };
        let t = &c.template;
        if !t.simple_params || (c.is_class_ctor() && !construct) || (construct && (c.ctor() != CtorKind::Base || t.is_arrow)) {
            return Ok(false);
        }
        // Not compiled yet: the ordinary call compiles it.
        let Some(code) = t.code.borrow().clone() else { return Ok(false) };
        if code.needs_args {
            return Ok(false);
        }
        let (parent, nparams, is_arrow, strict) = (c.env, t.nparams as usize, t.is_arrow, t.strict);
        let mut this = Value::Undefined;
        if construct {
            let dp = self.intr.object_proto;
            let proto = self.proto_from_ctor(fo, dp)?;
            this = Value::Obj(self.new_object(proto));
        } else if !is_arrow {
            let given = self.frames.last_mut().and_then(|f| f.stack.get_mut(at + 1)).map(|v| core::mem::replace(v, Value::Undefined)).unwrap_or(Value::Undefined);
            this = match given {
                _ if strict => given,
                Value::Obj(_) => given,
                Value::Undefined | Value::Null => Value::Obj(self.outer),
                other => Value::Obj(self.to_object(&other)?),
            };
        }
        let (nslots, scope) = match code.scopes.first() {
            Some(s) => (s.nslots as usize, code.captures.then(|| s.clone())),
            None => (0, None),
        };
        let env = self.alloc_env(Some(parent), 0, scope);
        let construct_this = construct.then(|| this.clone());
        if let (Some(Some(e)), Some(f)) = (self.envs.get_mut(env.0 as usize), self.frames.last_mut()) {
            e.slots.reserve(nslots);
            if !is_arrow {
                e.slots.push(this);
                e.slots.push(if construct { Value::Obj(fo) } else { Value::Undefined });
                e.slots.push(Value::Obj(fo));
            }
            for v in f.stack.iter_mut().skip(at + below - n).take(nparams) {
                e.slots.push(core::mem::replace(v, Value::Undefined));
            }
            while e.slots.len() < nslots {
                e.slots.push(Value::Undefined);
            }
            f.stack.truncate(at);
        }
        let stack = self.spare.pop().unwrap_or_default();
        let realm = self.cur_realm;
        self.frames.push(Frame { code, pc: 0, stack, env, func: Some(fo), args: Vec::new(), argc: n as u32, handlers: Vec::new(), construct_this, is_construct: construct, fn_env: env, generator: None, realm });
        Ok(true)
    }

    /// A call of a native function of the running realm, with its operands on the stack. False = nothing was done.
    fn native_call(&mut self, n: usize) -> Res<bool> {
        let Some(f) = self.frames.last_mut() else { return Ok(false) };
        let Some(at) = f.stack.len().checked_sub(n + 2) else { return Ok(false) };
        let Some(Value::Obj(fo)) = f.stack.get(at) else { return Ok(false) };
        let fo = *fo;
        let Some(Some(Object { kind: Kind::Native { f: nf, .. }, .. })) = self.objects.get(fo.0 as usize) else { return Ok(false) };
        let nf = *nf;
        if self.native_depth > 400 || self.frames.len() as u32 >= self.limits.max_call_depth {
            return Ok(false);
        }
        // Its realm, while it runs (as `call` does; one of the engine's own: straight from the table, part 349).
        let theirs = if self.realms.is_empty() || homeless(nf) { self.cur_realm } else { self.fn_realms.get(fo.0 as usize).copied().unwrap_or(0) as u32 };
        let mut args = self.spare.pop().unwrap_or_default();
        let mut this = Value::Undefined;
        if let Some(f) = self.frames.last_mut() {
            args.extend(f.stack.drain(at + 2..));
            this = f.stack.pop().unwrap_or(Value::Undefined);
            f.stack.pop();
        }
        let realm = self.cur_realm;
        let open = (self.native_depth <= self.gc_base + 1 && sees_through(nf)).then(|| {
            let mark = self.roots.len();
            self.roots.push(this.clone());
            self.roots.extend(args.iter().cloned());
            (mark, core::mem::replace(&mut self.gc_base, self.native_depth + 1))
        });
        self.native_depth += 1;
        let saved = self.current_native.replace(fo);
        if theirs != realm {
            self.switch_realm(theirs);
        }
        let r = nf(self, this, &args, None);
        if let Some((mark, base)) = open {
            self.roots.truncate(mark);
            self.gc_base = base;
        }
        if self.cur_realm != realm {
            self.switch_realm(realm);
        }
        self.current_native = saved;
        self.native_depth -= 1;
        self.give_back(args);
        self.push(r?);
        Ok(true)
    }

    /// Reading a property whose getter is an ordinary function: its frame goes on the stack like a call's, and its
    /// result comes back as one. False = nothing was done.
    fn getter_call(&mut self, name: u32, keep: bool) -> Res<bool> {
        let Some(f) = self.frames.last() else { return Ok(false) };
        let (Some(Value::Obj(o)), Some(Value::Str(k))) = (f.stack.last(), f.code.consts.get(name as usize)) else { return Ok(false) };
        if index_like(k) {
            return Ok(false);
        }
        let this = *o;
        let mut cur = this;
        let getter = loop {
            let obj = self.obj(cur);
            if (!plain_names(&obj.kind) && !word_on_typed(&obj.kind, k)) || (obj.bare != 0 && crate::object::born_key(k) != 0) {
                return Ok(false);
            }
            match obj.props.find_str(k) {
                Some(Prop { slot: Slot::Accessor { get: Some(g), .. }, .. }) => break *g,
                Some(_) => return Ok(false),
                None => match obj.proto {
                    Some(p) => cur = p,
                    None => return Ok(false),
                },
            }
        };
        match &self.obj(getter).kind {
            Kind::Native { .. } => {
                let v = self.call(&Value::Obj(getter), Value::Obj(this), &[])?;
                if !keep {
                    self.pop();
                }
                self.push(v);
                return Ok(true);
            }
            Kind::Function(c) if !c.is_class_ctor() => {}
            _ => return Ok(false),
        }
        if !keep {
            self.pop();
        }
        self.push(Value::Obj(getter));
        self.push(Value::Obj(this));
        if !self.fast_call(0, false)? {
            self.pop();
            self.pop();
            self.call_value(Value::Obj(getter), Value::Obj(this), Vec::new())?;
        }
        Ok(true)
    }

    /// Takes the last `n` operands as an argument list.
    fn pop_args(&mut self, n: usize) -> Vec<Value> {
        let mut args = self.spare.pop().unwrap_or_default();
        if let Some(f) = self.frames.last_mut() {
            let at = f.stack.len().saturating_sub(n);
            args.extend(f.stack.drain(at..));
        }
        args
    }

    fn call_value(&mut self, callee: Value, this: Value, args: Vec<Value>) -> Res<()> {
        if let Value::Obj(fo) = &callee {
            if let Kind::Function(c) = &self.obj(*fo).kind {
                if c.is_class_ctor() {
                    return Err(self.class_call_error(*fo));
                }
                return self.push_call_frame(*fo, this, args, None);
            }
        }
        if !self.is_callable(&callee) {
            return self.not_called(&callee);
        }
        let r = self.call(&callee, this, &args)?;
        self.give_back(args);
        self.push(r);
        Ok(())
    }

    fn new_value(&mut self, callee: Value, args: Vec<Value>) -> Res<()> {
        if !self.is_constructor(&callee) {
            return self.not_made(&callee);
        }
        if let Value::Obj(fo) = &callee {
            if let Kind::Function(_) = &self.obj(*fo).kind {
                let fo = *fo;
                return self.push_call_frame(fo, Value::Undefined, args, Some(fo));
            }
        }
        let r = self.construct(&callee, &args, None)?;
        self.push(r);
        Ok(())
    }

    // ------------------------------------------------------------------ garbage collector

    /// Is a released realm still in use? (Valid while the marks are set.) Its code needs it; plain objects do not.
    fn realm_alive(&self, r: u32) -> bool {
        r == self.cur_realm || self.realm_seen.get(r as usize).copied().unwrap_or(false)
    }

    /// Marks everything in use. `groups`: objects that keep each other alive, but are not in use by themselves (the
    /// nodes of a tree that is not in the page); those found in use are emptied here.
    fn mark(&mut self, groups: &mut [Vec<ObjId>]) {
        self.realm_seen.clear();
        self.realm_seen.resize(self.realms.len(), false);
        self.marks.clear();
        self.marks.resize(self.objects.len().div_ceil(64), 0);
        self.env_marks.clear();
        self.env_marks.resize(self.envs.len().div_ceil(64), 0);
        let mut vals: Vec<Value> = Vec::new();
        let mut envs: Vec<EnvId> = Vec::new();
        vals.push(Value::Obj(self.global));
        vals.push(Value::Obj(self.outer));
        envs.push(self.global_env);
        for (v, _) in self.global_lex.values() {
            vals.push(v.clone());
        }
        for f in &self.frames {
            f.trace(&mut vals, &mut envs);
        }
        vals.extend(self.roots.iter().cloned());
        vals.extend(self.last_thrown.iter().cloned());
        vals.extend(self.stopping.map(Value::Obj));
        self.wasm.roots(&mut vals);
        vals.extend(self.imports.iter().filter(|x| !self.released.contains(&x.realm)).map(|x| x.promise()));
        vals.extend(self.sheet_maker.map(Value::Obj));
        vals.extend(self.kept.iter().copied().map(Value::Obj));
        self.weak.clear();
        vals.extend(self.guards.values().flatten().copied().map(Value::Obj));
        vals.extend(self.rejected.iter().map(|x| Value::Obj(x.0)));
        vals.extend(self.handled_late.iter().map(|x| Value::Obj(x.0)));
        for m in self.modules.iter().filter(|m| !self.released.contains(&m.realm)) {
            m.trace(&mut vals, &mut envs);
        }
        for (_, o) in &self.template_cache {
            vals.push(Value::Obj(*o));
        }
        for o in self.host_objects.values() {
            vals.push(Value::Obj(*o));
        }
        let i = &self.intr;
        // Every intrinsic, reachable from the global object or not.
        vals.extend(Self::intrinsic_list(i).into_iter().flatten().map(Value::Obj));
        vals.extend(self.waits.iter().map(|w| Value::Obj(w.promise)));
        for j in &self.jobs {
            j.trace(&mut vals);
        }
        for (_, a, b) in &i.errors {
            vals.push(Value::Obj(*a));
            vals.push(Value::Obj(*b));
        }
        for k in 0..self.realms.len() as u32 {
            if k != self.cur_realm && !self.released.contains(&k) {
                self.realm_roots(k, &mut vals, &mut envs);
            }
        }
        let mut waiting: Vec<u32> = self.released.iter().copied().filter(|r| *r != self.cur_realm).collect();
        loop {
            self.drain_marks(&mut vals, &mut envs);
            if let Some(i) = waiting.iter().position(|r| self.realm_alive(*r)) {
                let r = waiting.remove(i);
                self.realm_roots(r, &mut vals, &mut envs);
                for m in self.modules.iter().filter(|m| m.realm == r) {
                    m.trace(&mut vals, &mut envs);
                }
                vals.extend(self.imports.iter().filter(|x| x.realm == r).map(|x| x.promise()));
            }
            for g in groups.iter_mut() {
                if g.iter().any(|o| self.marked(*o)) {
                    vals.extend(g.drain(..).map(Value::Obj));
                }
            }
            if vals.is_empty() && envs.is_empty() {
                // The values of a WeakMap live as long as their keys.
                for o in &self.weak {
                    if let Kind::WeakMap(m) = &self.obj(*o).kind {
                        vals.extend(m.iter().filter(|(k, v)| matches!(v, Value::Obj(x) if !self.marked(*x)) && self.lives(k)).map(|(_, v)| v.clone()));
                    }
                }
                if vals.is_empty() {
                    return;
                }
            }
        }
    }

    fn marked(&self, o: ObjId) -> bool {
        crate::object::bit_set(&self.marks, o) && self.objects.get(o.0 as usize).is_some_and(Option::is_some)
    }

    /// After the marking: is this value still there for those who hold it weakly?
    fn lives(&self, v: &Value) -> bool {
        match v {
            Value::Obj(o) => self.marked(*o),
            _ => true,
        }
    }

    /// Takes out of the weak collections and references met by the last marking what `gone` says is gone.
    fn forget_weak(&mut self, gone: &dyn Fn(&Self, &Value) -> bool) {
        for o in core::mem::take(&mut self.weak) {
            let dead: Vec<usize> = match &self.obj(o).kind {
                Kind::WeakRef(v) if gone(self, v) => alloc::vec![0],
                Kind::WeakMap(m) => m.entries().filter(|(_, (k, _))| gone(self, k)).map(|(i, _)| i).collect(),
                Kind::WeakSet(s) => s.entries().filter(|(_, k)| gone(self, k)).map(|(i, _)| i).collect(),
                Kind::FinReg { cells, .. } => cells.iter().enumerate().filter(|(_, c)| gone(self, &c.0)).map(|(i, _)| i).collect(),
                _ => Vec::new(),
            };
            let tokens: Vec<usize> = match &self.obj(o).kind {
                Kind::FinReg { cells, .. } => cells.iter().enumerate().filter(|(_, c)| gone(self, &c.2)).map(|(i, _)| i).collect(),
                _ => Vec::new(),
            };
            let mut jobs = Vec::new();
            match self.obj_mut(o).map(|o| &mut o.kind) {
                Some(Kind::WeakRef(v)) if !dead.is_empty() => *v = Value::Undefined,
                Some(Kind::FinReg { cells, cleanup }) => {
                    for i in tokens {
                        cells[i].2 = Value::Undefined;
                    }
                    for i in dead.iter().rev() {
                        let (_, held, _) = cells.remove(*i);
                        jobs.push(crate::promise::Job::Cleanup { cleanup: cleanup.clone(), held });
                    }
                }
                Some(Kind::WeakMap(m)) if !dead.is_empty() => m.without(&dead, |(k, _)| crate::collections::hash_key(k)),
                Some(Kind::WeakSet(s)) if !dead.is_empty() => s.without(&dead, crate::collections::hash_key),
                _ => {}
            }
            self.jobs.extend(jobs.into_iter().rev());
        }
    }

    /// What a realm that is not running now holds.
    fn realm_roots(&self, k: u32, vals: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        let Some(st) = self.realms.get(k as usize) else { return };
        vals.push(Value::Obj(st.global));
        vals.push(Value::Obj(st.outer));
        envs.push(st.global_env);
        vals.extend(Self::intrinsic_list(&st.intr).into_iter().flatten().map(Value::Obj));
        for (v, _) in st.global_lex.values() {
            vals.push(v.clone());
        }
        for (_, o) in &st.template_cache {
            vals.push(Value::Obj(*o));
        }
    }

    fn drain_marks(&mut self, vals: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        let mut stack = core::mem::take(&mut self.mark_stack);
        loop {
            if let Some(i) = stack.pop() {
                // Marked when it was found.
                let i = i as usize;
                if let Some(&k) = self.fn_realms.get(i) {
                    if k != 0 {
                        if let Some(s) = self.realm_seen.get_mut(k as usize) {
                            *s = true;
                        }
                    }
                }
                if let Some(Some(obj)) = self.objects.get(i) {
                    let mut m = crate::object::Marks { bits: &mut self.marks, stack: &mut stack };
                    trace_object(obj, &mut m, vals, envs);
                    if matches!(obj.kind, Kind::WeakMap(_) | Kind::WeakSet(_) | Kind::WeakRef(_) | Kind::FinReg { .. }) {
                        self.weak.push(ObjId(i as u32));
                    }
                }
                continue;
            }
            if let Some(v) = vals.pop() {
                if let Value::Obj(o) = v {
                    crate::object::Marks { bits: &mut self.marks, stack: &mut stack }.obj(o);
                }
                continue;
            }
            if let Some(e) = envs.pop() {
                let i = e.0 as usize;
                let Some(w) = self.env_marks.get_mut(i >> 6) else { continue };
                let b = 1u64 << (i & 63);
                if *w & b != 0 {
                    continue;
                }
                let Some(Some(env)) = self.envs.get(i) else { continue };
                *w |= b;
                if let Some(p) = env.parent {
                    envs.push(p);
                }
                let mut m = crate::object::Marks { bits: &mut self.marks, stack: &mut stack };
                if let Some(w) = env.with_obj {
                    m.obj(w);
                }
                for v in env.slots.iter() {
                    m.val(v);
                }
                for (_, v) in env.extra.iter() {
                    m.val(v);
                }
                continue;
            }
            break;
        }
        self.mark_stack = stack;
    }

    /// How many realms are in use (see `Engine::realms_in_use`).
    pub fn realms_in_use(&self) -> usize {
        self.realms.len() - self.free_realms.len()
    }

    /// The host does not need the realm of this global object any more: when nothing of it is in use, it goes.
    pub fn release_realm(&mut self, global: ObjId) {
        if let Some(r) = self.realm_of_global(global) {
            if r != 0 && !self.released.contains(&r) {
                self.released.push(r);
                self.released_now += 1;
                if self.released_now > 24 {
                    // The collector comes at the next step it may (it sets the threshold again).
                    self.gc_after = 0;
                }
                if let Some(g) = self.guards.get_mut(&global) {
                    *g = None;
                }
            }
        }
    }

    /// Which groups of objects (elements of the array `list`, by index) are used by nobody? `list` itself does not
    /// count as a user of them. Does not free anything.
    /// Takes the objects of each group (indexes of the array `list`) out of it: the objects by group, and (group,
    /// index, value) of each one taken.
    fn take_groups<G: AsRef<[I]>, I: Copy + TryInto<usize>>(&mut self, list: ObjId, groups: &[G]) -> (Vec<Vec<ObjId>>, Vec<(usize, usize, Value)>) {
        let mut taken: Vec<(usize, usize, Value)> = Vec::new();
        let mut ids: Vec<Vec<ObjId>> = Vec::new();
        if let Some(Kind::Array(v)) = self.obj_mut(list).map(|o| &mut o.kind) {
            for (k, g) in groups.iter().enumerate() {
                let mut here = Vec::new();
                for i in g.as_ref().iter().filter_map(|i| (*i).try_into().ok()) {
                    if let Some(x @ Value::Obj(_)) = v.get_mut(i) {
                        let old = core::mem::replace(x, Value::Undefined);
                        here.extend(slot_obj(&old));
                        taken.push((k, i, old));
                    }
                }
                ids.push(here);
            }
        }
        (ids, taken)
    }

    fn unused_groups(&mut self, list: ObjId, groups: &[Vec<usize>]) -> Vec<bool> {
        let (mut ids, taken) = self.take_groups(list, groups);
        let empty: Vec<bool> = ids.iter().map(Vec::is_empty).collect();
        self.mark(&mut ids);
        // Those of the groups that nobody uses are as good as gone: who holds them weakly must not find them again.
        let dead: alloc::collections::BTreeSet<u32> = ids.iter().flatten().map(|o| o.0).collect();
        if dead.is_empty() {
            self.weak.clear();
        } else {
            self.forget_weak(&|_, v| matches!(v, Value::Obj(o) if dead.contains(&o.0)));
        }
        self.marks.fill(0);
        self.env_marks.fill(0);
        if let Some(Kind::Array(v)) = self.obj_mut(list).map(|o| &mut o.kind) {
            for (_, i, x) in taken {
                if let Some(slot) = v.get_mut(i) {
                    *slot = x;
                }
            }
        }
        ids.iter().zip(empty).map(|(g, e)| e || !g.is_empty()).collect()
    }

    /// Mark and sweep over objects and environments. Roots: global, intrinsics, frames, global lexicals.
    pub fn gc(&mut self) {
        self.allocs_since_gc = 0;
        self.released_now = 0;
        // While realms let go wait, the groups of nodes of closed documents are tried here, as `unused` does: a
        // group that nobody else reaches stays out of the list and goes now, with its realm (part 373).
        let (mut ids, taken) = match self.group_list {
            Some(list) if self.released.iter().any(|r| *r != self.cur_realm) => {
                let groups = self.host.dead_groups();
                self.take_groups(list, &groups)
            }
            _ => (Vec::new(), Vec::new()),
        };
        self.mark(&mut ids);
        if let Some(Kind::Array(v)) = self.group_list.and_then(|l| self.obj_mut(l)).map(|o| &mut o.kind) {
            for (g, i, x) in taken {
                // Those reached were emptied by the marking.
                if ids.get(g).is_some_and(Vec::is_empty) {
                    if let Some(slot) = v.get_mut(i) {
                        *slot = x;
                    }
                }
            }
        }
        self.forget_weak(&|vm, v| !vm.lives(v));
        let (objects, marks) = (&self.objects, &self.marks);
        self.htmldda.retain(|o| crate::object::bit_set(marks, *o) && objects.get(o.0 as usize).is_some_and(Option::is_some));
        // Released realms of which nothing was reached.
        for r in core::mem::take(&mut self.released) {
            if self.realm_alive(r) {
                self.released.push(r);
                continue;
            }
            if let Some(st) = self.realms.get_mut(r as usize) {
                self.sites.remove(&st.global);
                self.guards.remove(&st.global);
                *st = RealmState { intr: Default::default(), global: ObjId(u32::MAX), outer: ObjId(u32::MAX), global_env: EnvId(u32::MAX), global_lex: Box::default(), template_cache: Vec::new(), regexp_statics: Default::default() };
                self.free_realms.push(r);
                for m in self.modules.iter_mut().filter(|m| m.realm == r) {
                    m.clear();
                }
                self.imports.retain(|x| x.realm != r);
            }
        }
        // Only the places without a mark are looked at (those past the maps were made after the marking: they stay).
        for (w, &bits) in self.marks.iter().enumerate() {
            let mut dead = !bits;
            while dead != 0 {
                let i = w * 64 + dead.trailing_zeros() as usize;
                dead &= dead - 1;
                match self.objects.get_mut(i) {
                    Some(slot @ Some(_)) => {
                        *slot = None;
                        self.free_objects.push(i as u32);
                        if let Some(r) = self.fn_realms.get_mut(i) {
                            *r = 0;
                        }
                    }
                    Some(None) => {}
                    None => break,
                }
            }
        }
        for (w, &bits) in self.env_marks.iter().enumerate() {
            let mut dead = !bits;
            while dead != 0 {
                let i = w * 64 + dead.trailing_zeros() as usize;
                dead &= dead - 1;
                match self.envs.get_mut(i) {
                    Some(Some(e)) if e.free => {}
                    Some(slot @ Some(_)) => {
                        *slot = None;
                        self.free_envs.push(i as u32);
                    }
                    Some(None) => {}
                    None => break,
                }
            }
        }
        let live = self.objects.len() - self.free_objects.len() + self.envs.len() - self.free_envs.len();
        self.gc_after = live.max(GC_MIN);
    }
}

/// The fixed keys of a machine, and `length`: from its names (part 324).
fn fixed_keys(atoms: &mut Atoms) -> (Keys, PropKey) {
    let mut key = |s: &str| PropKey::Str(atoms.get(s));
    let keys = Keys {
        name: key("name"),
        prototype: key("prototype"),
        constructor: key("constructor"),
        arguments: key("arguments"),
        caller: key("caller"),
        value: key("value"),
        done: key("done"),
        next: key("next"),
        return_: key("return"),
        index: key("index"),
        input: key("input"),
        groups: key("groups"),
        last_index: key("lastIndex"),
        desc: ["enumerable", "configurable", "value", "writable", "get", "set"].map(&mut key),
    };
    let k_length = key("length");
    (keys, k_length)
}

fn compatible_desc(cur: &Desc, d: &Desc) -> bool {
    if cur.configurable == Some(false) {
        if d.configurable == Some(true) {
            return false;
        }
        if let Some(e) = d.enumerable {
            if Some(e) != cur.enumerable {
                return false;
            }
        }
        let cur_acc = cur.is_accessor();
        if !d.is_accessor() && !d.is_data() {
            return true;
        }
        if cur_acc != d.is_accessor() {
            return false;
        }
        if cur_acc {
            if let Some(g) = d.get {
                if Some(g) != cur.get {
                    return false;
                }
            }
            if let Some(s) = d.set {
                if Some(s) != cur.set {
                    return false;
                }
            }
        } else if cur.writable == Some(false) {
            if d.writable == Some(true) {
                return false;
            }
            if let (Some(v), Some(cv)) = (&d.value, &cur.value) {
                if !same_value_static(v, cv) {
                    return false;
                }
            }
        }
    }
    true
}

fn slot_obj(v: &Value) -> Option<ObjId> {
    match v {
        Value::Obj(o) => Some(*o),
        _ => None,
    }
}

fn same_value_static(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => (x.is_nan() && y.is_nan()) || (x == y && x.is_sign_negative() == y.is_sign_negative()),
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Sym(x), Value::Sym(y)) => x == y,
        (Value::Obj(x), Value::Obj(y)) => x == y,
        (Value::BigInt(x), Value::BigInt(y)) => x == y,
        _ => false,
    }
}


/// How many functions the trace of an error shows.
pub const TRACE: usize = 10;

/// Runs (text, address, line) as a Script: its `let` and `class` are seen by the others. `line` = where it begins in
/// the file, from 1.
fn run_text(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let text = vm.to_string(args.first().unwrap_or(&Value::Undefined))?;
    let name = vm.to_string(args.get(1).unwrap_or(&Value::Undefined))?.to_rust();
    let line = match args.get(2) {
        Some(Value::Num(n)) if *n >= 1.0 => *n as u32 - 1,
        _ => 0,
    };
    let prog = match crate::parser::parse_program(text.units(), false, vm.limits.max_nesting) {
        Ok(p) => p,
        Err(e) if e.unsupported => return vm.fatal(JsError::Unsupported(e.msg)),
        Err(e) => return Err(vm.syntax_error_at(&text.to_rust(), &name, line, &e.msg, e.pos)),
    };
    prog.text.called(&name);
    prog.text.first_line.set(line);
    if let Some(Value::Num(n)) = args.get(3) {
        prog.text.tag.set(*n as u32);
    }
    vm.run_program(&prog)
}

/// `rejections()` of the prelude: [promise, its value, global object, script at work, …] for the promises rejected since
/// the last time that nobody waits for, then [promise, value, global object, undefined, …] for those handled late.
pub fn rejections(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut out = Vec::new();
    let (new, late) = (core::mem::take(&mut vm.rejected), core::mem::take(&mut vm.handled_late));
    for (p, realm, name) in new.into_iter().map(|(p, r, n)| (p, r, Some(n))).chain(late.into_iter().map(|(p, r)| (p, r, None))) {
        let value = match &vm.obj(p).kind {
            Kind::Promise(ps) => ps.value.clone(),
            _ => Value::Undefined,
        };
        let global = if realm == vm.cur_realm { vm.global } else { vm.realms.get(realm as usize).map_or(vm.global, |r| r.global) };
        out.extend([Value::Obj(p), value, Value::Obj(global), name.map_or(Value::Undefined, |n| Value::str(&n))]);
    }
    Ok(Value::Obj(vm.new_array(out)))
}

/// `handled(promise)` of the prelude: does somebody wait for it?
pub fn promise_handled(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(match args.first() {
        Some(Value::Obj(o)) => matches!(&vm.obj(*o).kind, Kind::Promise(ps) if ps.handled),
        _ => true,
    }))
}

/// `react(promise, fulfilled, rejected)` of the prelude: PerformPromiseThen without a promise for the result. Scripts
/// that have replaced `then` cannot see it.
pub fn react(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(p) = args.first().and_then(|v| crate::promise::is_promise(vm, v)) {
        let at = |i: usize| crate::promise::Handler::Js(args.get(i).cloned().unwrap_or(Value::Undefined));
        crate::promise::perform_then(vm, p, at(1), at(2), None);
    }
    Ok(Value::Undefined)
}

/// `home(function)` of the prelude: the global object of its realm.
pub fn home(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(Value::Obj(f)) = args.first() else { return Ok(Value::Undefined) };
    let r = vm.fn_realm(*f);
    Ok(Value::Obj(if r == vm.cur_realm { vm.global } else { vm.realms.get(r as usize).map_or(vm.global, |x| x.global) }))
}

/// `here()` of the prelude: the address of the script at work.
pub fn here(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::str(&vm.running_name()))
}

/// `place(function)` of the prelude: where a function of the page is written (a bound one: what it calls), as [its name, address, place in the
/// text in UTF-16 units, line, column, made from text by a script?, the name that the text gives itself with `//# sourceURL=`];
/// undefined = it is not of the page. `place(error)`: where that was made. `place()`: where the script at work is now.
pub fn place(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (name, src, pos) = match args.first() {
        // (An error: where it was made.)
        Some(Value::Obj(e)) if matches!(vm.obj(*e).kind, Kind::Error(_)) => match &vm.obj(*e).kind {
            Kind::Error(Some(t)) if !t.is_empty() => (t[0].name.clone(), t[0].src.clone(), t[0].pos),
            _ => return Ok(Value::Undefined),
        },
        Some(Value::Obj(f)) => {
            let mut cur = *f;
            let mut left = 10_000;
            loop {
                match &vm.obj(cur).kind {
                    Kind::Bound { target, .. } if left > 0 => cur = *target,
                    Kind::Function(c) => break (c.template.name.clone(), c.template.ast.text.clone(), c.template.ast.start as u32),
                    _ => return Ok(Value::Undefined),
                }
                left -= 1;
            }
        }
        _ => match vm.trace_here(1).as_ref().and_then(|t| t.first()) {
            Some(p) => (p.name.clone(), p.src.clone(), p.pos),
            None => return Ok(Value::Undefined),
        },
    };
    let Some(address) = src.name.get().cloned() else { return Ok(Value::Undefined) };
    let (line, col) = src.line_col(pos);
    let units: usize = src.chars.iter().take(pos as usize).map(|c| c.len_utf16()).sum();
    // (The last such line counts.)
    let mut own = String::new();
    let mark: Vec<char> = "sourceURL=".chars().collect();
    let mut i = src.chars.len();
    let mut lines = 0;
    while i > 0 && lines < 20 {
        i -= 1;
        if src.chars[i] == '\n' {
            lines += 1;
        }
        if src.chars[i] == 's' && src.chars[i..].starts_with(&mark) && i >= 4 && matches!(src.chars[i - 4..i], ['/', '/', '#' | '@', ' ' | '\t']) {
            own = src.chars[i + mark.len()..].iter().take_while(|c| !c.is_whitespace()).take(2000).collect();
            break;
        }
    }
    let list = alloc::vec![Value::Str(name), Value::str(&address), Value::Num(units as f64), Value::Num(line as f64), Value::Num(col as f64), Value::Bool(src.evaluated.get()), Value::str(&own)];
    Ok(Value::Obj(vm.new_array(list)))
}

/// `tag()` of the prelude: the tag of the script at work (`Engine::set_script_tag`). `tag(true)`: from now on code made
/// from text has none; `tag(false)`: as before.
pub fn tag(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(Value::Bool(b)) = args.first() {
        vm.tagless = *b;
    }
    Ok(Value::Num(vm.running_tag() as f64))
}

/// The expression that ends with the name at `at` in a source: `a.b.c`, `a[0]`, `f(...).g` (what is called by a running call).
#[cold]
#[inline(never)]
fn written(src: &[char], at: usize) -> Option<String> {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '#');
    let name: String = src.get(at..)?.iter().take_while(|c| word(**c)).take(100).collect();
    if name.is_empty() {
        return None;
    }
    let mut parts = Vec::from([name.clone()]);
    let mut i = at;
    let back = |mut i: usize| {
        while i > 0 && src[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    };
    i = back(i);
    if i > 0 && src[i - 1] == '[' {
        // `a[0]`, `a[i]`: the rest of what is between the brackets.
        let inner: String = src[at..].iter().take_while(|c| **c != ']').take(40).collect();
        parts = Vec::from([alloc::format!("[{}]", inner.trim())]);
        i = back(i - 1);
    } else if i > 0 && src[i - 1] == '.' && !(i > 1 && src[i - 2] == '.') {
        parts.insert(0, ".".into());
        i -= 1;
        if i > 0 && src[i - 1] == '?' {
            i -= 1;
            parts[0] = "?.".into();
        }
    } else {
        return Some(name);
    }
    // What is before it, backwards.
    for _ in 0..40 {
        i = back(i);
        let c = *src.get(i.checked_sub(1)?)?;
        if c == ')' || c == ']' {
            let open = if c == ')' { '(' } else { '[' };
            let (mut depth, mut j) = (0, i);
            loop {
                j = j.checked_sub(1)?;
                if i - j > 2000 {
                    return Some(name);
                }
                if src[j] == c {
                    depth += 1;
                } else if src[j] == open {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            let inner: String = src[j + 1..i - 1].iter().collect();
            let k = back(j);
            let called = k > 0 && (word(src[k - 1]) || matches!(src[k - 1], ')' | ']'));
            if !called {
                // (A group or a list made here has no name.)
                parts.insert(0, "(intermediate value)".into());
                break;
            }
            parts.insert(0, if c == ')' { "(...)".into() } else if inner.len() < 40 { alloc::format!("[{inner}]") } else { "[...]".into() });
            i = j;
            continue;
        }
        if !word(c) {
            parts.insert(0, "(intermediate value)".into());
            break;
        }
        let end = i;
        while i > 0 && word(src[i - 1]) {
            i -= 1;
        }
        let w: String = src[i..end].iter().collect();
        parts.insert(0, w);
        i = back(i);
        if i > 0 && src[i - 1] == '.' && !(i > 1 && src[i - 2] == '.') {
            i -= 1;
            if i > 0 && src[i - 1] == '?' {
                i -= 1;
                parts.insert(0, "?.".into());
            } else {
                parts.insert(0, ".".into());
            }
            continue;
        }
        break;
    }
    let out: String = parts.concat();
    Some(if out.chars().count() > 200 { name } else { out })
}

/// `where(value)` of the prelude, for what was just thrown: "address line column", or undefined.
pub fn where_thrown(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let trace = match args.first() {
        Some(Value::Obj(o)) if matches!(vm.obj(*o).kind, Kind::Error(_)) => match &vm.obj(*o).kind {
            Kind::Error(t) => t.clone(),
            _ => None,
        },
        // `where(value, true)`: not thrown, but given by the script at work.
        _ if matches!(args.get(1), Some(Value::Bool(true))) => vm.trace_here(1),
        _ => vm.last_throw.take(),
    };
    Ok(match trace.as_ref().and_then(|t| t.first()) {
        Some(p) => {
            let (line, col) = p.src.line_col(p.pos);
            Value::str(&alloc::format!("{line} {col} {}", p.src.shown_name().unwrap_or("")))
        }
        None => Value::Undefined,
    })
}


/// `checkpoint()`: "perform a microtask checkpoint" in the middle of the host's own script, for example between
/// two listeners of an event. Gives back false and does nothing while the queue is already being emptied.
#[inline(never)]
pub fn checkpoint(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if vm.in_jobs {
        return Ok(Value::Bool(false));
    }
    vm.in_jobs = true;
    let (depth, base) = (vm.native_depth, vm.gc_base);
    // Called straight from a script the host started: no native code holds values, the collector may run. (The depth is
    // counted from here again, and so must be what the collector allows: what a job calls may hold values.)
    if depth == 2 {
        vm.native_depth = 0;
        vm.gc_base = 0;
    }
    let mut r = Ok(Value::Bool(true));
    while let Some(job) = vm.next_job() {
        if vm.charge().is_err() || (crate::promise::run_job(vm, job).is_err() && vm.fatal.is_some()) {
            r = Err(Value::Empty);
            break;
        }
    }
    vm.native_depth = depth;
    vm.gc_base = base;
    vm.in_jobs = false;
    r
}

/// Native functions that only pass a call on and hold nothing but their arguments: a script called by them may run for
/// long, and the collector has to work meanwhile.
fn sees_through(f: NativeFn) -> bool {
    let is = |g: NativeFn| core::ptr::fn_addr_eq(f, g);
    is(crate::builtins::fn_call) || is(crate::builtins::fn_apply) || is(crate::builtins::reflect_apply) || is(checkpoint) || is(nested_script)
        || is(crate::wasm::call_export)
}

/// Tools of the host's own script that all realms share, and the functions of the host: they run in the realm that calls them, so
/// their errors, lists and buffers are of that realm.
fn homeless(f: NativeFn) -> bool {
    let is = |g: NativeFn| core::ptr::fn_addr_eq(f, g);
    is(state) || is(branded) || is(brand) || is(tail) || is(host_function_call)
}

/// `script(text, global)`: runs a Script in the realm of that global object (`importScripts`).
pub fn nested_script(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let src = vm.to_string(args.first().unwrap_or(&Value::Undefined))?;
    let saved = vm.cur_realm;
    if let Some(r) = args.get(1).and_then(slot_obj).and_then(|g| vm.realm_of_global(g)) {
        vm.switch_realm(r);
    }
    let r = run_text(vm, Value::Undefined, &[Value::Str(src), args.get(2).cloned().unwrap_or(Value::str("")), args.get(3).cloned().unwrap_or(Value::Num(1.0)), args.get(4).cloned().unwrap_or(Value::Undefined)], None);
    vm.switch_realm(saved);
    r
}

/// `parses(text)` of the prelude: does the text parse as a Script, early errors included? Nothing of it runs.
pub fn parses(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let src = vm.to_string(args.first().unwrap_or(&Value::Undefined))?;
    Ok(Value::Bool(crate::parser::parse_program(src.units(), false, vm.limits.max_nesting).is_ok()))
}

/// `enumerable(class)`: what Web IDL wants of the members of an interface, on the class and on its prototype.
pub fn enumerable(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(c) = args.first().and_then(slot_obj) {
        let key = vm.key("prototype");
        vm.lazy_proto(c, &key);
        let proto = vm.obj(c).props.get(&key).and_then(|p| if let crate::object::Slot::Data(v) = &p.slot { slot_obj(v) } else { None });
        // (An interface may have a `name` or a `length` of its own.)
        let but: [(Option<ObjId>, &[&str]); 2] = [(Some(c), &["prototype", "length", "name"]), (proto, &["constructor"])];
        for (o, but) in but {
            if let Some(o) = o.and_then(|o| vm.obj_mut(o)) {
                o.props.make_enumerable(but);
            }
        }
    }
    Ok(Value::Undefined)
}

/// The private name under which the host's own script keeps the state of its objects: symbol 0 is a well-known one, so
/// no script can make a private name equal to it.
const BRAND: PrivateName = SymId(0);

/// The private name of the proxy given with `tail`.
const TAIL: PrivateName = SymId(u32::MAX);

/// `tail(object, proxy)`: the properties that `object` and its prototypes do not have are asked from `proxy`.
pub fn tail(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(o), Some(t)) = (args.first().and_then(slot_obj), args.get(1).and_then(slot_obj)) {
        if let Some(obj) = vm.obj_mut(o) {
            obj.private.retain(|(n, _)| *n != TAIL);
            // (Never first: that is the place of the state.)
            if obj.private.is_empty() {
                return vm.type_error("The object has no state");
            }
            obj.private.push((TAIL, Slot::Data(Value::Obj(t))));
        }
    }
    Ok(Value::Undefined)
}

/// `brand(object, state)`: gives an object (a proxy too) its hidden state, once.
pub fn brand(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (Some(Value::Obj(o)), Some(state)) = (args.first(), args.get(1)) else { return vm.type_error("not an object") };
    let o = *o;
    if vm.obj(o).private.iter().any(|(n, _)| *n == BRAND) {
        return vm.type_error("The object already has a state");
    }
    if let Some(obj) = vm.obj_mut(o) {
        // First, where it is found at once.
        obj.private.insert(0, (BRAND, Slot::Data(state.clone())));
    }
    Ok(Value::Obj(o))
}

/// `state(object)`: the hidden state; a TypeError when there is none.
pub fn state(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(Value::Obj(o)) = args.first() {
        if let Some((BRAND, Slot::Data(v))) = vm.obj(*o).private.first() {
            return Ok(v.clone());
        }
    }
    vm.type_error("Illegal invocation")
}

/// `branded(value)`: is it an object with a hidden state?
pub fn branded(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Bool(matches!(args.first(), Some(Value::Obj(o)) if matches!(vm.obj(*o).private.first(), Some((BRAND, _))))))
}

/// `undetectable(object)`: gives it the [[IsHTMLDDA]] slot.
pub fn make_undetectable(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(Value::Obj(o)) = args.first() {
        vm.htmldda.push(*o);
    }
    Ok(Value::Undefined)
}

/// `charge(n)`: work that the host did at once for a script counts as `n` steps of it.
/// The first of the two places of a cut in `Vm::splits`.
fn split_slot(t: &JsStr, sep: &JsStr) -> usize {
    let h = t.hash() ^ sep.hash().wrapping_mul(0x9E37_79B9);
    (h as usize & 1023) * 2
}

/// The memory a kept cut counts for: the units of both texts and 24 for each piece.
fn split_cost(t: &JsStr, sep: &JsStr, n: usize) -> usize {
    t.len() + sep.len() + 24 * n
}

pub fn charge_many(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(Value::Num(n)) = args.first() {
        vm.steps = vm.steps.saturating_add(*n as u64);
        vm.charge()?;
    }
    Ok(Value::Undefined)
}

/// `waiting(list, path, key, type, other)`: the places in `path` (an index of `list`, or an object) whose object has, in the property `key` of
/// its hidden state, listeners { type, capture } of this type or of the `other` one: 4 × place + 1 (some that capture) + 2 (some that do not).
pub fn waiting(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let array = |o: Option<ObjId>| match o.map(|o| &vm.obj(o).kind) {
        Some(Kind::Array(v)) => v.as_slice(),
        _ => &[],
    };
    let (list, path) = (array(args.first().and_then(slot_obj)), array(args.get(1).and_then(slot_obj)));
    let Some(Value::Str(key)) = args.get(2) else { return vm.type_error("not a name") };
    let (Some(Value::Str(kind)), other) = (args.get(3), args.get(4)) else { return vm.type_error("not a type") };
    let (k_type, k_capture) = (&vm.list_names[6], &vm.list_names[7]);
    let mut out = Vec::new();
    for (i, x) in path.iter().enumerate() {
        let o = match x {
            Value::Num(n) => list.get(*n as usize).and_then(slot_obj),
            x => slot_obj(x),
        };
        let Some((BRAND, Slot::Data(Value::Obj(s)))) = o.and_then(|o| vm.obj(o).private.first()) else { continue };
        if let Some(Prop { slot: Slot::Data(Value::Obj(l)), .. }) = vm.obj(*s).props.find_str(key) {
            let Kind::Array(v) = &vm.obj(*l).kind else { continue };
            let mut found = 0;
            for l in v.iter().filter_map(slot_obj) {
                let props = &vm.obj(l).props;
                let fits = match props.find_str(k_type) {
                    Some(Prop { slot: Slot::Data(Value::Str(t)), .. }) => t == kind || matches!(other, Some(Value::Str(o)) if t == o),
                    _ => false,
                };
                if fits {
                    found |= if matches!(props.find_str(k_capture), Some(Prop { slot: Slot::Data(Value::Bool(true)), .. })) { 1 } else { 2 };
                }
            }
            if found != 0 {
                out.push(Value::Num((i * 4 + found) as f64));
            }
        }
    }
    Ok(Value::Obj(vm.new_array(out)))
}

/// `put(object, key, value, writable, enumerable, configurable)` of the prelude (part 370): what
/// `Object.defineProperty(object, key, { value, writable, enumerable, configurable })` does, without the descriptor
/// object. Each of the last three that is `undefined` is left out of the descriptor, as a missing field would be.
pub fn put(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(o) = args.first().and_then(slot_obj) else { return vm.type_error("Object.defineProperty called on non-object") };
    let k = vm.to_property_key(args.get(1).unwrap_or(&Value::Undefined))?;
    let flag = |i: usize| match args.get(i) {
        None | Some(Value::Undefined) => None,
        Some(v) => Some(vm.to_boolean(v)),
    };
    let (writable, enumerable, configurable) = (flag(3), flag(4), flag(5));
    let d = Desc { value: Some(args.get(2).cloned().unwrap_or(Value::Undefined)), writable, enumerable, configurable, get: None, set: None };
    vm.define_or_throw(o, k, d)?;
    Ok(Value::Obj(o))
}

/// `mix(target, source)`: gives `target` all own properties of `source`, as they are.
pub fn mix(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(to), Some(from)) = (args.first().and_then(slot_obj), args.get(1).and_then(slot_obj)) {
        // An ordinary source without index keys, an ordinary target: the source's properties straight from its table, in
        // their order (part 333). The strings keep their order, the symbols theirs, which is all [[OwnPropertyKeys]] of the
        // target shows. No code of the page runs on the way (both are ordinary), so the source's table stays as it is.
        if to != from
            && matches!(vm.obj(from), Object { kind: Kind::Ordinary, bare: 0, .. })
            && vm.obj(from).props.index_count() == 0
            && matches!(vm.obj(to).kind, Kind::Ordinary)
        {
            for i in 0..vm.obj(from).props.places() {
                let Some((k, p)) = vm.obj(from).props.entry_at(i).cloned() else { continue };
                // A new key of an extensible target goes in as it is: what OrdinaryDefineOwnProperty would put.
                let t = vm.obj(to);
                if t.bare == 0 && t.fixed != 2 && t.extensible && t.props.find(&k).is_none() {
                    if let Some(t) = vm.obj_mut(to) {
                        t.props.insert_new(k, p);
                    }
                } else {
                    vm.define_own_property(to, k, Desc::from_prop(&p))?;
                }
            }
            return Ok(Value::Undefined);
        }
        for k in vm.own_keys(from)? {
            vm.lazy_proto(from, &k);
            if let Some(d) = vm.get_own_property(from, &k) {
                vm.define_own_property(to, k, d)?;
            }
        }
    }
    Ok(Value::Undefined)
}

/// `outer(global, narrow)` of the prelude: makes the object that scripts see in place of `global`, inside its realm and
/// from other realms ("WindowProxy", HTML 7.2.3). It passes everything on to `global`; for a realm of another site
/// (`site`), to `narrow`. `outer(global, narrow, object)`: the object made before now stands for this other global.
pub fn outer_object(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (Some(g), Some(narrow)) = (args.first().and_then(slot_obj), args.get(1).and_then(slot_obj)) else { return Ok(Value::Undefined) };
    let o = match args.get(2).and_then(slot_obj) {
        Some(o) => {
            if let Some(Object { kind: Kind::Proxy { target, away, .. }, .. }) = vm.obj_mut(o) {
                *target = Some(g);
                *away = Some(narrow);
            }
            o
        }
        None => {
            let handler = vm.alloc(Object::new(None, Kind::Ordinary));
            vm.alloc(Object::new(None, Kind::Proxy { target: Some(g), handler: Some(handler), call: false, ctor: false, away: Some(narrow) }))
        }
    };
    // Both have the same hidden state.
    let state = vm.obj(g).private.first().filter(|(n, _)| *n == BRAND).cloned();
    if let (Some(state), Some(obj)) = (state, vm.obj_mut(o)) {
        obj.private.retain(|(n, _)| *n != BRAND);
        obj.private.insert(0, state);
    }
    if g == vm.global {
        vm.outer = o;
    } else if let Some(r) = vm.realm_of_global(g) {
        if let Some(st) = vm.realms.get_mut(r as usize) {
            st.outer = o;
        }
    }
    let _ = vm.define_own_property(g, PropKey::from_str("globalThis"), Desc::data(Value::Obj(o), true, false, true));
    Ok(Value::Obj(o))
}

/// `watch(object, traps)` of the prelude: from now on everything done to an `outer` object goes through these proxy traps.
pub fn watch_object(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(o), Some(h)) = (args.first().and_then(slot_obj), args.get(1).and_then(slot_obj)) {
        if let Some(Object { kind: Kind::Proxy { handler, away: Some(_), .. }, .. }) = vm.obj_mut(o) {
            *handler = Some(h);
        }
    }
    Ok(Value::Undefined)
}

/// `caller()` of the prelude: the global object of the page's script that led here; undefined when there is none.
/// `caller(true)`: that of the script with which the work of now began ("entry settings").
pub fn caller(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let named = |f: &&Frame| f.code.src.name.get().is_some();
    let found = if args.first().is_some_and(Value::truthy) { vm.frames.iter().find(named) } else { vm.frames.iter().rev().find(named) };
    let Some(r) = found.map(|f| f.realm) else { return Ok(Value::Undefined) };
    Ok(Value::Obj(if r == vm.cur_realm { vm.global } else { vm.realms.get(r as usize).map_or(vm.global, |x| x.global) }))
}

/// `entered()` of the prelude: which of its functions the page has called, as [function, this, with `new`?]; undefined = none (a task of the browser).
pub fn entered(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut found = None;
    let mut page = false;
    for f in vm.frames.iter().rev() {
        if f.code.src.name.get().is_some() {
            page = true;
            break;
        }
        if let Some(func) = f.func {
            found = Some((func, f.fn_env, f.is_construct));
        }
    }
    let (true, Some((func, env, made))) = (page, found) else { return Ok(Value::Undefined) };
    let this = vm.env(env).and_then(|e| e.slots.first().cloned()).unwrap_or(Value::Undefined);
    let this = if matches!(this, Value::Empty) { Value::Undefined } else { this };
    Ok(Value::Obj(vm.new_array(alloc::vec![Value::Obj(func), this, Value::Bool(made)])))
}

/// `fix(object, how)` of the prelude: see `Object::fixed`.
pub fn fix(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(Value::Obj(o)), Some(Value::Num(n))) = (args.first(), args.get(1)) {
        if let Some(x) = vm.obj_mut(*o) {
            x.fixed = *n as u8;
        }
    }
    Ok(Value::Undefined)
}

/// `lists(handler, clock, nodes)` of the prelude: proxies with this handler are lists whose state is { items } or { ids, compute, version, tree },
/// up to date when `version` is that of `clock`. `lists(function)`: this is the getter of their `length`.
pub fn lists(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let [Value::Obj(h), rest @ ..] = args {
        let how = if let [Value::Obj(clock), Value::Obj(nodes), ..] = rest {
            vm.lists = Some((*clock, *nodes));
            3
        } else {
            4
        };
        if let Some(x) = vm.obj_mut(*h) {
            x.fixed = how;
        }
    }
    Ok(Value::Undefined)
}

/// `site(global, number)` of the prelude: realms with different numbers see only the narrow side of each other.
pub fn set_site(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(g), Some(Value::Num(n))) = (args.first().and_then(slot_obj), args.get(1)) {
        vm.sites.insert(g, *n as u32);
    }
    Ok(Value::Undefined)
}

/// `peek(weakRef)` of the prelude: what it refers to, without keeping it alive until the end of the work of now.
pub fn peek(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(match args.first().and_then(slot_obj).map(|o| &vm.obj(o).kind) {
        Some(Kind::WeakRef(v)) => v.clone(),
        _ => Value::Undefined,
    })
}

/// `weakly(object)` of the prelude: a `WeakRef` that does not keep it alive until the end of the work of now either.
pub fn weakly(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let proto = vm.intr.weakref_proto;
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::WeakRef(args.first().cloned().unwrap_or(Value::Undefined))))))
}

/// `among(list, numbers)` of the prelude, for live ranges: `list` = WeakRefs to plain objects; gives back those whose
/// `sc` or `ec` is one of the numbers. (Every change of a page's tree asks this, and there may be thousands of them.)
pub fn among(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let items = |vm: &Vm, i: usize| match args.get(i).and_then(slot_obj).map(|o| &vm.obj(o).kind) {
        Some(Kind::Array(v)) => v.clone(),
        _ => Vec::new(),
    };
    let mut numbers: Vec<u32> = items(vm, 1).iter().filter_map(|v| if let Value::Num(n) = v { Some(*n as u32) } else { None }).collect();
    numbers.sort_unstable();
    let keys = [vm.key("sc"), vm.key("ec")];
    let mut out = Vec::new();
    if let Some(Kind::Array(list)) = args.first().and_then(slot_obj).map(|o| &vm.obj(o).kind) {
        for r in list {
            let Some(Kind::WeakRef(Value::Obj(o))) = slot_obj(r).map(|r| &vm.obj(r).kind) else { continue };
            let props = &vm.obj(*o).props;
            let hit = keys.iter().any(|k| matches!(props.get(k).map(|p| &p.slot), Some(Slot::Data(Value::Num(n))) if numbers.binary_search(&(*n as u32)).is_ok()));
            if hit {
                out.push(Value::Obj(*o));
            }
        }
        vm.steps += list.len() as u64 / 16;
    }
    Ok(Value::Obj(vm.new_array(out)))
}

/// `lazy(target, names, run, only)` of the prelude (part 320): for each name of the array `names` (and of the Set `only`, if given), an accessor of `target`
/// (not enumerable, configurable) whose getter calls `run()` and then gives `target[name]`, and whose setter calls
/// `run()` and then does `target[name] = v` (strictly): what the prelude's `lazy` made with two closures and
/// `Object.defineProperty` for every name. Both are functions of the engine, `get` (0) and `set` (1), holding
/// `[run, target, name]`.
pub fn lazy_names(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let (Some(Value::Obj(target)), Some(Value::Obj(list)), Some(run)) = (args.first(), args.get(1), args.get(2)) else {
        return vm.type_error("lazy(target, names, run)");
    };
    if !vm.is_callable(run) {
        return vm.not_a_function(run);
    }
    let (target, run) = (*target, run.clone());
    let names: Vec<Value> = match &vm.obj(*list).kind {
        Kind::Array(v) => v.clone(),
        _ => Vec::new(),
    };
    // `only`: a Set; the names that are not in it are left out (a worker's global object, part 320).
    let only = args.get(3).filter(|v| matches!(v, Value::Obj(_))).cloned();
    let (gn, sn) = (vm.atom("get"), vm.atom("set"));
    for k in names {
        let Value::Str(name) = k else { continue };
        if let Some(set) = &only {
            if !crate::collections::set_has(vm, set.clone(), &[Value::Str(name.clone())], None)?.truthy() {
                continue;
            }
        }
        let held = Value::Obj(vm.new_array(alloc::vec![run.clone(), Value::Obj(target), Value::Str(name.clone())]));
        let (g, s) = (vm.make_native_named(gn.clone(), 0, lazy_get, false), vm.make_native_named(sn.clone(), 1, lazy_set, false));
        for f in [g, s] {
            if let Some(Object { kind: Kind::Native { data, .. }, .. }) = vm.obj_mut(f) {
                *data = held.clone();
            }
        }
        let d = Desc { get: Some(Some(g)), set: Some(Some(s)), enumerable: Some(false), configurable: Some(true), ..Desc::default() };
        vm.define_or_throw(target, PropKey::Str(name), d)?;
    }
    Ok(Value::Undefined)
}

/// What a getter or setter of `lazy_names` holds: (run, target, name).
fn lazy_held(vm: &Vm) -> Option<(Value, ObjId, PropKey)> {
    let Some(Kind::Native { data: Value::Obj(h), .. }) = vm.current_native.map(|f| &vm.obj(f).kind) else { return None };
    let Kind::Array(v) = &vm.obj(*h).kind else { return None };
    match v.as_slice() {
        [run, Value::Obj(t), Value::Str(k)] => Some((run.clone(), *t, PropKey::Str(k.clone()))),
        _ => None,
    }
}

fn lazy_get(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some((run, target, k)) = lazy_held(vm) else { return Ok(Value::Undefined) };
    vm.call(&run, Value::Undefined, &[])?;
    vm.get(target, &k)
}

fn lazy_set(vm: &mut Vm, _t: Value, a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some((run, target, k)) = lazy_held(vm) else { return Ok(Value::Undefined) };
    vm.call(&run, Value::Undefined, &[])?;
    vm.put(&Value::Obj(target), k, a.first().cloned().unwrap_or(Value::Undefined), true)?;
    Ok(Value::Undefined)
}

/// `collectSoon()` of the prelude: the collector runs as soon as it can.
pub fn collect_soon(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.allocs_since_gc = usize::MAX / 2;
    Ok(Value::Undefined)
}

/// `guard(global, function)` of the prelude: `function(text)` is called before `eval` and `new Function` compile a text
/// in that realm; what it throws stops them.
pub fn set_guard(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let (Some(g), Some(f)) = (args.first().and_then(slot_obj), args.get(1).and_then(slot_obj)) {
        vm.guards.insert(g, Some(f));
    }
    Ok(Value::Undefined)
}

/// `release(global)`: see `release_realm`.
pub fn release(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(g) = args.first().and_then(slot_obj) {
        vm.release_realm(g);
    }
    Ok(Value::Undefined)
}

/// `groups(list)`: the list of which `Host::dead_groups` gives groups of indexes (see `Vm::gc`; part 373).
pub fn set_group_list(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    vm.group_list = args.first().and_then(slot_obj);
    Ok(Value::Undefined)
}

/// `unused(list, indexes, groups)`: `list[indexes[i]]` belongs to group `groups[i]` (0, 1, 2 …); gives back the numbers
/// of the groups that only `list` still holds, or undefined when this cannot be found out now.
pub fn unused(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    // Deeper, native code may hold values that the marking does not see.
    if vm.native_depth > 2 || vm.in_jobs {
        return Ok(Value::Undefined);
    }
    let numbers = |vm: &Vm, i: usize| -> Vec<usize> {
        match args.get(i).and_then(slot_obj).map(|o| &vm.obj(o).kind) {
            Some(Kind::Array(v)) => v.iter().map(|x| if let Value::Num(n) = x { *n as usize } else { 0 }).collect(),
            _ => Vec::new(),
        }
    };
    let (Some(list), at, of) = (args.first().and_then(slot_obj), numbers(vm, 1), numbers(vm, 2)) else { return Ok(Value::Undefined) };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, g) in at.into_iter().zip(of) {
        if g > 100_000_000 {
            return Ok(Value::Undefined);
        }
        if groups.len() <= g {
            groups.resize(g + 1, Vec::new());
        }
        groups[g].push(i);
    }
    let dead: Vec<Value> = vm.unused_groups(list, &groups).into_iter().enumerate().filter(|(_, d)| *d).map(|(k, _)| Value::Num(k as f64)).collect();
    Ok(Value::Obj(vm.new_array(dead)))
}

/// Realms that may be in use at the same time.
const MAX_REALMS: usize = 128;

/// `make_realm(...args)` (see `Engine::run_prelude`).
pub fn make_realm(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if vm.realms.len() > MAX_REALMS && vm.free_realms.is_empty() {
        return vm.throw("RangeError", "Too many realms");
    }
    let mut a = vec![vm.current_native.map_or(Value::Undefined, Value::Obj)];
    a.extend_from_slice(args);
    let g = vm.create_realm_inner(false);
    let saved = vm.cur_realm;
    if let Some(r) = vm.realm_of_global(g) {
        vm.switch_realm(r);
    }
    let r = vm.call_prelude(&a);
    vm.switch_realm(saved);
    r
}

/// Calls a host function: its id is the data of the native function object.
fn host_function_call(vm: &mut Vm, this: Value, args: &[Value], _nt: Option<ObjId>) -> Res<Value> {
    let id = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Num(n), .. }) => *n as u64,
        _ => return vm.type_error("not a host function"),
    };
    let this_id = match &this {
        Value::Obj(o) => match vm.obj(*o).kind {
            Kind::Host(h) => Some(h),
            _ => None,
        },
        _ => None,
    };
    let hargs: Vec<crate::HostValue> = args.iter().map(|a| vm.to_host_value(a)).collect();
    match vm.host.host_call(id, this_id, &hargs) {
        Ok(v) => Ok(vm.from_host_value(v)),
        Err(msg) => vm.type_error(&msg),
    }
}

/// StringToBigInt (7.1.14) on a JavaScript string.
pub fn string_to_bigint(s: &JsStr) -> Option<crate::bigint::BigInt> {
    let units = s.units();
    if units.iter().any(|&u| u > 0x7f && !matches!(u, 0xa0 | 0xfeff | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)) {
        return None;
    }
    let text: String = units.iter().map(|&u| char::from_u32(u as u32).unwrap_or('\u{0}')).collect();
    crate::bigint::BigInt::from_js_string(&text)
}

/// The operators on two Numbers that need no conversion; None = not one of them.
#[inline]
fn number_op(op: crate::ast::BinOp, a: f64, b: f64) -> Option<Value> {
    use crate::ast::BinOp::*;
    Some(match op {
        Add => Value::Num(a + b),
        Sub => Value::Num(a - b),
        Mul => Value::Num(a * b),
        Div => Value::Num(a / b),
        Mod => {
            // Whole positive numbers: the integer remainder is exact and much faster.
            let (x, y) = (a as u64, b as u64);
            if y != 0 && a < 9007199254740992.0 && b < 9007199254740992.0 && x as f64 == a && y as f64 == b && a.is_sign_positive() {
                Value::Num((x % y) as f64)
            } else {
                Value::Num(a % b)
            }
        }
        Lt => Value::Bool(a < b),
        Gt => Value::Bool(a > b),
        Le => Value::Bool(a <= b),
        Ge => Value::Bool(a >= b),
        Eq | StrictEq => Value::Bool(a == b),
        Ne | StrictNe => Value::Bool(a != b),
        BitAnd => Value::Num((to_int32(a) & to_int32(b)) as f64),
        BitOr => Value::Num((to_int32(a) | to_int32(b)) as f64),
        BitXor => Value::Num((to_int32(a) ^ to_int32(b)) as f64),
        Shl => Value::Num((to_int32(a) << (to_uint32(b) & 31)) as f64),
        Shr => Value::Num((to_int32(a) >> (to_uint32(b) & 31)) as f64),
        UShr => Value::Num((to_uint32(a) >> (to_uint32(b) & 31)) as f64),
        _ => return None,
    })
}

/// The operators on other values that need no conversion and run no code: strings added, values of one type
/// compared.
fn simple_op(op: crate::ast::BinOp, a: &Value, b: &Value) -> Option<Value> {
    use crate::ast::BinOp::*;
    if op == Add {
        let (Value::Str(x), Value::Str(y)) = (a, b) else { return None };
        return (x.len() + y.len() <= 1 << 28).then(|| Value::Str(x.concat(y)));
    }
    let strict = matches!(op, StrictEq | StrictNe);
    if !strict && !matches!(op, Eq | Ne) {
        return None;
    }
    let same = match (a, b) {
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Obj(x), Value::Obj(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Sym(x), Value::Sym(y)) => x == y,
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::BigInt(_), Value::BigInt(_)) | (Value::Empty, _) | (_, Value::Empty) => return None,
        _ if strict => false,
        _ => return None,
    };
    Some(Value::Bool(same == matches!(op, StrictEq | Eq)))
}

/// Puts a copy of a value on the stack. (One `push` for each kind: the compiler then writes it straight to its place;
/// put together first and copied as a whole, the processor waits for it.)
#[inline(always)]
fn push_copy(stack: &mut Vec<Value>, v: &Value) {
    match v {
        Value::Num(x) => stack.push(Value::Num(*x)),
        Value::Obj(o) => stack.push(Value::Obj(*o)),
        Value::Bool(b) => stack.push(Value::Bool(*b)),
        Value::Undefined => stack.push(Value::Undefined),
        Value::Str(s) => stack.push(Value::Str(s.clone())),
        other => stack.push(other.clone()),
    }
}

/// A value found by one of the quick paths: where it is, or a number that is stored nowhere.
enum Got<'a> {
    Ref(&'a Value),
    Num(f64),
}

impl Got<'_> {
    #[inline(always)]
    fn push_to(self, stack: &mut Vec<Value>) {
        match self {
            Got::Ref(v) => push_copy(stack, v),
            Got::Num(x) => stack.push(Value::Num(x)),
        }
    }
}

/// Element `i` of an array or typed array in the plain case.
#[inline]
fn quick_elem(objects: &[Option<Object>], o: ObjId, i: f64) -> Option<Got<'_>> {
    match &objects.get(o.0 as usize)?.as_ref()?.kind {
        Kind::Array(e) => {
            let at = i as usize;
            e.get(at).filter(|v| at as f64 == i && !matches!(v, Value::Empty)).map(Got::Ref)
        }
        Kind::TypedArray(v) => match crate::typed::quick_get(objects, v, i)? {
            Value::Num(x) => Some(Got::Num(x)),
            _ => None,
        },
        _ => None,
    }
}

/// Do named (not index-like) properties of this object behave like an ordinary object's?
#[inline]
fn plain_names(kind: &Kind) -> bool {
    !matches!(kind, Kind::Proxy { .. } | Kind::Namespace(_) | Kind::Host(_) | Kind::TypedArray(_))
}

/// A typed array, asked for a name that cannot be a number (`length`; not `Infinity`, `NaN`, `-0`)?
#[inline]
fn word_on_typed(kind: &Kind, k: &JsStr) -> bool {
    matches!(kind, Kind::TypedArray(_)) && matches!(k.units().first(), Some(0x61..=0x7A))
}

/// Names that begin like a number go the general way (array indices, the numeric keys of typed arrays).
#[inline]
fn index_like(k: &JsStr) -> bool {
    matches!(k.units().first(), None | Some(0x30..=0x39))
}

#[cold]
#[inline(never)]
fn has_tail(objects: &[Option<Object>], o: ObjId) -> bool {
    matches!(objects.get(o.0 as usize), Some(Some(x)) if x.private.iter().skip(1).any(|(n, _)| *n == TAIL))
}

/// A data property, own or inherited, when no code has to run to read it; `hint` = the place it was at last time.
#[inline]
fn named_get<'a>(objects: &'a [Option<Object>], o: ObjId, k: &JsStr, hint: Option<&core::cell::Cell<u32>>) -> Option<&'a Value> {
    if index_like(k) {
        return None;
    }
    let mut cur = o;
    loop {
        let obj = objects.get(cur.0 as usize)?.as_ref()?;
        if !plain_names(&obj.kind) && !word_on_typed(&obj.kind, k) {
            return None;
        }
        // (A bare closure answers for the properties of its making on the long path.)
        if obj.bare != 0 && crate::object::born_key(k) != 0 {
            return None;
        }
        match obj.props.find_hint(k, hint) {
            // (`Value::Empty`: a `prototype` not made yet.)
            Some(Prop { slot: Slot::Data(Value::Empty), .. }) => return None,
            Some(Prop { slot: Slot::Data(v), .. }) => return Some(v),
            Some(_) => return None,
            None => match obj.proto {
                Some(p) => cur = p,
                // (An object with a `tail` has more places to look.)
                None if has_tail(objects, o) => return None,
                None => return Some(&Value::Undefined),
            },
        }
    }
}

/// `named_get` on an object or a string.
#[inline]
fn value_prop<'a>(base: &Value, k: &JsStr, objects: &'a [Option<Object>], string_proto: Option<ObjId>, k_length: &PropKey, hint: Option<&core::cell::Cell<u32>>) -> Option<Got<'a>> {
    match base {
        Value::Obj(o) => match named_get(objects, *o, k, hint) {
            Some(v) => Some(Got::Ref(v)),
            None => bare_array_len(objects, *o, k, k_length),
        },
        Value::Str(s) if matches!(k_length, PropKey::Str(l) if l == k) => Some(Got::Num(s.len() as f64)),
        Value::Str(_) => named_get(objects, string_proto?, k, hint).map(Got::Ref),
        _ => None,
    }
}

/// ArraySetLength (10.4.2.4) step 17 on the elements of `obj`: those at `len` and above are deleted from the end; the
/// first that cannot be (not configurable; the dense ones all can) stops it, and its index is given. Elements below it
/// stay, dense ones too (part 318: before, the dense part was cut at `len` even then).
fn cut_elements(obj: &mut Object, len: u32) -> Option<u32> {
    let mut stop = None;
    if obj.props.index_count() > 0 {
        let mut idx: Vec<u32> = obj.props.keys().iter().filter_map(|k| k.array_index()).filter(|i| *i >= len).collect();
        idx.sort_unstable();
        while let Some(i) = idx.pop() {
            let key = PropKey::index(i);
            if !obj.props.get(&key).map(|p| p.configurable).unwrap_or(true) {
                stop = Some(i);
                break;
            }
            obj.props.remove(&key);
        }
    }
    let keep = stop.map_or(len as usize, |i| i as usize + 1);
    if let Kind::Array(e) = &mut obj.kind {
        if e.len() > keep {
            e.truncate(keep);
            // The dense part never ends with a hole.
            while matches!(e.last(), Some(Value::Empty)) {
                e.pop();
            }
        }
    }
    stop
}

/// `a.length` of a bare array (part 318), which `named_get` leaves to the long path.
#[inline]
fn bare_array_len<'a>(objects: &'a [Option<Object>], o: ObjId, k: &JsStr, k_length: &PropKey) -> Option<Got<'a>> {
    let obj = objects.get(o.0 as usize)?.as_ref()?;
    if obj.bare != 0 && matches!(obj.kind, Kind::Array(_)) && matches!(k_length, PropKey::Str(l) if l == k) {
        return Some(Got::Num(obj.alen as f64));
    }
    None
}

/// Sets the `length` of an array, bare (part 318) or not (its first key, part 280); its writability is not looked at.
#[inline]
pub(crate) fn put_array_len(obj: &mut Object, kl: &PropKey, n: f64) {
    if obj.bare != 0 {
        obj.alen = n as u32;
    } else if let Some(p) = obj.props.get_at_mut(0, kl) {
        p.slot = Slot::Data(Value::Num(n));
    }
}

/// `named_get` for a symbol.
fn symbol_get(objects: &[Option<Object>], o: ObjId, k: &PropKey) -> Option<Value> {
    let mut cur = o;
    loop {
        let obj = objects.get(cur.0 as usize)?.as_ref()?;
        if !plain_names(&obj.kind) {
            return None;
        }
        match obj.props.get(k) {
            Some(Prop { slot: Slot::Data(v), .. }) => return Some(v.clone()),
            Some(_) => return None,
            None => match obj.proto {
                Some(p) => cur = p,
                None => return Some(Value::Undefined),
            },
        }
    }
}

/// Writes a data property when nothing unusual is in the way: an own writable one, or a new one that no
/// prototype knows. False = take the general path.
#[inline]
fn named_set(objects: &mut [Option<Object>], o: ObjId, k: &JsStr, v: &Value, hint: Option<&core::cell::Cell<u32>>) -> bool {
    if index_like(k) {
        return false;
    }
    let Some(Some(obj)) = objects.get_mut(o.0 as usize) else { return false };
    // An array's length is special.
    if !plain_names(&obj.kind) || matches!(obj.kind, Kind::Array(_)) || (obj.bare != 0 && crate::object::born_key(k) != 0) {
        return false;
    }
    let mut cur = obj.proto;
    let extensible = obj.extensible;
    match obj.props.find_hint_mut(k, hint) {
        Some(Prop { slot: Slot::Data(x), writable: true, .. }) => {
            *x = v.clone();
            return true;
        }
        Some(_) => return false,
        None => {}
    }
    if !extensible {
        return false;
    }
    while let Some(p) = cur {
        let Some(Some(po)) = objects.get(p.0 as usize) else { return false };
        if !plain_names(&po.kind) || po.props.find_str(k).is_some() {
            return false;
        }
        cur = po.proto;
    }
    let Some(Some(obj)) = objects.get_mut(o.0 as usize) else { return false };
    if let Some(h) = hint {
        h.set(obj.props.places() as u32);
    }
    obj.props.insert_new(PropKey::Str(k.clone()), Prop::data(v.clone(), true, true, true));
    true
}

/// Goes on from the result of an operator at once, without putting it on the stack, while the next instructions
/// are operators on numbers or the jump of a test. Returns the place of the next instruction.
#[inline]
fn use_result(code: &Code, stack: &mut Vec<Value>, mut pc: usize, mut r: Value) -> usize {
    loop {
        match (&r, code.ops.get(pc)) {
            (Value::Num(x), Some(Op::NumBin { k, op })) => match number_op(*op, *x, *k as f64) {
                Some(v) => {
                    r = v;
                    pc += 2;
                }
                None => break,
            },
            (Value::Num(y), Some(Op::Bin(op))) => {
                let Some(Value::Num(x)) = stack.last() else { break };
                let Some(v) = number_op(*op, *x, *y) else { break };
                stack.pop();
                r = v;
                pc += 1;
            }
            (Value::Bool(b), Some(Op::JumpIfFalse(t))) => return if *b { pc + 1 } else { *t as usize },
            _ => break,
        }
    }
    stack.push(r);
    pc
}

/// Is this stack value a reference to a global (`Binding::Obj(global)` or `Binding::GlobalLex`)?
#[inline]
fn is_global_ref(v: Option<&Value>, global: ObjId) -> bool {
    match v {
        Some(Value::Obj(o)) => *o == global,
        Some(Value::Bool(true)) => true,
        _ => false,
    }
}

/// Puts `v` in a slot that should be empty; an empty slot has nothing to drop (part 369).
#[inline(always)]
fn fill_empty<T>(slot: &mut Option<T>, v: T) {
    if slot.is_none() {
        slot.get_or_insert(v);
    } else {
        *slot = Some(v);
    }
}

/// `n` slots holding `undefined`, set one by one (no `clone` per slot, part 369).
#[inline]
fn undefined_slots(n: u32) -> Vec<Value> {
    let mut v = Vec::with_capacity(n as usize);
    for _ in 0..n {
        v.push(Value::Undefined);
    }
    v
}
