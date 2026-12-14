//! Module records, loading and linking (ECMA-262 16.2.1): the module graph is loaded through the host and every
//! import / indirect export is resolved (ResolveExport) before anything runs. Errors here are SyntaxErrors
//! thrown at link time.

use crate::ast::*;
use crate::{Host, JsError};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Request {
    pub specifier: String,
    pub json: bool,
}

#[derive(Clone, Debug)]
pub enum ImportName {
    Name(String),
    Namespace,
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
    pub json: bool,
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

fn request_of(reqs: &mut Vec<Request>, spec: &Str16, attrs: &[(ModuleName, Str16)]) -> Result<usize, JsError> {
    let mut json = false;
    for (k, v) in attrs {
        // HostGetSupportedImportAttributes: only `type` is supported, with the value "json".
        if name_of(k) != "type" {
            return Err(syntax("unsupported import attribute"));
        }
        if String::from_utf16_lossy(v) != "json" {
            return Err(syntax("unsupported module type"));
        }
        json = true;
    }
    let specifier = String::from_utf16_lossy(spec);
    if let Some(i) = reqs.iter().position(|r| r.specifier == specifier && r.json == json) {
        return Ok(i);
    }
    reqs.push(Request { specifier, json });
    Ok(reqs.len() - 1)
}

/// Builds the import / export entries of a parsed module (ParseModule steps 4-10).
pub fn record_of(name: &str, prog: &Program) -> Result<ModuleRecord, JsError> {
    let mut m = ModuleRecord { name: name.to_string(), ..ModuleRecord::default() };
    let mut exports: Vec<ExportEntry> = Vec::new();
    for s in &prog.body {
        match s {
            Stmt::Import(d) => {
                let r = request_of(&mut m.requests, &d.specifier, &d.attributes)?;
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
                    let r = request_of(&mut m.requests, spec, attrs)?;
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
                    let r = request_of(&mut m.requests, from, attributes)?;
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
                ImportName::Namespace => m.local_exports.push(e),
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
fn resolve_export(mods: &[ModuleRecord], m: usize, name: &str, set: &mut Vec<(usize, String)>) -> Option<Resolved> {
    if set.iter().any(|(mm, n)| *mm == m && n == name) {
        return None; // circular import request
    }
    set.push((m, name.to_string()));
    let rec = &mods[m];
    if rec.json {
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

/// Loads the whole graph from `root` (already parsed) and checks that every import and re-export resolves.
pub fn load_and_link(host: &mut dyn Host, root_name: &str, root: &Program, max_depth: u32) -> Result<(), JsError> {
    let mut mods = alloc::vec![record_of(root_name, root)?];
    let mut i = 0;
    while i < mods.len() {
        let reqs = mods[i].requests.clone();
        let referrer = mods[i].name.clone();
        let mut loaded = Vec::new();
        for r in reqs {
            let Some((resolved, source)) = host.load_module(&r.specifier, &referrer) else {
                return Err(JsError::Thrown { name: "TypeError".into(), message: alloc::format!("cannot load module {}", r.specifier) });
            };
            if let Some(k) = mods.iter().position(|m| m.name == resolved && m.json == r.json) {
                loaded.push(k);
                continue;
            }
            let rec = if r.json {
                if !crate::json_check::is_valid_json(&source) {
                    return Err(syntax("invalid JSON module"));
                }
                ModuleRecord { name: resolved, json: true, ..ModuleRecord::default() }
            } else {
                let prog = crate::parser::parse_program(&source, true, max_depth).map_err(|e| {
                    if e.unsupported { JsError::Unsupported(e.msg) } else { syntax(&e.msg) }
                })?;
                record_of(&resolved, &prog)?
            };
            mods.push(rec);
            loaded.push(mods.len() - 1);
            if mods.len() > 10_000 {
                return Err(JsError::OutOfMemory);
            }
        }
        mods[i].loaded = loaded;
        i += 1;
    }
    // Link: InitializeEnvironment checks for every module.
    for m in 0..mods.len() {
        for e in &mods[m].indirect_exports {
            let Some(name) = &e.export else { continue };
            match resolve_export(&mods, m, name, &mut Vec::new()) {
                Some(Resolved::Ambiguous) | None => return Err(syntax("unresolvable or ambiguous export")),
                _ => {}
            }
        }
        for ie in &mods[m].imports {
            let Some(&target) = mods[m].loaded.get(ie.request) else { continue };
            if let ImportName::Name(n) = &ie.import {
                match resolve_export(&mods, target, n, &mut Vec::new()) {
                    Some(Resolved::Ambiguous) | None => return Err(syntax("unresolvable or ambiguous import")),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
