//! Module records, loading and linking (ECMA-262 16.2.1): the module graph is loaded through the host and every
//! import / indirect export is resolved (ResolveExport) before anything runs. Errors here are SyntaxErrors
//! thrown at link time.

use crate::ast::*;
use crate::object::{Kind, Object, Prop};
use crate::value::{JsStr, ObjId, PropKey, Value};
use crate::vm::{EnvId, Res, Vm};
use crate::JsError;
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Request {
    pub specifier: String,
    /// The module type: 0 JavaScript, 1 JSON, 2 text (`with { type: "..." }`).
    pub json: u8,
    /// Requested with `import defer`: linked, but evaluated only on first use of its namespace.
    pub defer: bool,
}

#[derive(Clone, Debug)]
pub enum ImportName {
    Name(String),
    Namespace,
    /// `import defer * as ns`.
    DeferredNamespace,
}

#[derive(Clone, Debug)]
pub struct ImportEntry {
    pub request: usize,
    pub import: ImportName,
    pub local: String,
}

#[derive(Clone, Debug)]
pub struct ExportEntry {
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
    /// 0 JavaScript, 1 JSON module, 2 text module (a synthetic module with one `default` export).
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

fn request_of(reqs: &mut Vec<Request>, spec: &Str16, attrs: &[(ModuleName, Str16)], defer: bool) -> Result<usize, JsError> {
    let mut json = 0;
    for (k, v) in attrs {
        // HostGetSupportedImportAttributes: only `type` is supported, with the values "json" and "text".
        if name_of(k) != "type" {
            return Err(syntax("unsupported import attribute"));
        }
        json = match String::from_utf16_lossy(v).as_str() {
            "json" => 1,
            "text" => 2,
            _ => return Err(syntax("unsupported module type")),
        };
    }
    let specifier = String::from_utf16_lossy(spec);
    if let Some(i) = reqs.iter().position(|r| r.specifier == specifier && r.json == json && r.defer == defer) {
        return Ok(i);
    }
    reqs.push(Request { specifier, json, defer });
    Ok(reqs.len() - 1)
}

/// Builds the import / export entries of a parsed module (ParseModule steps 4-10).
pub fn record_of(name: &str, prog: &Program) -> Result<ModuleRecord, JsError> {
    let mut m = ModuleRecord { name: name.to_string(), ..ModuleRecord::default() };
    let mut exports: Vec<ExportEntry> = Vec::new();
    for s in &prog.body {
        match s {
            Stmt::Import(d) => {
                let r = request_of(&mut m.requests, &d.specifier, &d.attributes, d.phase == 1)?;
                if d.phase == 1 {
                    if let Some(l) = &d.namespace {
                        m.imports.push(ImportEntry { request: r, import: ImportName::DeferredNamespace, local: l.clone() });
                    }
                    continue;
                }
                if d.phase == 2 {
                    // Source phase import: the module's source object, not a binding of it.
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
                    let r = request_of(&mut m.requests, spec, attrs, false)?;
                    for (local, exported) in specs {
                        exports.push(ExportEntry { export: Some(name_of(exported)), request: Some(r), import: Some(name_of(local)), local: None });
                    }
                }
                ExportDecl::Named { specs, from: None } => {
                    for (local, exported) in specs {
                        exports.push(ExportEntry { export: Some(name_of(exported)), request: None, import: None, local: Some(name_of(local)) });
                    }
                }
                ExportDecl::All { alias, from, attributes } => {
                    let r = request_of(&mut m.requests, from, attributes, false)?;
                    match alias {
                        Some(a) => exports.push(ExportEntry { export: Some(name_of(a)), request: Some(r), import: None, local: None }),
                        None => m.star_exports.push(ExportEntry { export: None, request: Some(r), import: None, local: None }),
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
                        exports.push(ExportEntry { export: Some(n.clone()), request: None, import: None, local: Some(n) });
                    }
                }
                ExportDecl::Default(_) => {
                    exports.push(ExportEntry { export: Some("default".into()), request: None, import: None, local: Some("*default*".into()) });
                }
                ExportDecl::DefaultDecl(d) => {
                    let local = match d {
                        Stmt::Function(f) => f.name.clone(),
                        Stmt::Class(c) => c.name.clone(),
                        _ => None,
                    };
                    exports.push(ExportEntry { export: Some("default".into()), request: None, import: None, local: Some(local.unwrap_or_else(|| "*default*".into())) });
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
                ImportName::Namespace => m.indirect_exports.push(ExportEntry { export: e.export, request: Some(ie.request), import: None, local: None }),
                // A re-exported deferred namespace stays a local binding holding that object.
                ImportName::DeferredNamespace => m.local_exports.push(e),
                ImportName::Name(n) => m.indirect_exports.push(ExportEntry { export: e.export, request: Some(ie.request), import: Some(n.clone()), local: None }),
            },
        }
    }
    Ok(m)
}

#[derive(Clone, PartialEq, Debug)]
enum Resolved {
    Binding(usize, String),
    Namespace(usize),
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
    pub rec: ModuleRecord,
    pub prog: Option<Program>,
    pub json_text: Option<String>,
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
    /// 0 loaded, 1 linked, 2 evaluating, 3 evaluated, 4 evaluated with an error.
    pub status: u8,
    pub error: Value,
    /// Has top-level await (its body is an async generator).
    pub tla: bool,
}

impl ModInst {
    pub fn trace(&self, out: &mut Vec<Value>, envs: &mut Vec<EnvId>) {
        out.push(self.body.clone());
        out.push(self.error.clone());
        out.extend(self.ns.map(Value::Obj));
        out.extend(self.dns.map(Value::Obj));
        out.extend(self.meta.map(Value::Obj));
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
        rec,
        prog,
        json_text,
        fetched: false,
        body: Value::Undefined,
        env: None,
        slots: Vec::new(),
        ns: None,
        dns: None,
        meta: None,
        status: 0,
        error: Value::Undefined,
        tla: false,
    }
}

/// Finds or loads module `specifier` (as JSON or not) requested from `referrer`; returns its index.
fn fetch_one(vm: &mut Vm, specifier: &str, referrer: &str, json: u8) -> Res<usize> {
    let Some((resolved, source)) = vm.host.load_module(specifier, referrer) else {
        let e = vm.make_error("TypeError", &alloc::format!("Cannot find module '{specifier}'"));
        return Err(e);
    };
    if let Some(k) = vm.modules.iter().position(|m| m.rec.name == resolved && m.rec.json == json) {
        return Ok(k);
    }
    let inst = if json != 0 {
        if json == 1 && !crate::json_check::is_valid_json(&source) {
            return Err(syntax_err(vm, "invalid JSON module"));
        }
        let mut i = new_inst(ModuleRecord { name: resolved, json, ..ModuleRecord::default() }, None, Some(source));
        i.fetched = true;
        i
    } else {
        let prog = match crate::parser::parse_program(&source, true, vm.limits.max_nesting) {
            Ok(p) => p,
            Err(e) if e.unsupported => return vm.fatal(JsError::Unsupported(e.msg)),
            Err(e) => return Err(syntax_err(vm, &e.msg)),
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
    vm.modules.push(inst);
    Ok(vm.modules.len() - 1)
}

/// LoadRequestedModules: loads every module reachable from `root`.
fn fetch_graph(vm: &mut Vm, root: usize) -> Res<()> {
    let mut queue = alloc::vec![root];
    while let Some(m) = queue.pop() {
        if vm.modules[m].fetched {
            continue;
        }
        let reqs = vm.modules[m].rec.requests.clone();
        let referrer = vm.modules[m].rec.name.clone();
        let mut loaded = Vec::new();
        for r in reqs {
            vm.charge()?;
            let k = fetch_one(vm, &r.specifier, &referrer, r.json)?;
            loaded.push(k);
            queue.push(k);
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
        stack.extend(vm.modules[m].rec.loaded.iter().copied());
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
                Some(Resolved::Ambiguous) | None => return Err(syntax_err(vm, &alloc::format!("The requested module does not provide an export named '{name}'"))),
                _ => {}
            }
        }
        for i in 0..vm.modules[m].rec.imports.len() {
            let ie = vm.modules[m].rec.imports[i].clone();
            let Some(&target) = vm.modules[m].rec.loaded.get(ie.request) else { continue };
            if let ImportName::Name(n) = &ie.import {
                match resolve_export(&vm.modules, target, n.as_str(), &mut Vec::new()) {
                    Some(Resolved::Ambiguous) => return Err(syntax_err(vm, &alloc::format!("The requested module contains conflicting star exports for name '{n}'"))),
                    None => return Err(syntax_err(vm, &alloc::format!("The requested module does not provide an export named '{n}'"))),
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
                ImportName::Name(n) => match resolve_export(&vm.modules, target, n.as_str(), &mut Vec::new()) {
                    Some(Resolved::Binding(bm, local)) => binding_ref(vm, bm, &local),
                    Some(Resolved::Namespace(nm)) => Value::Obj(namespace(vm, nm)?),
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

/// InitializeEnvironment: compiles the body and runs it up to its start (hoisted functions, TDZ bindings).
fn instantiate(vm: &mut Vm, m: usize) -> Res<()> {
    if vm.modules[m].env.is_some() {
        return Ok(());
    }
    if let Some(text) = vm.modules[m].json_text.clone() {
        let v = if vm.modules[m].rec.json == 2 {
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
    let imports: Vec<(String, bool)> = vm.modules[m].rec.imports.iter().map(|i| (i.local.clone(), matches!(i.import, ImportName::Namespace | ImportName::DeferredNamespace))).collect();
    let mut c = crate::compiler::Compiler::new();
    c.referrer = Some(vm.modules[m].rec.name.clone());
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

/// Evaluate (16.2.1.5.3), with the dependencies first; a module with top-level await is run to its end by
/// draining the job queue.
pub fn evaluate(vm: &mut Vm, m: usize) -> Res<()> {
    match vm.modules[m].status {
        3 | 2 => return Ok(()),
        4 => return Err(vm.modules[m].error.clone()),
        1 => {}
        _ => return vm.type_error("module is not linked"),
    }
    vm.modules[m].status = 2;
    let deps = vm.modules[m].rec.loaded.clone();
    for (i, d) in deps.into_iter().enumerate() {
        let defer = vm.modules[m].rec.requests.get(i).is_some_and(|r| r.defer);
        // A deferred import evaluates only its asynchronous dependencies now.
        let list = if defer { gather_async(vm, d) } else { alloc::vec![d] };
        for x in list {
            if let Err(e) = evaluate(vm, x) {
                return fail(vm, m, e);
            }
        }
    }
    if vm.modules[m].json_text.is_some() {
        vm.modules[m].status = 3;
        return Ok(());
    }
    let g = vm.modules[m].body.clone();
    let r = if vm.modules[m].tla {
        match vm.ag_enqueue(&g, Value::Undefined, 0) {
            Ok(Value::Obj(p)) => {
                drain_until(vm, p)?;
                match &vm.obj(p).kind {
                    Kind::Promise(ps) if ps.state == 2 => Err(ps.value.clone()),
                    _ => Ok(()),
                }
            }
            Ok(_) => Ok(()),
            Err(e) => Err(e),
        }
    } else {
        vm.generator_resume(&g, Value::Undefined, 0).map(|_| ())
    };
    match r {
        Ok(()) => {
            vm.modules[m].status = 3;
            vm.modules[m].body = Value::Undefined;
            Ok(())
        }
        Err(e) => fail(vm, m, e),
    }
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
        if matches!(vm.modules[x].status, 3 | 4) {
            continue;
        }
        if vm.modules[x].tla {
            out.push(x);
            continue;
        }
        let rec = &vm.modules[x].rec;
        for (i, d) in rec.loaded.iter().enumerate() {
            if !rec.requests.get(i).is_some_and(|r| r.defer) {
                stack.push(*d);
            }
        }
    }
    out
}

fn fail(vm: &mut Vm, m: usize, e: Value) -> Res<()> {
    if vm.fatal.is_none() {
        vm.modules[m].status = 4;
        vm.modules[m].error = e.clone();
    }
    Err(e)
}

/// Runs jobs until promise `p` is settled (or no job is left).
fn drain_until(vm: &mut Vm, p: ObjId) -> Res<()> {
    loop {
        if matches!(&vm.obj(p).kind, Kind::Promise(ps) if ps.state != 0) {
            return Ok(());
        }
        let Some(job) = vm.jobs.pop_front() else { return Ok(()) };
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
    vm.modules.push(new_inst(rec, Some(prog), None));
    let root = vm.modules.len() - 1;
    fetch_graph(vm, root)?;
    link(vm, root)?;
    evaluate(vm, root)
}

/// Loads, links and evaluates module `specifier` and returns its namespace (ShadowRealm.prototype.importValue).
pub fn import_namespace(vm: &mut Vm, specifier: &str, referrer: &str) -> Res<ObjId> {
    let m = fetch_one(vm, specifier, referrer, 0)?;
    fetch_graph(vm, m)?;
    link(vm, m)?;
    evaluate(vm, m)?;
    namespace(vm, m)
}

/// `import.meta` of module `m` (created on first use, with no properties).
pub fn import_meta(vm: &mut Vm, m: u32) -> Value {
    let m = m as usize;
    if let Some(o) = vm.modules.get(m).and_then(|x| x.meta) {
        return Value::Obj(o);
    }
    let o = vm.alloc(Object::new(None, Kind::Ordinary));
    if let Some(x) = vm.modules.get_mut(m) {
        x.meta = Some(o);
    }
    Value::Obj(o)
}

/// EvaluateImportCall (13.3.10.1): loading, linking and evaluation happen at once; the promise settles with
/// the namespace or the error.
pub fn dynamic_import(vm: &mut Vm, referrer: String, spec: Value, opts: Option<Value>, phase: u8) -> Res<Value> {
    let pp = vm.intr.promise_proto;
    let p = crate::promise::new_promise(vm, pp);
    let r = (|| -> Res<ObjId> {
        let s = vm.to_string(&spec)?;
        let mut json = 0u8;
        if let Some(o) = opts {
            if !o.is_undefined() {
                let Value::Obj(oo) = o else { return vm.type_error("The second argument of import() must be an object") };
                let w = vm.get(oo, &PropKey::from_str("with"))?;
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
                            _ => return vm.type_error("Unsupported module type"),
                        };
                    }
                }
            }
        }
        let m = fetch_one(vm, &s.to_rust(), &referrer, json)?;
        if phase == 2 {
            // import.source: a source text module has no source object (GetModuleSource).
            return vm.throw("SyntaxError", "a JavaScript module has no source phase representation");
        }
        fetch_graph(vm, m)?;
        link(vm, m)?;
        if phase == 1 {
            for x in gather_async(vm, m) {
                evaluate(vm, x)?;
            }
            return deferred_namespace(vm, m);
        }
        evaluate(vm, m)?;
        namespace(vm, m)
    })();
    match r {
        Ok(ns) => crate::promise::resolve_promise(vm, p, Value::Obj(ns))?,
        Err(e) => {
            if vm.fatal.is_some() {
                return Err(e);
            }
            crate::promise::reject_promise(vm, p, e);
        }
    }
    Ok(Value::Obj(p))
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
    match vm.modules[m].status {
        3 | 4 => return true,
        2 => return false,
        _ => {}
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
        evaluate(vm, m)?;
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
