//! Module records, loading and linking (ECMA-262 16.2.1): the module graph is loaded through the host and every
//! import / indirect export is resolved (ResolveExport) before anything runs. Errors here are SyntaxErrors
//! thrown at link time.

use crate::ast::*;
use crate::object::{Kind, Object, Prop, NativeFn};
use crate::value::{JsStr, ObjId, PropKey, Value};
use crate::vm::{EnvId, Res, Vm};
use crate::JsError;
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Request {
    pub specifier: String,
    /// The module type: 0 JavaScript, 1 JSON, 2 text, 3 bytes (`with { type: "..." }`).
    pub json: u8,
    /// Requested with `import defer`: linked, but evaluated only on first use of its namespace.
    pub defer: bool,
    /// Requested with `import source`: loaded, but neither linked nor evaluated.
    pub source: bool,
}

#[derive(Clone, Debug)]
pub enum ImportName {
    Name(String),
    Namespace,
    /// `import defer * as ns`.
    DeferredNamespace,
    /// `import source x`.
    Source,
}

#[derive(Clone, Debug)]
pub struct ImportEntry {
    pub request: usize,
    pub import: ImportName,
    pub local: String,
}

#[derive(Clone, Debug)]
pub struct ExportEntry {
    /// An indirect export of the requested module's source object (`import source x …; export { x }`).
    pub source: bool,
    pub export: Option<String>,
    pub request: Option<usize>,
    /// For an indirect export, the name imported from `request` (`None` = `*` namespace or star export).
    pub import: Option<String>,
    pub local: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ModuleRecord {
    pub name: String,
    pub requests: Vec<Request>,
    /// Index of the loaded module for each request.
    pub loaded: Vec<usize>,
    pub imports: Vec<ImportEntry>,
    pub local_exports: Vec<ExportEntry>,
    pub indirect_exports: Vec<ExportEntry>,
    pub star_exports: Vec<ExportEntry>,
    /// 0 JavaScript, 1 JSON module, 2 text module, 3 bytes (synthetic modules with one `default` export), 4 a
    /// module of the host with a source object and no exports.
    pub json: u8,
}

fn name_of(m: &ModuleName) -> String {
    match m {
        ModuleName::Ident(s) => s.clone(),
        ModuleName::Str(v) => String::from_utf16_lossy(v),
    }
}

fn syntax(msg: &str) -> JsError {
    JsError::Thrown { name: "SyntaxError".into(), message: msg.to_string() }
}

const NO_TYPE: &str = "unsupported module type";

fn request_of(reqs: &mut Vec<Request>, spec: &Str16, attrs: &[(ModuleName, Str16)], phase: u8) -> Result<usize, JsError> {
    let mut json = 0;
    for (k, v) in attrs {
        // HostGetSupportedImportAttributes: only `type` is supported, with the values "json", "text" and "bytes".
        if name_of(k) != "type" {
            return Err(syntax("unsupported import attribute"));
        }
        json = match String::from_utf16_lossy(v).as_str() {
            "json" => 1,
            "text" => 2,
            "bytes" => 3,
            "css" => 5,
            _ => return Err(syntax(NO_TYPE)),
        };
    }
    let specifier = String::from_utf16_lossy(spec);
    let (defer, source) = (phase == 1, phase == 2);
    if let Some(i) = reqs.iter().position(|r| r.specifier == specifier && r.json == json && r.defer == defer && r.source == source) {
        return Ok(i);
    }
    reqs.push(Request { specifier, json, defer, source });
    Ok(reqs.len() - 1)
}

/// Builds the import / export entries of a parsed module (ParseModule steps 4-10).
pub fn record_of(name: &str, prog: &Program) -> Result<ModuleRecord, JsError> {
    let mut m = ModuleRecord { name: name.to_string(), ..ModuleRecord::default() };
    let mut exports: Vec<ExportEntry> = Vec::new();
    for s in &prog.body {
        match s {
            Stmt::Import(d) => {
                let r = request_of(&mut m.requests, &d.specifier, &d.attributes, d.phase)?;
                if d.phase == 1 {
                    if let Some(l) = &d.namespace {
                        m.imports.push(ImportEntry { request: r, import: ImportName::DeferredNamespace, local: l.clone() });
                    }
                    continue;
                }
                if d.phase == 2 {
                    // Source phase import: the module's source object, not a binding of it.
                    if let Some(l) = &d.default {
                        m.imports.push(ImportEntry { request: r, import: ImportName::Source, local: l.clone() });
                    }
                    continue;
                }
                if let Some(l) = &d.default {
                    m.imports.push(ImportEntry { request: r, import: ImportName::Name("default".into()), local: l.clone() });
                }
                if let Some(l) = &d.namespace {
                    m.imports.push(ImportEntry { request: r, import: ImportName::Namespace, local: l.clone() });
                }
                for (imp, local) in &d.named {
                    m.imports.push(ImportEntry { request: r, import: ImportName::Name(name_of(imp)), local: local.clone() });
                }
            }
            Stmt::Export(e) => match &**e {
                ExportDecl::Named { specs, from: Some((spec, attrs)) } => {
                    let r = request_of(&mut m.requests, spec, attrs, 0)?;
                    for (local, exported) in specs {
                        exports.push(ExportEntry { source: false, export: Some(name_of(exported)), request: Some(r), import: Some(name_of(local)), local: None });
                    }
                }
                ExportDecl::Named { specs, from: None } => {
                    for (local, exported) in specs {
                        exports.push(ExportEntry { source: false, export: Some(name_of(exported)), request: None, import: None, local: Some(name_of(local)) });
                    }
                }
                ExportDecl::All { alias, from, attributes } => {
                    let r = request_of(&mut m.requests, from, attributes, 0)?;
                    match alias {
                        Some(a) => exports.push(ExportEntry { source: false, export: Some(name_of(a)), request: Some(r), import: None, local: None }),
                        None => m.star_exports.push(ExportEntry { source: false, export: None, request: Some(r), import: None, local: None }),
                    }
                }
                ExportDecl::Decl(d) => {
                    let mut names = Vec::new();
                    match d {
                        Stmt::Var(_, decls) => {
                            for v in decls {
                                crate::parser::bound_names(&v.target, &mut names);
                            }
                        }
                        Stmt::Function(f) => names.extend(f.name.clone()),
                        Stmt::Class(c) => names.extend(c.name.clone()),
                        _ => {}
                    }
                    for n in names {
                        exports.push(ExportEntry { source: false, export: Some(n.clone()), request: None, import: None, local: Some(n) });
                    }
                }
                ExportDecl::Default(_) => {
                    exports.push(ExportEntry { source: false, export: Some("default".into()), request: None, import: None, local: Some("*default*".into()) });
                }
                ExportDecl::DefaultDecl(d) => {
                    let local = match d {
                        Stmt::Function(f) => f.name.clone(),
                        Stmt::Class(c) => c.name.clone(),
                        _ => None,
                    };
                    exports.push(ExportEntry { source: false, export: Some("default".into()), request: None, import: None, local: Some(local.unwrap_or_else(|| "*default*".into())) });
                }
            },
            _ => {}
        }
    }
    // Local exports of imported bindings become indirect exports (ParseModule step 10).
    for e in exports {
        if e.request.is_some() {
            if e.import.is_none() && e.export.is_some() {
                m.indirect_exports.push(e); // export * as ns from
            } else {
                m.indirect_exports.push(e);
            }
            continue;
        }
        let local = e.local.clone().unwrap_or_default();
        match m.imports.iter().find(|i| i.local == local) {
            None => m.local_exports.push(e),
            Some(ie) => match &ie.import {
                // A re-exported namespace import is an indirect `export * as` (ParseModule step 10.a.ii).
                ImportName::Namespace => m.indirect_exports.push(ExportEntry { source: false, export: e.export, request: Some(ie.request), import: None, local: None }),
                // A re-exported deferred namespace stays a local binding holding that object.
                ImportName::DeferredNamespace => m.local_exports.push(e),
                ImportName::Source => m.indirect_exports.push(ExportEntry { source: true, export: e.export, request: Some(ie.request), import: None, local: None }),
                ImportName::Name(n) => m.indirect_exports.push(ExportEntry { source: false, export: e.export, request: Some(ie.request), import: Some(n.clone()), local: None }),
            },
        }
    }
    Ok(m)
}

#[derive(Clone, PartialEq, Debug)]
enum Resolved {
    Binding(usize, String),
    Namespace(usize),
    Source(usize),
    Ambiguous,
}

/// ResolveExport (16.2.1.6.3).
fn resolve_export(mods: &[ModInst], m: usize, name: &str, set: &mut Vec<(usize, String)>) -> Option<Resolved> {
    if set.iter().any(|(mm, n)| *mm == m && n == name) {
        return None; // circular import request
    }
    if set.len() > 100_000 {
        return None;
    }
    set.push((m, name.to_string()));
    let rec = &mods[m].rec;
    if rec.json == 4 {
        return None;
    }
    if rec.json != 0 {
        return if name == "default" { Some(Resolved::Binding(m, "default".into())) } else { None };
    }
    for e in &rec.local_exports {
        if e.export.as_deref() == Some(name) {
            return Some(Resolved::Binding(m, e.local.clone().unwrap_or_default()));
        }
    }
    for e in &rec.indirect_exports {
        if e.export.as_deref() != Some(name) {
            continue;
        }
        let target = *rec.loaded.get(e.request?)?;
        return match &e.import {
            None if e.source => Some(Resolved::Source(target)),
            None => Some(Resolved::Namespace(target)),
            Some(imp) => resolve_export(mods, target, imp, set),
        };
    }
    if name == "default" {
        return None;
    }
    let mut star: Option<Resolved> = None;
    for e in &rec.star_exports {
        let target = *rec.loaded.get(e.request?)?;
        match resolve_export(mods, target, name, set) {
            Some(Resolved::Ambiguous) => return Some(Resolved::Ambiguous),
            Some(r) => match &star {
                None => star = Some(r),
                Some(s) if *s != r => return Some(Resolved::Ambiguous),
                _ => {}
            },
            None => {}
        }
    }
    star
}


// ---------------------------------------------------------------------- module instances (run time)

/// A loaded module: its record, compiled body (a suspended generator), environment and state.
pub struct ModInst {
    /// Every realm has modules of its own.
    pub realm: u32,
    pub rec: ModuleRecord,
    pub prog: Option<Program>,
    pub json_text: Option<String>,
    /// The contents of a `bytes` module, until it is instantiated.
    pub bytes: Vec<u8>,
    /// The requested modules are loaded (rec.loaded is complete).
    pub fetched: bool,
    /// The module body: a generator object suspended at its start (InitializeEnvironment done).
    pub body: Value,
    pub env: Option<EnvId>,
    /// Names of the module environment's bindings and their slots.
    pub slots: Vec<(String, u32)>,
    pub ns: Option<ObjId>,
    /// The deferred namespace (`import defer`), a different object from `ns`.
    pub dns: Option<ObjId>,
    pub meta: Option<ObjId>,
    /// [[ModuleSource]]
    pub source: Option<ObjId>,
    /// 0 loaded, 1 linked, 2 evaluating, 3 evaluated, 4 evaluated with an error, 5 evaluating-async.
    pub status: u8,
    /// [[DFSAncestorIndex]], [[PendingAsyncDependencies]], [[AsyncParentModules]], [[CycleRoot]].
    pub ancestor: usize,
    pub pending: usize,
    pub parents: Vec<usize>,
    pub cycle_root: Option<usize>,
    /// [[AsyncEvaluationOrder]] while it is an integer (None = unset or done).
    pub order: Option<u64>,
    /// The promise of [[TopLevelCapability]].
    pub promise: Option<ObjId>,
    pub error: Value,
    /// Has top-level await (its body is an async generator).
    pub tla: bool,
    /// It could not be read: `error` says why, every time it is asked for.
    pub broken: bool,
    /// Where it came from, when that is not its name (a redirect): what it imports goes by this address.
    pub base: String,
    /// Line of its file on which an inline module begins, from 0.
    pub first_line: u32,
    pub tag: u32,
    /// An inline script: no module can import it.
    pub hidden: bool,
}

/// A dynamic import that waits for the host to bring its modules (`Host::import_later`).
pub struct Parked {
    pub id: u32,
    pub realm: u32,
    promise: ObjId,
    specifier: String,
    pub(crate) referrer: String,
    json: u8,
    phase: u8,
    pub tag: u32,
}

impl Parked {
    pub fn promise(&self) -> Value {
        Value::Obj(self.promise)
    }
}

impl ModInst {
    /// The address that the names in it are relative to.
    fn address(&self) -> String {
        if self.base.is_empty() { self.rec.name.clone() } else { self.base.clone() }
    }
    /// Its realm is gone: nothing of it is needed, only its place.
    pub fn clear(&mut self) {
        *self = ModInst { status: 4, fetched: true, realm: u32::MAX, ..new_inst(ModuleRecord::default(), None, None) };
    }
    pub fn trace(&self, out: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        out.push(self.body.clone());
        out.push(self.error.clone());
        out.extend(self.ns.map(Value::Obj));
        out.extend(self.dns.map(Value::Obj));
        out.extend(self.meta.map(Value::Obj));
        out.extend(self.source.map(Value::Obj));
        out.extend(self.promise.map(Value::Obj));
        envs.extend(self.env);
    }
}

/// A module namespace exotic object (10.4.6): sorted export names and, for each, an `ImportRef` or a namespace.
pub struct Namespace {
    pub module: u32,
    /// A deferred namespace: string keys (but "then") evaluate the module first.
    pub deferred: bool,
    pub names: Vec<JsStr>,
    pub refs: Vec<Value>,
}

fn syntax_err(vm: &mut Vm, msg: &str) -> Value {
    vm.make_error("SyntaxError", msg)
}

fn new_inst(rec: ModuleRecord, prog: Option<Program>, json_text: Option<String>) -> ModInst {
    ModInst {
        realm: 0,
        rec,
        prog,
        json_text,
        bytes: Vec::new(),
        fetched: false,
        body: Value::Undefined,
        env: None,
        slots: Vec::new(),
        ns: None,
        dns: None,
        meta: None,
        source: None,
        status: 0,
        ancestor: 0,
        pending: 0,
        parents: Vec::new(),
        cycle_root: None,
        order: None,
        promise: None,
        error: Value::Undefined,
        tla: false,
        broken: false,
        base: String::new(),
        first_line: 0,
        tag: 0,
        hidden: false,
    }
}

/// Which window the next names of modules are for: each has its own import map.
fn tell_window(vm: &mut Vm) {
    let global = vm.global.0;
    vm.host.modules_for(global);
}

fn resolve(vm: &mut Vm, specifier: &str, referrer: &str) -> Option<String> {
    tell_window(vm);
    vm.host.resolve_module(specifier, referrer)
}

/// Finds or loads module `specifier` (as JSON or not) requested from `referrer`; returns its index.
fn fetch_one(vm: &mut Vm, specifier: &str, referrer: &str, json: u8) -> Res<usize> {
    // Already here: no need to ask the host for its text again.
    if let Some(name) = resolve(vm, specifier, referrer) {
        if let Some(k) = known(vm, &name, json) {
            if vm.modules[k].broken {
                return Err(vm.modules[k].error.clone());
            }
            return Ok(k);
        }
    }
    let mut bytes = Vec::new();
    let loaded = if json == 3 {
        vm.host.load_module_bytes(specifier, referrer).map(|(name, data)| {
            bytes = data;
            (name, String::new())
        })
    } else {
        tell_window(vm);
        vm.host.load_module(specifier, referrer)
    };
    let Some((resolved, source)) = loaded else {
        if json == 0 {
            if let Some((resolved, class)) = vm.host.load_module_source(specifier, referrer) {
                if let Some(k) = vm.modules.iter().position(|m| m.realm == vm.cur_realm && m.rec.name == resolved && m.rec.json == 4) {
                    return Ok(k);
                }
                let src = crate::builtins::new_module_source(vm, &class)?;
                let mut i = new_inst(ModuleRecord { name: resolved, json: 4, ..ModuleRecord::default() }, None, Some(String::new()));
                i.fetched = true;
                i.source = Some(src);
                i.realm = vm.cur_realm;
                vm.modules.push(i);
                return Ok(vm.modules.len() - 1);
            }
        }
        let m = if specifier.starts_with(['.', '/']) || specifier.contains(':') { alloc::format!("Failed to fetch dynamically imported module: {specifier}") } else { alloc::format!("Failed to resolve module specifier '{specifier}'") };
        let e = vm.make_error("TypeError", &m);
        return Err(e);
    };
    if let Some(k) = vm.modules.iter().position(|m| m.realm == vm.cur_realm && m.rec.name == resolved && m.rec.json == json) {
        return Ok(k);
    }
    read(vm, resolved, &source, bytes, json)
}

/// The module `name` of the running realm, if it was already read.
pub fn known(vm: &Vm, name: &str, json: u8) -> Option<usize> {
    vm.modules.iter().position(|m| m.realm == vm.cur_realm && m.rec.json == json && !m.hidden && m.rec.name == name)
}

/// Reads the text of a module and puts it among the known ones.
fn read(vm: &mut Vm, resolved: String, source: &str, bytes: Vec<u8>, json: u8) -> Res<usize> {
    let mut inst = if json != 0 {
        if json == 1 && !crate::json_check::is_valid_json(source) {
            return Err(vm.syntax_error_at(source, &resolved, 0, "invalid JSON module", 0));
        }
        let mut i = new_inst(ModuleRecord { name: resolved, json, ..ModuleRecord::default() }, None, Some(source.to_string()));
        i.fetched = true;
        i.bytes = bytes;
        i
    } else {
        let prog = match crate::parser::parse_program(source, true, vm.limits.max_nesting) {
            Ok(p) => p,
            Err(e) if e.unsupported => return vm.fatal(JsError::Unsupported(e.msg)),
            Err(e) => return Err(vm.syntax_error_at(source, &resolved, 0, &e.msg, e.pos)),
        };
        let rec = match record_of(&resolved, &prog) {
            Ok(r) => r,
            Err(JsError::Thrown { message, .. }) => return Err(syntax_err(vm, &message)),
            Err(e) => return vm.fatal(e),
        };
        new_inst(rec, Some(prog), None)
    };
    if vm.modules.len() > 10_000 {
        return vm.fatal(JsError::OutOfMemory);
    }
    inst.realm = vm.cur_realm;
    vm.modules.push(inst);
    Ok(vm.modules.len() - 1)
}

/// LoadRequestedModules: loads every module reachable from `root`.
fn fetch_graph(vm: &mut Vm, root: usize) -> Res<()> {
    let mut queue = alloc::vec![root];
    let mut seen = alloc::vec![false; vm.modules.len()];
    while let Some(m) = queue.pop() {
        if seen.get(m) == Some(&true) {
            continue;
        }
        if m >= seen.len() {
            seen.resize(vm.modules.len(), false);
        }
        seen[m] = true;
        if vm.modules[m].fetched {
            // What it needs may have failed the last time.
            if vm.modules[m].status == 0 {
                let rec = &vm.modules[m].rec;
                queue.extend(rec.loaded.iter().zip(&rec.requests).filter(|(_, r)| !r.source).map(|(k, _)| *k));
            }
            continue;
        }
        let reqs = vm.modules[m].rec.requests.clone();
        let referrer = vm.modules[m].address();
        let mut loaded = Vec::new();
        for r in reqs {
            vm.charge()?;
            let k = fetch_one(vm, &r.specifier, &referrer, r.json)?;
            loaded.push(k);
            if !r.source {
                queue.push(k);
            }
        }
        vm.modules[m].rec.loaded = loaded;
        vm.modules[m].fetched = true;
    }
    Ok(())
}

/// Modules reachable from `root` that are not linked yet.
fn unlinked(vm: &Vm, root: usize) -> Vec<usize> {
    let mut seen = alloc::vec![false; vm.modules.len()];
    let mut out = Vec::new();
    let mut stack = alloc::vec![root];
    while let Some(m) = stack.pop() {
        if seen[m] || vm.modules[m].status != 0 {
            continue;
        }
        seen[m] = true;
        out.push(m);
        let rec = &vm.modules[m].rec;
        stack.extend(rec.loaded.iter().zip(&rec.requests).filter(|(_, r)| !r.source).map(|(k, _)| *k));
    }
    out
}

/// Link (16.2.1.5.1): resolves every import / re-export, creates the module environments, fills the imports.
pub fn link(vm: &mut Vm, root: usize) -> Res<()> {
    let list = unlinked(vm, root);
    for &m in &list {
        for i in 0..vm.modules[m].rec.indirect_exports.len() {
            let Some(name) = vm.modules[m].rec.indirect_exports[i].export.clone() else { continue };
            match resolve_export(&vm.modules, m, &name, &mut Vec::new()) {
                Some(Resolved::Ambiguous) | None => {
                    let rec = &vm.modules[m].rec;
                    let from = rec.indirect_exports[i].request.and_then(|r| rec.requests.get(r)).map_or(String::new(), |r| alloc::format!(" '{}'", r.specifier));
                    return Err(syntax_err(vm, &alloc::format!("The requested module{from} does not provide an export named '{name}'")));
                }
                _ => {}
            }
        }
        for i in 0..vm.modules[m].rec.imports.len() {
            let ie = vm.modules[m].rec.imports[i].clone();
            let Some(&target) = vm.modules[m].rec.loaded.get(ie.request) else { continue };
            if matches!(ie.import, ImportName::Source) {
                source_object(vm, target)?;
            }
            if let ImportName::Name(n) = &ie.import {
                match resolve_export(&vm.modules, target, n.as_str(), &mut Vec::new()) {
                    Some(Resolved::Ambiguous) => return Err(syntax_err(vm, &alloc::format!("The requested module '{}' contains conflicting star exports for name '{n}'", vm.modules[m].rec.requests[ie.request].specifier))),
                    None => return Err(syntax_err(vm, &alloc::format!("The requested module '{}' does not provide an export named '{n}'", vm.modules[m].rec.requests[ie.request].specifier))),
                    _ => {}
                }
            }
        }
    }
    for &m in &list {
        instantiate(vm, m)?;
    }
    for &m in &list {
        for i in 0..vm.modules[m].rec.imports.len() {
            let ie = vm.modules[m].rec.imports[i].clone();
            let Some(&target) = vm.modules[m].rec.loaded.get(ie.request) else { continue };
            let v = match &ie.import {
                ImportName::Namespace => Value::Obj(namespace(vm, target)?),
                ImportName::DeferredNamespace => Value::Obj(deferred_namespace(vm, target)?),
                ImportName::Source => Value::Obj(source_object(vm, target)?),
                ImportName::Name(n) => match resolve_export(&vm.modules, target, n.as_str(), &mut Vec::new()) {
                    Some(Resolved::Binding(bm, local)) => binding_ref(vm, bm, &local),
                    Some(Resolved::Namespace(nm)) => Value::Obj(namespace(vm, nm)?),
                    Some(Resolved::Source(sm)) => Value::Obj(source_object(vm, sm)?),
                    _ => Value::Undefined,
                },
            };
            let slot = vm.modules[m].slots.iter().find(|(n, _)| *n == ie.local).map(|(_, s)| *s);
            if let (Some(env), Some(slot)) = (vm.modules[m].env, slot) {
                if let Some(e) = vm.env_mut(env) {
                    if let Some(x) = e.slots.get_mut(slot as usize) {
                        *x = v;
                    }
                }
            }
        }
    }
    for &m in &list {
        vm.modules[m].status = 1;
    }
    Ok(())
}

/// [[ModuleSource]] of module `m`; JavaScript modules have none.
fn source_object(vm: &mut Vm, m: usize) -> Res<ObjId> {
    match vm.modules[m].source {
        Some(s) => Ok(s),
        None => Err(syntax_err(vm, "this module has no source phase representation")),
    }
}

/// InitializeEnvironment: compiles the body and runs it up to its start (hoisted functions, TDZ bindings).
fn instantiate(vm: &mut Vm, m: usize) -> Res<()> {
    if vm.modules[m].env.is_some() {
        return Ok(());
    }
    if vm.modules[m].rec.json == 4 {
        vm.modules[m].env = Some(vm.alloc_env(None, 0, None));
        return Ok(());
    }
    if let Some(text) = vm.modules[m].json_text.clone() {
        let v = if vm.modules[m].rec.json == 3 {
            let data = core::mem::take(&mut vm.modules[m].bytes);
            crate::typed::immutable_bytes(vm, &data)?
        } else if vm.modules[m].rec.json == 5 {
            // A style sheet: only a page knows how to make one.
            let Some(f) = vm.sheet_maker else { return Err(syntax_err(vm, "unsupported module type")) };
            let (global, address) = (vm.global, Value::str(&vm.modules[m].address()));
            vm.call(&Value::Obj(f), Value::Undefined, &[Value::Str(JsStr::from_str(&text)), Value::Obj(global), address])?
        } else if vm.modules[m].rec.json == 2 {
            Value::Str(JsStr::from_str(&text))
        } else {
            crate::json::json_parse(vm, Value::Undefined, &[Value::Str(JsStr::from_str(&text))], None)?
        };
        let env = vm.alloc_env(None, 1, None);
        if let Some(e) = vm.env_mut(env) {
            e.slots[0] = v;
        }
        vm.modules[m].env = Some(env);
        vm.modules[m].slots = alloc::vec![("default".into(), 0)];
        return Ok(());
    }
    let Some(prog) = vm.modules[m].prog.take() else { return vm.type_error("module has no source") };
    prog.text.called(&vm.modules[m].address());
    prog.text.first_line.set(vm.modules[m].first_line);
    prog.text.tag.set(vm.modules[m].tag);
    let imports: Vec<(String, bool)> = vm.modules[m].rec.imports.iter().map(|i| (i.local.clone(), matches!(i.import, ImportName::Namespace | ImportName::DeferredNamespace))).collect();
    let mut c = crate::compiler::Compiler::new();
    c.referrer = Some(vm.modules[m].address());
    let (t, tla) = match c.compile_module(&prog, imports, m as u32) {
        Ok(x) => x,
        Err(e) => return vm.fatal(JsError::Unsupported(e.0)),
    };
    let genv = vm.global_env;
    let f = vm.make_closure(&t, genv);
    let g = vm.call(&Value::Obj(f), Value::Undefined, &[])?;
    let env = match &g {
        Value::Obj(go) => match &vm.obj(*go).kind {
            Kind::Generator(gs) => gs.frame.as_ref().map(|fr| fr.env),
            _ => None,
        },
        _ => None,
    };
    let Some(env) = env else { return vm.type_error("module body did not start") };
    let slots: Vec<(String, u32)> = match vm.env(env).and_then(|e| e.scope.clone()) {
        Some(sc) => sc.names.iter().filter(|(_, k, _)| *k != crate::compiler::BKind::Hidden).map(|(n, _, s)| (n.to_rust(), *s)).collect(),
        None => Vec::new(),
    };
    let mi = &mut vm.modules[m];
    mi.body = g;
    mi.env = Some(env);
    mi.slots = slots;
    mi.tla = tla;
    Ok(())
}

/// An `ImportRef` to binding `local` of module `m`.
fn binding_ref(vm: &mut Vm, m: usize, local: &str) -> Value {
    let env = vm.modules[m].env;
    let slot = vm.modules[m].slots.iter().find(|(n, _)| n == local).map(|(_, s)| *s);
    match (env, slot) {
        (Some(env), Some(slot)) => Value::Obj(vm.alloc(Object::new(None, Kind::ImportRef { env, slot }))),
        _ => Value::Undefined,
    }
}

/// GetExportedNames (16.2.1.6.2).
fn exported_names(vm: &Vm, m: usize, set: &mut Vec<usize>) -> Vec<String> {
    if set.contains(&m) {
        return Vec::new();
    }
    set.push(m);
    let rec = &vm.modules[m].rec;
    if rec.json == 4 {
        return Vec::new();
    }
    if rec.json != 0 {
        return alloc::vec!["default".into()];
    }
    let mut names: Vec<String> = Vec::new();
    for e in rec.local_exports.iter().chain(rec.indirect_exports.iter()) {
        if let Some(n) = &e.export {
            names.push(n.clone());
        }
    }
    for e in &rec.star_exports {
        let Some(&t) = e.request.and_then(|r| rec.loaded.get(r)) else { continue };
        for n in exported_names(vm, t, set) {
            if n != "default" && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// GetModuleNamespace (16.2.1.11).
pub fn namespace(vm: &mut Vm, m: usize) -> Res<ObjId> {
    if let Some(ns) = vm.modules[m].ns {
        return Ok(ns);
    }
    make_namespace(vm, m, false)
}

/// The deferred namespace of module `m` (import defer proposal).
pub fn deferred_namespace(vm: &mut Vm, m: usize) -> Res<ObjId> {
    if let Some(ns) = vm.modules[m].dns {
        return Ok(ns);
    }
    make_namespace(vm, m, true)
}

fn make_namespace(vm: &mut Vm, m: usize, deferred: bool) -> Res<ObjId> {
    let o = vm.alloc(Object::new(None, Kind::Namespace(Box::new(Namespace { module: m as u32, deferred, names: Vec::new(), refs: Vec::new() }))));
    let tag = vm.wk.to_string_tag;
    if let Some(obj) = vm.obj_mut(o) {
        obj.extensible = false;
        obj.props.insert(PropKey::Sym(tag), Prop::data(Value::str(if deferred { "Deferred Module" } else { "Module" }), false, false, false));
    }
    if deferred {
        vm.modules[m].dns = Some(o);
    } else {
        vm.modules[m].ns = Some(o);
    }
    let names = exported_names(vm, m, &mut Vec::new());
    let mut list: Vec<(JsStr, Value)> = Vec::new();
    for n in names {
        vm.charge()?;
        let r = match resolve_export(&vm.modules, m, &n, &mut Vec::new()) {
            Some(Resolved::Binding(bm, local)) => binding_ref(vm, bm, &local),
            Some(Resolved::Namespace(nm)) => Value::Obj(namespace(vm, nm)?),
            // A source object is there from the start; a module without one fails when it is linked.
            Some(Resolved::Source(sm)) => match vm.modules[sm].source {
                Some(s) => Value::Obj(s),
                None => continue,
            },
            _ => continue,
        };
        list.push((JsStr::from_str(&n), r));
    }
    list.sort_by(|a, b| a.0.units().cmp(b.0.units()));
    if let Some(Object { kind: Kind::Namespace(ns), .. }) = vm.obj_mut(o) {
        for (n, r) in list {
            ns.names.push(n);
            ns.refs.push(r);
        }
    }
    Ok(o)
}

/// The value behind an import binding slot (an `ImportRef` is followed; uninitialized = ReferenceError).
pub fn deref(vm: &mut Vm, v: Value, name: &str) -> Res<Value> {
    let v = match &v {
        Value::Obj(o) => match vm.obj(*o).kind {
            Kind::ImportRef { env, slot } => vm.env(env).and_then(|e| e.slots.get(slot as usize).cloned()).unwrap_or(Value::Empty),
            _ => v,
        },
        _ => v,
    };
    if matches!(v, Value::Empty) {
        return vm.throw("ReferenceError", &alloc::format!("Cannot access '{name}' before initialization"));
    }
    Ok(v)
}

/// Evaluate (16.2.1.5.3): starts the evaluation of module `m` and everything it needs; the promise settles when
/// it is over.
fn evaluate(vm: &mut Vm, m: usize) -> Res<ObjId> {
    let m = vm.modules[m].cycle_root.unwrap_or(m);
    if let Some(p) = vm.modules[m].promise {
        return Ok(p);
    }
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    vm.modules[m].promise = Some(p);
    let mut stack = Vec::new();
    match inner_evaluation(vm, m, &mut stack, 0, 0) {
        Ok(_) => {
            if vm.modules[m].status == 3 {
                crate::promise::fulfill_promise(vm, p, Value::Undefined);
            }
        }
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            for x in stack {
                vm.modules[x].status = 4;
                vm.modules[x].error = e.clone();
            }
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(p)
}

/// How deep an import graph may go (each level is one host stack frame).
const MAX_DEPTH: usize = 2000;

/// InnerModuleEvaluation (16.2.1.5.3.1); returns the next DFS index.
fn inner_evaluation(vm: &mut Vm, m: usize, stack: &mut Vec<usize>, index: usize, depth: usize) -> Res<usize> {
    match vm.modules[m].status {
        4 => return Err(vm.modules[m].error.clone()),
        2 | 3 | 5 => return Ok(index),
        1 => {}
        _ => return vm.type_error("module is not linked"),
    }
    if vm.modules[m].json_text.is_some() {
        vm.modules[m].status = 3;
        return Ok(index);
    }
    if depth > MAX_DEPTH {
        return vm.throw("RangeError", "import graph too deep");
    }
    vm.charge()?;
    let my_index = index;
    let mut index = index + 1;
    vm.modules[m].status = 2;
    vm.modules[m].ancestor = my_index;
    vm.modules[m].pending = 0;
    stack.push(m);
    // A deferred import evaluates only its asynchronous dependencies now.
    let mut list: Vec<usize> = Vec::new();
    for (i, d) in vm.modules[m].rec.loaded.clone().into_iter().enumerate() {
        let defer = vm.modules[m].rec.requests.get(i).is_some_and(|r| r.defer);
        if vm.modules[m].rec.requests.get(i).is_some_and(|r| r.source) {
            continue;
        }
        let found = if defer { gather_async(vm, d) } else { alloc::vec![d] };
        for x in found {
            if !list.contains(&x) {
                list.push(x);
            }
        }
    }
    for x in list {
        index = inner_evaluation(vm, x, stack, index, depth + 1)?;
        let mut x = x;
        if vm.modules[x].status == 2 {
            vm.modules[m].ancestor = vm.modules[m].ancestor.min(vm.modules[x].ancestor);
        } else {
            x = vm.modules[x].cycle_root.unwrap_or(x);
            if vm.modules[x].status == 4 {
                return Err(vm.modules[x].error.clone());
            }
        }
        if vm.modules[x].order.is_some() {
            vm.modules[m].pending += 1;
            vm.modules[x].parents.push(m);
        }
    }
    if vm.modules[m].tla || vm.modules[m].pending > 0 {
        vm.module_async_count += 1;
        vm.modules[m].order = Some(vm.module_async_count);
        if vm.modules[m].pending == 0 {
            execute_async(vm, m)?;
        }
    } else {
        execute(vm, m)?;
    }
    if vm.modules[m].ancestor == my_index {
        while let Some(x) = stack.pop() {
            vm.modules[x].status = if vm.modules[x].order.is_some() { 5 } else { 3 };
            vm.modules[x].cycle_root = Some(m);
            if x == m {
                break;
            }
        }
    }
    Ok(index)
}

/// ExecuteModule without top-level await: runs the body to its end.
fn execute(vm: &mut Vm, m: usize) -> Res<()> {
    let g = core::mem::replace(&mut vm.modules[m].body, Value::Undefined);
    let base = vm.roots.len();
    vm.roots.push(g.clone());
    let r = vm.generator_resume(&g, Value::Undefined, 0);
    vm.roots.truncate(base);
    r.map(|_| ())
}

/// A native function that carries `data`.
fn native_with(vm: &mut Vm, len: u32, f: NativeFn, data: Value) -> Value {
    let n = vm.make_native("", len, f, false);
    if let Some(Object { kind: Kind::Native { data: d, .. }, .. }) = vm.obj_mut(n) {
        *d = data;
    }
    Value::Obj(n)
}

fn native_data(vm: &Vm) -> Value {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data, .. }) => data.clone(),
        _ => Value::Undefined,
    }
}

/// PerformPromiseThen with two native handlers sharing `data`.
fn then_native(vm: &mut Vm, p: ObjId, ok: NativeFn, err: NativeFn, data: Value) {
    use crate::promise::Handler;
    let f = native_with(vm, 0, ok, data.clone());
    let r = native_with(vm, 1, err, data);
    crate::promise::perform_then(vm, p, Handler::Js(f), Handler::Js(r), None);
}

/// ExecuteAsyncModule (16.2.1.5.3.2).
fn execute_async(vm: &mut Vm, m: usize) -> Res<()> {
    let g = core::mem::replace(&mut vm.modules[m].body, Value::Undefined);
    let base = vm.roots.len();
    vm.roots.push(g.clone());
    let r = vm.ag_enqueue(&g, Value::Undefined, 0);
    vm.roots.truncate(base);
    if let Value::Obj(p) = r? {
        then_native(vm, p, async_fulfilled, async_rejected, Value::Num(m as f64));
    }
    Ok(())
}

fn module_arg(vm: &Vm) -> Option<usize> {
    match native_data(vm) {
        Value::Num(n) if (n as usize) < vm.modules.len() => Some(n as usize),
        _ => None,
    }
}

/// GatherAvailableAncestors (16.2.1.5.3.3), with an explicit stack.
fn available_ancestors(vm: &mut Vm, m: usize) -> Vec<usize> {
    let mut list = Vec::new();
    let mut todo = alloc::vec![m];
    while let Some(x) = todo.pop() {
        for a in vm.modules[x].parents.clone() {
            let root = vm.modules[a].cycle_root.unwrap_or(a);
            if list.contains(&a) || vm.modules[root].status == 4 || vm.modules[a].pending == 0 {
                continue;
            }
            vm.modules[a].pending -= 1;
            if vm.modules[a].pending == 0 {
                list.push(a);
                if !vm.modules[a].tla {
                    todo.push(a);
                }
            }
        }
    }
    list.sort_by_key(|x| vm.modules[*x].order);
    list
}

/// Marks an asynchronous evaluation as over and tells who waits for it.
fn async_done(vm: &mut Vm, m: usize) {
    vm.modules[m].order = None;
    vm.modules[m].status = 3;
    if let Some(p) = vm.modules[m].promise {
        crate::promise::fulfill_promise(vm, p, Value::Undefined);
    }
}

/// AsyncModuleExecutionFulfilled (16.2.1.5.3.4).
fn async_fulfilled(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some(m) = module_arg(vm) else { return Ok(Value::Undefined) };
    if vm.modules[m].status != 5 {
        return Ok(Value::Undefined);
    }
    async_done(vm, m);
    for a in available_ancestors(vm, m) {
        if vm.modules[a].status != 5 {
            continue;
        }
        if vm.modules[a].tla {
            execute_async(vm, a)?;
            continue;
        }
        match execute(vm, a) {
            Ok(()) => async_done(vm, a),
            Err(e) if vm.fatal.is_some() => return Err(e),
            Err(e) => async_failed(vm, a, e),
        }
    }
    Ok(Value::Undefined)
}

/// AsyncModuleExecutionRejected (16.2.1.5.3.5), with an explicit stack.
fn async_failed(vm: &mut Vm, m: usize, e: Value) {
    let mut todo = alloc::vec![m];
    while let Some(x) = todo.pop() {
        if vm.modules[x].status != 5 {
            continue;
        }
        vm.modules[x].status = 4;
        vm.modules[x].error = e.clone();
        vm.modules[x].order = None;
        if let Some(p) = vm.modules[x].promise {
            crate::promise::reject_promise(vm, p, e.clone());
        }
        todo.extend(vm.modules[x].parents.iter().rev().copied());
    }
}

fn async_rejected(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some(m) = module_arg(vm) {
        async_failed(vm, m, args.first().cloned().unwrap_or(Value::Undefined));
    }
    Ok(Value::Undefined)
}

/// IsModuleSCCEvaluated (import defer).
fn scc_evaluated(vm: &Vm, m: usize) -> bool {
    matches!(vm.modules[vm.modules[m].cycle_root.unwrap_or(m)].status, 3 | 4)
}

/// GatherAsynchronousTransitiveDependencies: the modules with top-level await under a deferred import.
fn gather_async(vm: &Vm, m: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    let mut stack = alloc::vec![m];
    while let Some(x) = stack.pop() {
        if seen.contains(&x) {
            continue;
        }
        seen.push(x);
        if vm.modules[x].status == 2 || scc_evaluated(vm, x) {
            continue;
        }
        if vm.modules[x].tla {
            out.push(x);
            continue;
        }
        stack.extend(vm.modules[x].rec.loaded.iter().rev().copied());
    }
    out
}

/// Evaluate, then runs jobs until it is over; a failure comes back as the error.
fn evaluate_now(vm: &mut Vm, m: usize) -> Res<()> {
    let p = evaluate(vm, m)?;
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(p));
    let r = drain_until(vm, p);
    vm.roots.truncate(base);
    r?;
    settled(vm, p)
}

/// The error of a rejected promise, marked as handled.
fn settled(vm: &mut Vm, p: ObjId) -> Res<()> {
    if let Some(Object { kind: Kind::Promise(ps), .. }) = vm.obj_mut(p) {
        if ps.state == 2 {
            ps.handled = true;
            return Err(ps.value.clone());
        }
    }
    Ok(())
}

/// Runs jobs until promise `p` is settled (or no job is left).
fn drain_until(vm: &mut Vm, p: ObjId) -> Res<()> {
    loop {
        if matches!(&vm.obj(p).kind, Kind::Promise(ps) if ps.state != 0) {
            return Ok(());
        }
        let Some(job) = vm.next_job() else { return Ok(()) };
        vm.charge()?;
        if let Err(e) = crate::promise::run_job(vm, job) {
            if vm.fatal.is_some() {
                return Err(e);
            }
        }
    }
}

/// Loads, links and evaluates the root module `name` with source `prog` (Engine::eval_module).
pub fn run_root(vm: &mut Vm, name: &str, prog: Program) -> Res<()> {
    let rec = match record_of(name, &prog) {
        Ok(r) => r,
        Err(JsError::Thrown { message, .. }) => return Err(syntax_err(vm, &message)),
        Err(e) => return vm.fatal(e),
    };
    let realm = vm.cur_realm;
    vm.modules.push(ModInst { realm, ..new_inst(rec, Some(prog), None) });
    let root = vm.modules.len() - 1;
    fetch_graph(vm, root)?;
    link(vm, root)?;
    evaluate_now(vm, root)
}

// ---- the modules of a page (HTML's "module map"): the host brings them one by one, then runs them

/// Reads module `name` and answers its place. A fault is kept in it, for whoever asks for it. `shared` = other modules
/// may import it (an inline script has no address: nobody can).
pub fn add(vm: &mut Vm, name: &str, base: &str, json: u8, text: &str, shared: bool) -> Res<usize> {
    if shared {
        if let Some(k) = known(vm, name, json) {
            return Ok(k);
        }
    }
    let k = match read(vm, name.to_string(), text, Vec::new(), json) {
        Ok(k) => k,
        Err(mut e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            // For HTML this is a fault of the request, not of the text.
            if let Value::Obj(o) = e {
                if matches!(vm.get(o, &PropKey::from_str("message")), Ok(Value::Str(m)) if m.to_rust() == NO_TYPE) {
                    e = vm.make_error("TypeError", NO_TYPE);
                }
            }
            let realm = vm.cur_realm;
            let rec = ModuleRecord { name: name.to_string(), json, ..ModuleRecord::default() };
            vm.modules.push(ModInst { realm, broken: true, fetched: true, status: 4, error: e, ..new_inst(rec, None, None) });
            vm.modules.len() - 1
        }
    };
    if !shared {
        vm.modules[k].hidden = true;
    }
    vm.modules[k].tag = vm.next_tag;
    if base != name {
        vm.modules[k].base = base.to_string();
    }
    Ok(k)
}

/// What module `m` asks for: addresses and types. A specifier without an address breaks the module.
pub fn wants(vm: &mut Vm, m: usize) -> Vec<(String, u8)> {
    let Some(x) = vm.modules.get(m) else { return Vec::new() };
    if x.broken {
        return Vec::new();
    }
    let (requests, referrer) = (x.rec.requests.clone(), x.address());
    let mut out = Vec::new();
    for r in requests.iter().filter(|r| !r.source) {
        match resolve(vm, &r.specifier, &referrer) {
            Some(url) => out.push((url, r.json)),
            None => {
                let e = vm.make_error("TypeError", &alloc::format!("Failed to resolve module specifier \"{}\". Relative references must start with either \"/\", \"./\", or \"../\".", r.specifier));
                let x = &mut vm.modules[m];
                (x.broken, x.fetched, x.status, x.error) = (true, true, 4, e);
                return Vec::new();
            }
        }
    }
    out
}

/// Links and evaluates module `m`, whose graph is all here. The promise = it still waits for something (`await`).
pub fn run(vm: &mut Vm, m: usize) -> Res<Option<ObjId>> {
    if vm.modules[m].broken {
        return Err(vm.modules[m].error.clone());
    }
    fetch_graph(vm, m)?;
    link(vm, m)?;
    let p = evaluate(vm, m)?;
    settled(vm, p)?;
    Ok(match &vm.obj(p).kind {
        Kind::Promise(ps) if ps.state == 0 => Some(p),
        _ => None,
    })
}

/// Loads, links and evaluates module `specifier` and returns its namespace (ShadowRealm.prototype.importValue).
pub fn import_namespace(vm: &mut Vm, specifier: &str, referrer: &str) -> Res<ObjId> {
    let m = fetch_one(vm, specifier, referrer, 0)?;
    fetch_graph(vm, m)?;
    link(vm, m)?;
    evaluate_now(vm, m)?;
    namespace(vm, m)
}

/// `import.meta.resolve(specifier)`; the address of its module is the function's data.
fn meta_resolve(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let spec = vm.to_string(args.first().unwrap_or(&Value::Undefined))?.to_rust();
    let base = match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Str(b), .. }) => b.to_rust(),
        _ => String::new(),
    };
    match resolve(vm, &spec, &base) {
        Some(u) => Ok(Value::str(&u)),
        None => vm.type_error("The specifier of the module is not valid"),
    }
}

/// `import.meta` of module `m` (created on first use; `url` and `resolve` only when the host knows addresses).
pub fn import_meta(vm: &mut Vm, m: u32) -> Value {
    let m = m as usize;
    if let Some(o) = vm.modules.get(m).and_then(|x| x.meta) {
        return Value::Obj(o);
    }
    let o = vm.alloc(Object::new(None, Kind::Ordinary));
    let name = vm.modules.get(m).map(|x| x.address()).unwrap_or_default();
    if let Some(url) = vm.host.module_url(&name) {
        let f = vm.make_native("resolve", 1, meta_resolve, false);
        if let Some(obj) = vm.obj_mut(f) {
            if let Kind::Native { data, .. } = &mut obj.kind {
                *data = Value::str(&url);
            }
        }
        for (k, v) in [("url", Value::str(&url)), ("resolve", Value::Obj(f))] {
            let _ = vm.define_own_property(o, PropKey::from_str(k), crate::object::Desc::data(v, true, true, true));
        }
    }
    if let Some(x) = vm.modules.get_mut(m) {
        x.meta = Some(o);
    }
    Value::Obj(o)
}

/// EvaluateImportCall (13.3.10.1): the host loads at once; linking and evaluation start in a later job
/// (ContinueDynamicImport), and the promise settles with the namespace or the error.
pub fn dynamic_import(vm: &mut Vm, referrer: String, spec: Value, opts: Option<Value>, phase: u8) -> Res<Value> {
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    let r = (|| -> Res<(usize, Option<ObjId>)> {
        let s = vm.to_string(&spec)?;
        let mut json = 0u8;
        if let Some(o) = opts {
            if !o.is_undefined() {
                let Value::Obj(oo) = o else { return vm.type_error("The second argument of import() must be an object") };
                let w = vm.get(oo, &vm.key("with"))?;
                if !w.is_undefined() {
                    let Value::Obj(wo) = w else { return vm.type_error("The 'with' option of import() must be an object") };
                    let keys = vm.own_keys(wo)?;
                    let mut attrs: Vec<(String, String)> = Vec::new();
                    for k in keys {
                        let PropKey::Str(ks) = &k else { continue };
                        let Some(d) = vm.get_own_prop(wo, &k)? else { continue };
                        if d.enumerable != Some(true) {
                            continue;
                        }
                        let v = vm.get(wo, &k)?;
                        let Value::Str(vs) = v else { return vm.type_error("Import attribute values must be strings") };
                        attrs.push((ks.to_rust(), vs.to_rust()));
                    }
                    for (k, v) in &attrs {
                        if k != "type" {
                            return vm.type_error("Unsupported import attribute");
                        }
                        json = match v.as_str() {
                            "json" => 1,
                            "text" => 2,
                            "bytes" => 3,
                            "css" => 5,
                            _ => return vm.type_error("Unsupported module type"),
                        };
                    }
                }
            }
        }
        let specifier = s.to_rust();
        if phase != 2 {
            if let Some(url) = resolve(vm, &specifier, &referrer) {
                let id = vm.next_import;
                // Already here, with all that it needs: no need to wait.
                let here = known(vm, &url, json).is_some_and(|k| vm.modules[k].status != 0);
                if !here && vm.host.import_later(id, &url, json) {
                    vm.next_import = id.wrapping_add(1);
                    let (realm, tag) = (vm.cur_realm, vm.running_tag());
                    vm.imports.push(Parked { tag, id, realm, promise: p, specifier, referrer: referrer.clone(), json, phase });
                    return Ok((usize::MAX, None));
                }
            }
        }
        import_now(vm, &specifier, &referrer, json, phase)
    })();
    go_on_import(vm, p, phase, r)?;
    Ok(Value::Obj(p))
}

/// The modules of an import are read; `Some` = its source object.
fn import_now(vm: &mut Vm, specifier: &str, referrer: &str, json: u8, phase: u8) -> Res<(usize, Option<ObjId>)> {
    let m = fetch_one(vm, specifier, referrer, json)?;
    if phase == 2 {
        // import.source(): the source object itself, nothing linked or evaluated.
        return source_object(vm, m).map(|s| (m, Some(s)));
    }
    fetch_graph(vm, m)?;
    Ok((m, None))
}

/// The host has brought everything that import `id` needs, or could not.
pub fn import_arrived(vm: &mut Vm, id: u32, ok: bool) -> Res<()> {
    let Some(i) = vm.imports.iter().position(|x| x.id == id) else { return Ok(()) };
    let x = vm.imports.remove(i);
    let saved = vm.cur_realm;
    vm.switch_realm(x.realm);
    let base = vm.roots.len();
    vm.roots.push(Value::Obj(x.promise));
    let r = if ok { import_now(vm, &x.specifier, &x.referrer, x.json, x.phase) } else { vm.type_error(&alloc::format!("Failed to fetch dynamically imported module: {}", x.specifier)) };
    let r = go_on_import(vm, x.promise, x.phase, r);
    vm.roots.truncate(base);
    vm.switch_realm(saved);
    r
}

fn go_on_import(vm: &mut Vm, p: ObjId, phase: u8, r: Res<(usize, Option<ObjId>)>) -> Res<()> {
    let pp = vm.intr.promise_proto;
    match r {
        Ok((usize::MAX, None)) => {}
        Ok((_, Some(source))) => crate::promise::resolve_promise(vm, p, Value::Obj(source))?,
        Ok((m, None)) => {
            let loaded = crate::promise::new_promise(vm, pp);
            crate::promise::fulfill_promise(vm, loaded, Value::Undefined);
            let data = vm.new_array(alloc::vec![Value::Obj(p), Value::Num(m as f64), Value::Bool(phase == 1)]);
            then_native(vm, loaded, link_and_evaluate, import_failed, Value::Obj(data));
        }
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(())
}

/// The state of a dynamic import: its promise, the module, deferred or not.
fn import_state(vm: &Vm) -> Option<(ObjId, usize, bool)> {
    let Value::Obj(d) = native_data(vm) else { return None };
    match &vm.obj(d).kind {
        Kind::Array(e) => match e.as_slice() {
            [Value::Obj(p), Value::Num(m), Value::Bool(defer), ..] => Some((*p, *m as usize, *defer)),
            _ => None,
        },
        _ => None,
    }
}

fn link_and_evaluate(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some((p, m, defer)) = import_state(vm) else { return Ok(Value::Undefined) };
    let data = native_data(vm);
    let r = (|| -> Res<()> {
        link(vm, m)?;
        if !defer {
            let e = evaluate(vm, m)?;
            then_native(vm, e, import_finished, import_failed, data.clone());
            return Ok(());
        }
        // import.defer(): only the asynchronous dependencies are evaluated first, one waiting for the other.
        let mut all = Vec::new();
        for x in gather_async(vm, m) {
            all.push(evaluate(vm, x)?);
        }
        let Some(first) = all.first().copied() else { return finish_import(vm, p, m, true) };
        let rest = vm.new_array(all.into_iter().skip(1).map(Value::Obj).collect());
        let next = vm.new_array(alloc::vec![Value::Obj(p), Value::Num(m as f64), Value::Bool(true), Value::Obj(rest)]);
        then_native(vm, first, import_dependency_done, import_failed, Value::Obj(next));
        Ok(())
    })();
    if let Err(e) = r {
        if vm.fatal.is_some() {
            return Err(e);
        }
        crate::promise::reject_promise(vm, p, e);
    }
    Ok(Value::Undefined)
}

/// One asynchronous dependency of an import.defer() is over: waits for the next, or finishes.
fn import_dependency_done(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Some((p, m, _)) = import_state(vm) else { return Ok(Value::Undefined) };
    let data = native_data(vm);
    let rest = match &data {
        Value::Obj(d) => match &vm.obj(*d).kind {
            Kind::Array(e) => e.get(3).and_then(|v| v.as_obj()),
            _ => None,
        },
        _ => None,
    };
    let next = match rest.and_then(|r| vm.obj_mut(r)) {
        Some(Object { kind: Kind::Array(e), .. }) if !e.is_empty() => e.remove(0).as_obj(),
        _ => None,
    };
    match next {
        Some(n) => then_native(vm, n, import_dependency_done, import_failed, data),
        None => finish_import(vm, p, m, true)?,
    }
    Ok(Value::Undefined)
}

fn finish_import(vm: &mut Vm, p: ObjId, m: usize, defer: bool) -> Res<()> {
    let ns = if defer { deferred_namespace(vm, m)? } else { namespace(vm, m)? };
    crate::promise::resolve_promise(vm, p, Value::Obj(ns))
}

fn import_finished(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some((p, m, defer)) = import_state(vm) {
        finish_import(vm, p, m, defer)?;
    }
    Ok(Value::Undefined)
}

fn import_failed(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    if let Some((p, ..)) = import_state(vm) {
        crate::promise::reject_promise(vm, p, args.first().cloned().unwrap_or(Value::Undefined));
    }
    Ok(Value::Undefined)
}

// ---------------------------------------------------------------------- namespace internal methods (10.4.6)

fn ns_index(vm: &Vm, o: ObjId, k: &PropKey) -> Option<(usize, Value)> {
    let PropKey::Str(s) = k else { return None };
    match &vm.obj(o).kind {
        Kind::Namespace(ns) => {
            let i = ns.names.binary_search_by(|n| n.units().cmp(s.units())).ok()?;
            Some((i, ns.refs[i].clone()))
        }
        _ => None,
    }
}

pub fn is_namespace(vm: &Vm, o: ObjId) -> bool {
    matches!(vm.obj(o).kind, Kind::Namespace(_))
}

/// IsSymbolLikeNamespaceKey: symbols, and "then" on a deferred namespace, act as ordinary properties.
fn symbol_like(vm: &Vm, o: ObjId, k: &PropKey) -> bool {
    match k {
        PropKey::Sym(_) => true,
        PropKey::Str(s) => s.eq_str("then") && matches!(&vm.obj(o).kind, Kind::Namespace(ns) if ns.deferred),
    }
}

/// ReadyForSyncExecution: nothing in the graph is evaluating or needs top-level await.
fn ready_sync(vm: &Vm, m: usize, seen: &mut Vec<usize>) -> bool {
    if seen.contains(&m) {
        return true;
    }
    seen.push(m);
    if scc_evaluated(vm, m) {
        return true;
    }
    if matches!(vm.modules[m].status, 2 | 5) {
        return false;
    }
    if vm.modules[m].tla {
        return false;
    }
    let deps: Vec<usize> = vm.modules[m].rec.loaded.clone();
    deps.into_iter().all(|d| ready_sync(vm, d, seen))
}

/// GetModuleExportsList: a deferred namespace evaluates its module (synchronously) on first use.
fn exports_ready(vm: &mut Vm, o: ObjId) -> Res<()> {
    let m = match &vm.obj(o).kind {
        Kind::Namespace(ns) if ns.deferred => ns.module as usize,
        _ => return Ok(()),
    };
    if vm.modules[m].status != 3 {
        if vm.modules[m].status != 4 && !ready_sync(vm, m, &mut Vec::new()) {
            return vm.type_error("deferred module is not ready for synchronous evaluation");
        }
        let p = evaluate(vm, m)?;
        settled(vm, p)?;
    }
    Ok(())
}

pub fn ns_get_own(vm: &mut Vm, o: ObjId, k: &PropKey) -> Res<Option<crate::object::Desc>> {
    if symbol_like(vm, o, k) {
        return Ok(vm.get_own_property(o, k));
    }
    exports_ready(vm, o)?;
    let Some((_, r)) = ns_index(vm, o, k) else { return Ok(None) };
    let v = deref(vm, r, &key_name(k))?;
    Ok(Some(crate::object::Desc::data(v, true, true, false)))
}

fn key_name(k: &PropKey) -> String {
    match k {
        PropKey::Str(s) => s.to_rust(),
        PropKey::Sym(_) => "symbol".into(),
    }
}

pub fn ns_define(vm: &mut Vm, o: ObjId, k: PropKey, d: crate::object::Desc) -> Res<bool> {
    if symbol_like(vm, o, &k) {
        return Ok(vm.ordinary_define(o, k, d));
    }
    let Some(cur) = ns_get_own(vm, o, &k)? else { return Ok(false) };
    if d.configurable == Some(true) || d.enumerable == Some(false) || d.is_accessor() || d.writable == Some(false) {
        return Ok(false);
    }
    if let (Some(v), Some(cv)) = (&d.value, &cur.value) {
        return Ok(vm.same_value(v, cv));
    }
    Ok(true)
}

pub fn ns_has(vm: &mut Vm, o: ObjId, k: &PropKey) -> Res<bool> {
    if symbol_like(vm, o, k) {
        return Ok(vm.get_own_property(o, k).is_some());
    }
    exports_ready(vm, o)?;
    Ok(ns_index(vm, o, k).is_some())
}

pub fn ns_get(vm: &mut Vm, o: ObjId, k: &PropKey) -> Res<Value> {
    if symbol_like(vm, o, k) {
        return Ok(vm.get_own_property(o, k).and_then(|d| d.value).unwrap_or(Value::Undefined));
    }
    exports_ready(vm, o)?;
    match ns_index(vm, o, k) {
        None => Ok(Value::Undefined),
        Some((_, r)) => deref(vm, r, &key_name(k)),
    }
}

pub fn ns_delete(vm: &mut Vm, o: ObjId, k: &PropKey) -> Res<bool> {
    if symbol_like(vm, o, k) {
        return Ok(match vm.get_own_property(o, k) {
            None => true,
            Some(d) if d.configurable == Some(true) => {
                if let Some(obj) = vm.obj_mut(o) {
                    obj.props.remove(k);
                }
                true
            }
            _ => false,
        });
    }
    exports_ready(vm, o)?;
    Ok(ns_index(vm, o, k).is_none())
}

pub fn ns_own_keys(vm: &mut Vm, o: ObjId) -> Res<Vec<PropKey>> {
    exports_ready(vm, o)?;
    let mut out: Vec<PropKey> = match &vm.obj(o).kind {
        Kind::Namespace(ns) => ns.names.iter().filter(|n| !(ns.deferred && n.eq_str("then"))).map(|n| PropKey::Str(n.clone())).collect(),
        _ => Vec::new(),
    };
    out.extend(vm.obj(o).props.keys());
    Ok(out)
}
