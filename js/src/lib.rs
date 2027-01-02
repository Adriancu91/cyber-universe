//! cyber_js — Cyber Universe's own JavaScript engine, written from the ECMA-262 standard.
//! `no_std` + `alloc`; no external dependencies. All rights reserved.
//!
//! Pipeline (see docs/ARHITECTURA.md): source text -> lexer -> parser (AST + early errors) -> compiler
//! (bytecode) -> VM with explicit frames. The engine never panics on input: every problem comes back to the
//! host as a [`JsError`].

#![no_std]

extern crate alloc;

pub mod ast;
mod bigint;
mod builtins;
mod collections;
mod date;
mod disposable;
mod iterhelpers;
pub mod compiler;
mod hashindex;
mod json;
mod json_check;
mod exact;
mod exact_tables;
mod math;
mod mathfn;
mod object;
mod promise;
mod proxy;
mod uri;
mod selfhost;
mod extras;
mod base64;
mod shadow;
mod strings;
mod shared;
mod temporal;
mod normalize;
mod normalize_tables;
mod typed;
mod value;
pub mod vm;
pub mod lexer;
pub mod module;
pub mod parser;
mod parser_expr;
pub mod regexp;
mod regexp_builtins;
mod regex_exec;
mod wasm;
mod casefold_table;
mod unicode_props;
mod unicode_tables;

use alloc::string::String;
pub use shared::SharedBlock;
/// The version of the IANA time zone database inside the engine.
pub use temporal::TZDATA_VERSION;

/// A value crossing between the engine and the host (host objects, N3b: the DOM).
#[derive(Clone, Debug, PartialEq)]
pub enum HostValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    /// A host object, by the host's own id (the engine gives JavaScript the same object for the same id).
    Object(u64),
    /// A host function, by the host's own id.
    Function(u64),
    /// The memory of a SharedArrayBuffer, which another engine (agent) may use at the same time.
    Shared(SharedBlock),
    /// A JavaScript object, by its engine id (keep it alive with `Engine::keep_alive`).
    JsObject(u32),
    /// The bytes of an ArrayBuffer, copied (an ArrayBuffer given to the host arrives like this too).
    Bytes(alloc::vec::Vec<u8>),
    /// A list: the engine makes a new JavaScript array of it (host to engine only).
    List(alloc::vec::Vec<HostValue>),
}

/// Mathematics without `std`, for the host.
pub mod numbers {
    pub use crate::math::{acos, ceil, cos, exp, floor, pow, sin, sqrt, tan};
    pub use crate::mathfn::atan2;
}

/// Unicode normalization form NFKC of a text (used by the host for domain names).
pub fn nfkc(text: &str) -> String {
    let units: alloc::vec::Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&normalize::normalize(&units, true, true))
}

/// Everything the engine needs from the outside world goes through this trait.
/// The engine never touches clocks, files, the network or randomness by itself.
pub trait Host: core::any::Any {
    /// Output of `print(...)` (used by test262's async tests) and of console-like functions.
    fn print(&mut self, _text: &str) {}
    /// Milliseconds since the Unix epoch (UTC).
    fn now_ms(&mut self) -> f64 {
        0.0
    }
    /// May this agent wait in `Atomics.wait` ([[CanBlock]])? A page's main thread may not.
    fn can_block(&mut self) -> bool {
        false
    }
    /// Waits about `ms` milliseconds for an `Atomics.wait`; false = stop the script instead.
    fn pause(&mut self, _ms: f64) -> bool {
        false
    }
    /// Offset of local time from UTC, in milliseconds, at the given UTC time.
    fn local_tz_offset_ms(&mut self, _utc_ms: f64) -> f64 {
        0.0
    }
    /// The IANA name of the local time zone (`Europe/Bucharest`): `Date` and `Temporal.Now` then follow its
    /// rules, daylight saving time included, and `local_tz_offset_ms` is not used. Asked once; see
    /// `Engine::time_zone_changed`.
    fn time_zone(&mut self) -> Option<String> {
        None
    }
    /// 64 random bits (for `Math.random`).
    fn random_u64(&mut self) -> u64 {
        0x9E37_79B9_7F4A_7C15
    }
    /// Source text of the module named `specifier`, imported from `referrer`.
    /// Returns the resolved name and the source, or `None` when it cannot be loaded.
    fn load_module(&mut self, _specifier: &str, _referrer: &str) -> Option<(String, String)> {
        None
    }
    /// The names asked for next (`resolve_module`, `load_module`) come from modules of the window `global`.
    fn modules_for(&mut self, _global: u32) {}
    /// `import.meta.url` of a module; `None` = it has none.
    fn module_url(&mut self, _module: &str) -> Option<String> {
        None
    }
    /// `import.meta.resolve(specifier)` in the module `referrer`; `None` = the specifier is not valid.
    fn resolve_module(&mut self, _specifier: &str, _referrer: &str) -> Option<String> {
        None
    }
    /// The bytes of the module named `specifier` (`with { type: "bytes" }`), like `load_module`.
    fn load_module_bytes(&mut self, _specifier: &str, _referrer: &str) -> Option<(String, alloc::vec::Vec<u8>)> {
        None
    }
    /// A module that is not JavaScript but has a source object (`import source`), for example WebAssembly: its
    /// resolved name and the class name of the object. Asked when `load_module` does not know `specifier`.
    fn load_module_source(&mut self, _specifier: &str, _referrer: &str) -> Option<(String, String)> {
        None
    }
    /// `import()` of the module at `url` (`kind`: 0 JavaScript, 1 JSON, 2 text, 3 bytes, 5 style sheet): `true` = the host
    /// brings it and everything it imports (`Engine::module_add`), then calls `Engine::import_arrived` with `id`.
    /// `false` = the modules are asked for at once, one by one, through `load_module`.
    fn import_later(&mut self, _id: u32, _url: &str, _kind: u8) -> bool {
        false
    }
    /// Groups of indexes of the list given by the prelude tool `groups`: objects that keep each other alive, of which
    /// the host would not need one that no script holds (the nodes of a closed document). Asked by the collector
    /// while realms let go wait; a group that nothing else reaches is taken out of the list (part 373).
    fn dead_groups(&mut self) -> alloc::vec::Vec<alloc::vec::Vec<u32>> {
        alloc::vec::Vec::new()
    }
    /// Reads property `key` of host object `obj`; `None` = no such property (normal lookup goes on).
    fn host_get(&mut self, _obj: u64, _key: &str) -> Option<HostValue> {
        None
    }
    /// Writes property `key` of host object `obj`; `false` = not handled (an ordinary property is made).
    fn host_set(&mut self, _obj: u64, _key: &str, _value: HostValue) -> bool {
        false
    }
    /// Calls host function `func` with `this` (a host object or none); an error becomes a TypeError.
    fn host_call(&mut self, _func: u64, _this: Option<u64>, _args: &[HostValue]) -> Result<HostValue, String> {
        Err("not a host function".into())
    }
}

/// Limits given by the host; going over one is a clean error, never a crash.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Maximum number of VM steps for one call into the engine.
    pub max_steps: u64,
    /// Maximum depth of JavaScript calls (kept on the engine's own stack, not the host's).
    pub max_call_depth: u32,
    /// Maximum nesting while parsing (brackets, blocks, expressions).
    pub max_nesting: u32,
    /// Approximate upper bound of heap memory used by JavaScript values.
    pub max_memory_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_steps: 100_000_000, max_call_depth: 10_000, max_nesting: 1_000, max_memory_bytes: 512 << 20 }
    }
}

/// Why a call into the engine did not complete normally.
#[derive(Clone, Debug, PartialEq)]
pub enum JsError {
    /// An early error found before any code ran (always a SyntaxError).
    Syntax(String),
    /// An uncaught exception. `name` is the error's constructor name when known ("TypeError", ...).
    Thrown { name: String, message: String },
    /// The program uses something the engine does not implement yet.
    Unsupported(String),
    /// The step budget in [`Limits::max_steps`] ran out.
    StepBudget,
    /// The call depth limit was reached.
    CallDepth,
    /// The memory limit was reached.
    OutOfMemory,
}

/// A prelude read and compiled once, for many engines of the same thread (`Engine::compile_prelude`).
#[derive(Clone)]
pub struct Prelude(alloc::rc::Rc<compiler::Code>, alloc::rc::Rc<core::cell::RefCell<compiler::Strings>>);

/// One engine instance = one realm with its own global object.
pub struct Engine<H: Host> {
    vm: vm::Vm,
    limits: Limits,
    _host: core::marker::PhantomData<H>,
}

impl<H: Host> Engine<H> {
    pub fn new(host: H, limits: Limits) -> Self {
        Engine { vm: vm::Vm::new(alloc::boxed::Box::new(host), limits), limits, _host: core::marker::PhantomData }
    }

    pub fn host(&self) -> &H {
        let any: &dyn core::any::Any = &*self.vm.host;
        // The box always holds the H given to `new`.
        match any.downcast_ref::<H>() {
            Some(h) => h,
            None => unreachable!("engine host has the type it was created with"),
        }
    }

    pub fn host_mut(&mut self) -> &mut H {
        let any: &mut dyn core::any::Any = &mut *self.vm.host;
        match any.downcast_mut::<H>() {
            Some(h) => h,
            None => unreachable!("engine host has the type it was created with"),
        }
    }

    /// How many realms are in use now (the first one included); those let go count until the collector takes them.
    pub fn realms_in_use(&self) -> usize {
        self.vm.realms_in_use()
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Makes host object `id` visible to scripts as the global `name` (for example `document`).
    pub fn define_host_global(&mut self, name: &str, id: u64) {
        let o = self.vm.host_object(id, false);
        let g = self.vm.global;
        let _ = self.vm.define_own_property(g, value::PropKey::from_str(name), object::Desc::data(value::Value::Obj(o), true, false, true));
    }

    /// Keeps a JavaScript object (given to the host as `HostValue::JsObject`) from being collected.
    pub fn keep_alive(&mut self, obj: u32) {
        self.vm.roots.push(value::Value::Obj(value::ObjId(obj)));
    }

    /// Undoes one `keep_alive`.
    pub fn let_go(&mut self, obj: u32) {
        if let Some(i) = self.vm.roots.iter().rposition(|v| matches!(v, value::Value::Obj(o) if o.0 == obj)) {
            self.vm.roots.remove(i);
        }
    }

    /// Calls a JavaScript function given to the host (an event listener, for example).
    pub fn call_js(&mut self, func: u32, args: &[HostValue]) -> Result<HostValue, JsError> {
        let f = value::Value::Obj(value::ObjId(func));
        let a: alloc::vec::Vec<value::Value> = args.iter().cloned().map(|v| self.vm.from_host_value(v)).collect();
        match self.vm.call(&f, value::Value::Undefined, &a) {
            Ok(v) => Ok(self.vm.to_host_value(&v)),
            Err(e) => Err(self.vm.to_js_error(e)),
        }
    }

    /// Adds the `$262` object test262 expects from its host (used by the test runner).
    pub fn enable_test262_host(&mut self) {
        builtins::setup_test262(&mut self.vm);
    }

    /// Parses `source` as a Script (or a Module) and reports early errors, without running anything.
    pub fn check_syntax(&mut self, source: &str, is_module: bool) -> Result<(), JsError> {
        self.parse(source, is_module).map(|_| ())
    }

    fn parse(&mut self, source: &str, is_module: bool) -> Result<ast::Program, JsError> {
        parser::parse_program(source, is_module, self.limits.max_nesting).map_err(|e| {
            if e.unsupported {
                JsError::Unsupported(e.msg)
            } else {
                JsError::Syntax(alloc::format!("{} (at {})", e.msg, e.pos))
            }
        })
    }

    /// The same; the error is also kept as an object that knows its place (`take_thrown`).
    fn parse_named(&mut self, source: &str, is_module: bool, name: &str, first_line: u32) -> Result<ast::Program, JsError> {
        parser::parse_program(source, is_module, self.limits.max_nesting).map_err(|e| {
            if e.unsupported {
                return JsError::Unsupported(e.msg);
            }
            self.vm.last_thrown = Some(self.vm.syntax_error_at(source, name, first_line, &e.msg, e.pos));
            JsError::Syntax(alloc::format!("{} (at {})", e.msg, e.pos))
        })
    }

    /// The intermediate code of a Script as text (for work on the engine itself).
    pub fn disassemble(&mut self, source: &str) -> Result<String, JsError> {
        let prog = self.parse(source, false)?;
        let code = compiler::Compiler::new().compile_script(&prog, false).map_err(|e| JsError::Unsupported(e.0))?;
        let mut out = String::new();
        code.dump("script", &mut out);
        Ok(out)
    }

    /// Keeps a prelude (a script whose value is a function) to run at the start of realms: now in the first one, by
    /// `run_prelude`, and in every realm made later by the function given to it as its first argument.
    pub fn set_prelude(&mut self, p: &Prelude) {
        self.vm.prelude = Some(p.0.clone());
        if !self.vm.names_linked() {
            self.vm.link_names(p.1.clone());
        }
    }

    /// Reads and compiles a prelude.
    pub fn compile_prelude(&mut self, source: &str) -> Result<Prelude, JsError> {
        // Our own code: the bodies of its functions are read at their first call (`parser::lazy_body`).
        let src = lexer::Source::from(source);
        src.native.set(true);
        let prog = parser::parse_program(src, false, self.limits.max_nesting).map_err(|e| if e.unsupported { JsError::Unsupported(e.msg) } else { JsError::Syntax(alloc::format!("{} (at {})", e.msg, e.pos)) })?;
        // The machine's names and the code's are the same copies (part 324).
        let mut c = compiler::Compiler::new();
        let names = c.strings();
        self.vm.link_names(names.clone());
        let code = c.compile_script(&prog, true).map_err(|e| JsError::Unsupported(e.0))?;
        code.src.native.set(true);
        Ok(Prelude(code, names))
    }

    /// Runs the prelude here: its function is called with `make_realm` and `args`. `make_realm.checkpoint()` empties
    /// the job queue at once; `make_realm.script(text, global, address, line)` runs a Script in the realm of `global`;
    /// `make_realm.release(global)` says that this realm is not needed any more; the others are tools for the
    /// prelude: see `vm::unused`, `vm::set_group_list` (`groups`), `lazy_names`, `outer_object`, `watch_object`, `set_site`, `set_guard`, `enumerable`, `mix`, `put`, `brand`, `state`, `branded`. `make_realm(...more)` makes a new
    /// realm, runs the prelude there as `f(make_realm, ...more)` and returns what that returns.
    pub fn run_prelude(&mut self, args: &[HostValue]) -> Result<HostValue, JsError> {
        let maker = value::Value::Obj(self.vm.make_native("", 0, vm::make_realm, false));
        self.vm.tracks_rejections = true;
        let tools: [(&str, u32, vm::NativeTool); 38] = [
            ("parses", 1, vm::parses),
            ("checkpoint", 0, vm::checkpoint),
            ("here", 0, vm::here),
            ("tag", 0, vm::tag),
            ("place", 0, vm::place),
            ("home", 1, vm::home),
            ("rejections", 0, vm::rejections),
            ("handled", 1, vm::promise_handled),
            ("react", 3, vm::react),
            ("where", 1, vm::where_thrown),
            ("script", 2, vm::nested_script),
            ("release", 1, vm::release),
            ("outer", 2, vm::outer_object),
            ("watch", 2, vm::watch_object),
            ("site", 2, vm::set_site),
            ("fix", 2, vm::fix),
            ("lists", 3, vm::lists),
            ("guard", 2, vm::set_guard),
            ("peek", 1, vm::peek),
            ("among", 2, vm::among),
            ("weakly", 1, vm::weakly),
            ("collectSoon", 0, vm::collect_soon),
            ("caller", 0, vm::caller),
            ("entered", 0, vm::entered),
            ("unused", 3, vm::unused),
            ("groups", 1, vm::set_group_list),
            ("enumerable", 1, vm::enumerable),
            ("mix", 2, vm::mix),
            ("put", 6, vm::put),
            ("brand", 2, vm::brand),
            ("tail", 2, vm::tail),
            ("state", 1, vm::state),
            ("branded", 1, vm::branded),
            ("waiting", 3, vm::waiting),
            ("charge", 1, vm::charge_many),
            ("undetectable", 1, vm::make_undetectable),
            ("wasm", 1, wasm::copy_module),
            ("lazy", 3, vm::lazy_names),
        ];
        for (name, length, f) in tools {
            let f = self.vm.make_native(name, length, f, false);
            if name == "state" {
                // How the machine knows it (`run_simple`).
                if let Some(object::Object { kind: object::Kind::Native { data, .. }, .. }) = self.vm.obj_mut(f) {
                    *data = value::Value::Empty;
                }
            }
            if let value::Value::Obj(m) = &maker {
                let k = self.vm.atom_key(name);
                let _ = self.vm.define_own_property(*m, k, object::Desc::data(value::Value::Obj(f), false, false, false));
            }
        }
        let mut a = alloc::vec![maker];
        for v in args {
            a.push(self.vm.from_host_value(v.clone()));
        }
        match self.vm.call_prelude(&a) {
            Ok(v) => Ok(self.vm.to_host_value(&v)),
            Err(e) => Err(self.vm.to_js_error(e)),
        }
    }

    /// Like `eval_script_at`, in the realm whose global object is `global` (an engine id).
    pub fn eval_script_in(&mut self, global: u32, source: &str, name: &str, line: u32) -> Result<(), JsError> {
        let saved = self.vm.cur_realm;
        if let Some(r) = self.vm.realm_of_global(value::ObjId(global)) {
            self.vm.switch_realm(r);
        }
        let r = self.eval_script_at(source, name, line);
        self.vm.switch_realm(saved);
        r
    }

    /// Says on which line of its file the inline module `at` begins (from 1), for the lines that errors show.
    pub fn module_line(&mut self, at: usize, line: u32) {
        if let Some(m) = self.vm.modules.get_mut(at) {
            m.first_line = line.saturating_sub(1);
        }
    }

    /// Like `eval_module`, in the realm whose global object is `global`.
    pub fn eval_module_in(&mut self, global: u32, source: &str, name: &str) -> Result<(), JsError> {
        let saved = self.vm.cur_realm;
        if let Some(r) = self.vm.realm_of_global(value::ObjId(global)) {
            self.vm.switch_realm(r);
        }
        let r = self.eval_module(source, name);
        self.vm.switch_realm(saved);
        r
    }

    /// Runs `source` as a Script in the global scope.
    pub fn eval_script(&mut self, source: &str, name: &str) -> Result<(), JsError> {
        self.eval_script_at(source, name, 1)
    }

    /// Like `eval_script`; `line` = where `source` begins in its file, for the lines that errors show.
    pub fn eval_script_at(&mut self, source: &str, name: &str, line: u32) -> Result<(), JsError> {
        let first = line.saturating_sub(1);
        let prog = self.parse_named(source, false, name, first)?;
        prog.text.called(name);
        prog.text.first_line.set(first);
        prog.text.tag.set(core::mem::take(&mut self.vm.next_tag));
        let mut c = compiler::Compiler::new();
        c.referrer = Some(name.into());
        let code = c.compile_script(&prog, false).map_err(|e| JsError::Unsupported(e.0))?;
        self.vm.script_name = name.into();
        self.vm.run_script(code).map(|_| ())
    }

    /// Loads, links and evaluates `source` as a Module named `name`.
    pub fn eval_module(&mut self, source: &str, name: &str) -> Result<(), JsError> {
        let prog = self.parse_named(source, true, name, 0)?;
        prog.text.called(name);
        self.vm.script_name = name.into();
        match module::run_root(&mut self.vm, name, prog) {
            Ok(()) => Ok(()),
            Err(e) => Err(self.vm.to_js_error(e)),
        }
    }

    /// Runs `f` in the realm whose global object is `global`.
    fn within<T>(&mut self, global: u32, f: impl FnOnce(&mut vm::Vm) -> T) -> T {
        let saved = self.vm.cur_realm;
        if let Some(r) = self.vm.realm_of_global(value::ObjId(global)) {
            self.vm.switch_realm(r);
        }
        let r = f(&mut self.vm);
        self.vm.switch_realm(saved);
        r
    }

    /// For hosts that bring modules by themselves: reads the module with this address in the realm of `global` (once) and
    /// answers its place, for `module_wants` and `module_run`. Its faults come out when it is run or imported. `shared` =
    /// other modules may import it. `base` = where it really came from ("" = `url`).
    pub fn module_add(&mut self, global: u32, url: &str, base: &str, kind: u8, text: &str, shared: bool) -> Result<usize, JsError> {
        self.within(global, |vm| module::add(vm, url, base, kind, text, shared).map_err(|e| vm.to_js_error(e)))
    }

    /// Is the text of module `at` (or of what it names) wrong? Then it can only give its error.
    pub fn module_broken(&self, at: usize) -> bool {
        self.vm.modules.get(at).is_none_or(|m| m.broken)
    }

    /// The modules that module `at` imports: address, kind.
    pub fn module_wants(&mut self, global: u32, at: usize) -> alloc::vec::Vec<(String, u8)> {
        self.within(global, |vm| module::wants(vm, at))
    }

    /// Runs module `at` (at most once: the second time only its error comes back). The graph has to be here. A promise
    /// (an engine id) = it still waits for something.
    pub fn module_run(&mut self, global: u32, at: usize) -> Result<Option<u32>, JsError> {
        self.within(global, |vm| {
            if at >= vm.modules.len() {
                return Ok(None);
            }
            module::run(vm, at).map(|p| p.map(|p| p.0)).map_err(|e| vm.to_js_error(e))
        })
    }

    /// The answer to `Host::import_later`: the modules of import `id` are all here, or could not be brought.
    pub fn import_arrived(&mut self, id: u32, ok: bool) -> Result<(), JsError> {
        module::import_arrived(&mut self.vm, id, ok).map_err(|e| self.vm.to_js_error(e))
    }

    /// A number of the host's for the next script or module it gives (0 = none): what `import()` in that code asks for
    /// can be told apart by it (`import_tag`).
    pub fn set_script_tag(&mut self, tag: u32) {
        self.vm.next_tag = tag;
    }

    /// The tag of the script that asked for import `id`.
    pub fn import_tag(&self, id: u32) -> u32 {
        self.vm.imports.iter().find(|x| x.id == id).map_or(0, |x| x.tag)
    }

    /// The module or script that asks for import `id`, by its name ("" = not known).
    pub fn import_referrer(&self, id: u32) -> &str {
        self.vm.imports.iter().find(|x| x.id == id).map_or("", |x| &x.referrer)
    }

    /// The global object of the realm where import `id` was asked for.
    pub fn import_global(&self, id: u32) -> Option<u32> {
        let r = self.vm.imports.iter().find(|x| x.id == id)?.realm;
        if r == self.vm.cur_realm { Some(self.vm.global.0) } else { self.vm.realms.get(r as usize).map(|s| s.global.0) }
    }

    /// The function that makes the object of a style sheet module out of its text, the global object of its realm and its address.
    pub fn set_sheet_maker(&mut self, f: u32) {
        self.vm.sheet_maker = Some(value::ObjId(f));
    }

    /// A new task begins (a timer, an event, a script of the page): the step budget starts again.
    pub fn new_task(&mut self) {
        self.vm.steps = 0;
        self.vm.stopping = None;
        self.vm.kept.clear();
    }

    /// The value of the last uncaught exception (for `window.onerror`), once.
    pub fn take_thrown(&mut self) -> Option<HostValue> {
        let v = self.vm.last_thrown.take()?;
        Some(self.vm.to_host_value(&v))
    }

    /// The host's time zone is another one now: `Host::time_zone` will be asked again.
    pub fn time_zone_changed(&mut self) {
        self.vm.local_zone = None;
    }

    /// Are there `Atomics.waitAsync` promises not settled yet? Then `run_jobs` has to be called again later.
    pub fn has_waits(&self) -> bool {
        !self.vm.waits.is_empty()
    }

    /// Is there something new for the prelude's `rejections()`?
    pub fn has_rejections(&self) -> bool {
        !self.vm.rejected.is_empty() || !self.vm.handled_late.is_empty()
    }

    /// Do promise jobs wait?
    pub fn has_jobs(&self) -> bool {
        !self.vm.jobs.is_empty()
    }

    /// Runs queued jobs (promise reactions) until the queue is empty.
    pub fn run_jobs(&mut self) -> Result<(), JsError> {
        self.vm.in_jobs = true;
        let r = self.take_jobs(usize::MAX);
        self.vm.in_jobs = false;
        r
    }

    /// Runs only the first of them: right after `import_arrived`, the module itself.
    pub fn run_first_job(&mut self) -> Result<(), JsError> {
        self.vm.in_jobs = true;
        let r = self.take_jobs(1);
        self.vm.in_jobs = false;
        r
    }

    fn take_jobs(&mut self, most: usize) -> Result<(), JsError> {
        for _ in 0..most {
            let Some(job) = self.vm.next_job() else { break };
            if let Err(e) = self.vm.charge() {
                self.vm.jobs.clear();
                return Err(self.vm.to_js_error(e));
            }
            if let Err(e) = promise::run_job(&mut self.vm, job) {
                if self.vm.fatal.is_some() {
                    self.vm.jobs.clear();
                    return Err(self.vm.to_js_error(e));
                }
                // An error escaping a job is reported to the host and the queue goes on (HostReportErrors).
            }
        }
        Ok(())
    }
}
