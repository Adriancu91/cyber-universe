//! Module manager: installs, starts, stops and removes modules. A module is a package (`.cum` = a
//! ustar archive) with a `module.toml` description and its files; it is installed in
//! `/disk/modules/<name>/` (a FAT32 volume marked for writing) and listed in `/disk/modules/index`.
//! Format: docs/specs/MODULE.md.

use crate::fs::{self, FsError, Kind};
use crate::sched::Mutex;
use alloc::{format, string::String, vec::Vec};

/// Where modules are installed.
pub const ROOT: &str = "/disk/modules";

#[derive(Debug, PartialEq, Eq)]
pub enum ModError {
    Fs(FsError),
    BadPackage(&'static str),
    AlreadyInstalled,
    NotInstalled,
    /// A module this one needs is not installed.
    MissingDependency(String),
    /// Another installed module needs this one.
    NeededBy(String),
    Running,
    NotRunning,
    NoProgram,
    Spawn,
    /// P6-TUF-73: no version kept from before an update.
    NoPrevious,
}

impl ModError {
    pub fn message(&self) -> String {
        match self {
            ModError::Fs(e) => String::from(e.message()),
            ModError::BadPackage(why) => format!("pachet stricat: {}", why),
            ModError::AlreadyInstalled => String::from("modulul e deja instalat"),
            ModError::NotInstalled => String::from("modulul nu e instalat"),
            ModError::MissingDependency(d) => format!("lipseste modulul necesar {}", d),
            ModError::NeededBy(d) => format!("modulul {} are nevoie de el", d),
            ModError::Running => String::from("modulul merge; opreste-l intai"),
            ModError::NotRunning => String::from("modulul nu merge"),
            ModError::NoProgram => String::from("modulul nu are program de pornire"),
            ModError::Spawn => String::from("programul modulului nu porneste"),
            ModError::NoPrevious => String::from("nu exista o versiune dinainte (se pastreaza la prima actualizare)"),
        }
    }
}

impl From<FsError> for ModError {
    fn from(e: FsError) -> Self {
        ModError::Fs(e)
    }
}

/// What `module.toml` says.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    /// Program to run on `start`, relative to the module's folder.
    pub start: Option<String>,
    pub depends: Vec<String>,
    /// P6-TUF-27: the rights the module asks for (`drepturi`; see `proc::rights::module_rights`).
    pub rights: Vec<String>,
}

/// Reads the small part of TOML that manifests use: `key = "text"` and `key = ["a", "b"]` lines,
/// `#` comments, blank lines.
pub fn parse_manifest(text: &str) -> Result<Manifest, ModError> {
    let mut m = Manifest::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(ModError::BadPackage("rand fara '=' in module.toml"))?;
        let value = value.trim();
        let string = |v: &str| -> Result<String, ModError> {
            let v = v.trim();
            (v.len() >= 2 && v.starts_with('"') && v.ends_with('"') && !v[1..v.len() - 1].contains('"'))
                .then(|| String::from(&v[1..v.len() - 1]))
                .ok_or(ModError::BadPackage("valoare fara ghilimele in module.toml"))
        };
        match key.trim() {
            "name" => m.name = string(value)?,
            "version" => m.version = string(value)?,
            "description" => m.description = string(value)?,
            "start" => m.start = Some(string(value)?),
            k @ ("depends" | "drepturi") => {
                let inner = value
                    .strip_prefix('[')
                    .and_then(|v| v.strip_suffix(']'))
                    .ok_or(ModError::BadPackage("depends si drepturi trebuie sa fie liste [..]"))?;
                for item in inner.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let v = string(item)?;
                    if k == "depends" { m.depends.push(v) } else { m.rights.push(v) }
                }
            }
            _ => {} // unknown keys are allowed (newer packages)
        }
    }
    let name_ok = !m.name.is_empty() && m.name.len() <= 32 && m.name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    if !name_ok {
        return Err(ModError::BadPackage("nume de modul invalid (a-z, 0-9, -)"));
    }
    if m.version.is_empty() {
        return Err(ModError::BadPackage("lipseste version"));
    }
    if m.start.as_deref().is_some_and(|s| !safe_relative(s)) {
        return Err(ModError::BadPackage("start invalid"));
    }
    Ok(m)
}

/// A path inside the module's folder: relative, no `..`.
fn safe_relative(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && path.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

fn dir(name: &str) -> String {
    format!("{}/{}", ROOT, name)
}

/// Modules started by `start` and still running: (name, program thread).
static RUNNING: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

fn running_id(name: &str) -> Option<u64> {
    let mut list = RUNNING.lock();
    list.retain(|&(_, id)| crate::proc::running(id));
    list.iter().find(|(n, _)| n == name).map(|&(_, id)| id)
}

/// The installed modules, from the index.
pub fn installed() -> Result<Vec<Manifest>, ModError> {
    let index = match fs::read_all(&format!("{}/index", ROOT)) {
        Ok(d) => d,
        Err(FsError::NotFound) => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut out = Vec::new();
    for name in String::from_utf8_lossy(&index).lines().map(str::trim).filter(|l| !l.is_empty()) {
        let text = fs::read_all(&format!("{}/module.toml", dir(name)))?;
        out.push(parse_manifest(&String::from_utf8_lossy(&text))?);
    }
    Ok(out)
}

/// Rewrites the index with these module names.
fn write_index(names: &[String]) -> Result<(), ModError> {
    let path = format!("{}/index", ROOT);
    match fs::remove(&path) {
        Ok(()) | Err(FsError::NotFound) => {}
        Err(e) => return Err(e.into()),
    }
    fs::create(&path, Kind::File)?;
    let mut text = String::new();
    for n in names {
        text.push_str(n);
        text.push('\n');
    }
    fs::write(&path, 0, text.as_bytes())?;
    Ok(())
}

/// A package read and checked: module.toml's text, its manifest, the other entries (name, is a folder, content).
type Package<'a> = (String, Manifest, Vec<(String, bool, &'a [u8])>);

/// Reads a `.cum` (tar) already loaded in `data` and checks its paths and module.toml.
fn read_package(data: &[u8]) -> Result<Package<'_>, ModError> {
    let mut manifest = None;
    let mut files: Vec<(String, bool, &[u8])> = Vec::new();
    let mut bad = false;
    crate::fs::tar::for_each(&data, |e| {
        if !safe_relative(&e.name) {
            bad = true;
        } else if e.name == "module.toml" {
            manifest = Some(String::from_utf8_lossy(e.data).into_owned());
        } else {
            files.push((e.name, e.is_dir, e.data));
        }
    })
    .map_err(ModError::BadPackage)?;
    if bad {
        return Err(ModError::BadPackage("cale periculoasa in arhiva"));
    }
    let toml_text = manifest.ok_or(ModError::BadPackage("lipseste module.toml"))?;
    let m = parse_manifest(&toml_text)?;
    Ok((toml_text, m, files))
}

/// Writes a package's files into the new folder `base` (module.toml first).
fn write_tree(base: &str, toml_text: &str, files: &[(String, bool, &[u8])]) -> Result<(), ModError> {
    fs::create(base, Kind::Dir)?;
    let toml = format!("{}/module.toml", base);
    fs::create(&toml, Kind::File)?;
    fs::write(&toml, 0, toml_text.as_bytes())?;
    for (name, is_dir, content) in files {
        let path = format!("{}/{}", base, name);
        // Folders above the file (archives do not always list them).
        let mut at = String::from(base);
        let parts: Vec<&str> = name.split('/').collect();
        for p in &parts[..parts.len() - 1] {
            at = format!("{}/{}", at, p);
            match fs::create(&at, Kind::Dir) {
                Ok(()) | Err(FsError::AlreadyExists) => {}
                Err(e) => return Err(e.into()),
            }
        }
        if *is_dir {
            match fs::create(&path, Kind::Dir) {
                Ok(()) | Err(FsError::AlreadyExists) => {}
                Err(e) => return Err(e.into()),
            }
        } else {
            fs::create(&path, Kind::File)?;
            fs::write(&path, 0, content)?;
        }
    }
    Ok(())
}

/// The folder inside a module that holds its own data (P6-TUF-26): kept when the module is updated.
pub const DATA: &str = "date";

/// P6-TUF-26 step 3: replaces an installed module with the newer package at `package`, keeping its `date/` folder.
/// The module must be stopped and the new version's dependencies installed. The new files are written next to the old
/// ones first (`<name>.nou`); only then do the folders swap, so a failure while writing leaves the old module as it was.
pub fn upgrade(package: &str) -> Result<Manifest, ModError> {
    let data = fs::read_all(package)?;
    let (toml_text, m, files) = read_package(&data)?;
    let present = installed()?;
    let old = present.iter().find(|p| p.name == m.name).ok_or(ModError::NotInstalled)?;
    if let Some(d) = m.depends.iter().find(|d| !present.iter().any(|p| &p.name == *d)) {
        return Err(ModError::MissingDependency(d.clone()));
    }
    if is_running(&m.name) {
        return Err(ModError::Running);
    }
    // The package does not bring data of its own: the module's data stays the module's.
    let files: Vec<(String, bool, &[u8])> =
        files.into_iter().filter(|(n, _, _)| n != DATA && !n.starts_with("date/")).collect();
    let (base, new, gone) = (dir(&m.name), format!("{}.nou", dir(&m.name)), format!("{}.vechi", dir(&m.name)));
    for leftover in [&new, &gone] {
        match remove_tree(leftover) {
            Ok(()) | Err(FsError::NotFound) => {}
            Err(e) => return Err(e.into()),
        }
    }
    if let Err(e) = write_tree(&new, &toml_text, &files) {
        let _ = remove_tree(&new);
        return Err(e);
    }
    let data_dir = format!("{}/{}", base, DATA);
    if fs::kind(&data_dir).is_ok() {
        if let Err(e) = fs::rename(&data_dir, &format!("{}/{}", new, DATA)) {
            let _ = remove_tree(&new);
            return Err(e.into());
        }
    }
    fs::rename(&base, &gone)?;
    fs::rename(&new, &base)?;
    // P6-TUF-73 (coada #72): the version before stays as `<name>.inainte` (without its data, which moved on), so
    // `rollback` can put it back; only one is kept (two versions in all).
    let before = previous_dir(&m.name);
    match remove_tree(&before) {
        Ok(()) | Err(FsError::NotFound) => {}
        Err(e) => crate::warn!("mod: versiunea dinainte a lui {} nu se poate sterge: {:?}", m.name, e),
    }
    if fs::rename(&gone, &before).is_err() {
        let _ = remove_tree(&gone);
    }
    crate::info!("mod: actualizat {} {} -> {} (versiunea {} pastrata)", m.name, old.version, m.version, old.version);
    let more = unapproved(&m);
    if !more.is_empty() {
        crate::info!("mod: {} cere drepturi noi: {} (porneste cu cele aprobate pana le aprobi)", m.name, more.join(", "));
    }
    Ok(m)
}

/// P6-TUF-73: where the version before the last update of a module is kept.
fn previous_dir(name: &str) -> String {
    format!("{}/{}.inainte", ROOT, name)
}

/// P6-TUF-73: the version kept from before the last update, if any.
pub fn previous(name: &str) -> Option<Manifest> {
    // P6-373 (safety): only for an installed module (the name then has no `/` or `..`: no other folder is read).
    if !installed().ok()?.iter().any(|m| m.name == name) {
        return None;
    }
    let text = fs::read_all(&format!("{}/module.toml", previous_dir(name))).ok()?;
    parse_manifest(&String::from_utf8_lossy(&text)).ok()
}

/// P6-TUF-73 (coada #72): puts back the version from before the last update; the version it replaces is kept in its
/// place, so the same call goes forward again. The module must be stopped; its data (`date/`) moves with it.
/// Returns (the version now installed, the version kept).
pub fn rollback(name: &str) -> Result<(Manifest, Manifest), ModError> {
    let present = installed()?;
    let now = present.iter().find(|p| p.name == name).ok_or(ModError::NotInstalled)?.clone();
    let back = previous(name).ok_or(ModError::NoPrevious)?;
    if back.name != name {
        return Err(ModError::NoPrevious);
    }
    if let Some(d) = back.depends.iter().find(|d| !present.iter().any(|p| &p.name == *d)) {
        return Err(ModError::MissingDependency(d.clone()));
    }
    if is_running(name) {
        return Err(ModError::Running);
    }
    let (base, before, swap) = (dir(name), previous_dir(name), format!("{}.schimb", dir(name)));
    match remove_tree(&swap) {
        Ok(()) | Err(FsError::NotFound) => {}
        Err(e) => return Err(e.into()),
    }
    let data_dir = format!("{}/{}", base, DATA);
    if fs::kind(&data_dir).is_ok() {
        fs::rename(&data_dir, &format!("{}/{}", before, DATA))?;
    }
    fs::rename(&base, &swap)?;
    fs::rename(&before, &base)?;
    fs::rename(&swap, &before)?;
    crate::info!("mod: {} inapoi la {} (versiunea {} pastrata)", name, back.version, now.version);
    Ok((back, now))
}

/// Installs the package at `package` (a `.cum` file). Returns its manifest.
pub fn install(package: &str) -> Result<Manifest, ModError> {
    grandfather()?;
    let data = fs::read_all(package)?;
    let (toml_text, m, files) = read_package(&data)?;
    let present = installed()?;
    if present.iter().any(|p| p.name == m.name) {
        return Err(ModError::AlreadyInstalled);
    }
    if let Some(d) = m.depends.iter().find(|d| !present.iter().any(|p| &p.name == *d)) {
        return Err(ModError::MissingDependency(d.clone()));
    }
    match fs::create(ROOT, Kind::Dir) {
        Ok(()) | Err(FsError::AlreadyExists) => {}
        Err(e) => return Err(e.into()),
    }
    let base = dir(&m.name);
    let copy = || -> Result<(), ModError> {
        write_tree(&base, &toml_text, &files)?;
        let mut names: Vec<String> = present.iter().map(|p| p.name.clone()).collect();
        names.push(m.name.clone());
        write_index(&names)
    };
    if let Err(e) = copy() {
        let _ = remove_tree(&base); // leave nothing half-installed
        return Err(e);
    }
    crate::info!("mod: instalat {} {}", m.name, m.version);
    Ok(m)
}

/// Deletes a folder and everything in it.
fn remove_tree(path: &str) -> Result<(), FsError> {
    if fs::kind(path)? == Kind::Dir {
        for (name, _) in fs::list(path)? {
            remove_tree(&format!("{}/{}", path, name))?;
        }
    }
    fs::remove(path)
}

// ---- P6-TUF-27 (coada #25): the rights of each module, approved by Adrian ----
// `<ROOT>/<name>.drepturi` holds the approved list (`drepturi = [..]`), next to the module's folder, so the module never
// sees it (it sees only its own folder). Installing does not approve: `approve` does, after Adrian said yes to the list
// the store showed him. A module without approved rights starts with only its own folder. The modules installed before
// P6-TUF-27 get, once, the rights they had (all, or the ones their module.toml lists): `<ROOT>/.drepturi-v1` marks
// that this was done.

fn approved_path(name: &str) -> String {
    format!("{}/{}.drepturi", ROOT, name)
}

/// The approved rights of a module (empty: none approved).
pub fn approved(name: &str) -> Vec<String> {
    let text = fs::read_all(&approved_path(name)).unwrap_or_default();
    parse_manifest(&format!("name = \"{}\"\nversion = \"0\"\n{}", name, String::from_utf8_lossy(&text))).map(|m| m.rights).unwrap_or_default()
}

fn write_approved(name: &str, rights: &[String]) -> Result<(), ModError> {
    let path = approved_path(name);
    match fs::remove(&path) {
        Ok(()) | Err(FsError::NotFound) => {}
        Err(e) => return Err(e.into()),
    }
    fs::create(&path, Kind::File)?;
    let list: Vec<String> = rights.iter().map(|r| format!("\"{}\"", r)).collect();
    fs::write(&path, 0, format!("drepturi = [{}]\n", list.join(", ")).as_bytes())?;
    Ok(())
}

/// Gives the modules installed before P6-TUF-27 their rights of before, once.
fn grandfather() -> Result<(), ModError> {
    let marker = format!("{}/.drepturi-v1", ROOT);
    if fs::kind(ROOT).is_err() || fs::kind(&marker).is_ok() {
        return Ok(());
    }
    for m in installed()? {
        if fs::kind(&approved_path(&m.name)).is_err() {
            let rights = if m.rights.is_empty() { alloc::vec![String::from("toate")] } else { m.rights.clone() };
            write_approved(&m.name, &rights)?;
            crate::info!("mod: {}: drepturile de pana acum, date o singura data ({})", m.name, rights.join(", "));
        }
    }
    fs::create(&marker, Kind::File)?;
    Ok(())
}

/// Approves the rights a module asks for (its module.toml), after Adrian's yes.
pub fn approve(name: &str) -> Result<Vec<String>, ModError> {
    grandfather()?;
    let m = installed()?.into_iter().find(|m| m.name == name).ok_or(ModError::NotInstalled)?;
    write_approved(name, &m.rights)?;
    crate::info!("mod: {}: drepturi aprobate: {}", name, if m.rights.is_empty() { String::from("doar dosarul lui") } else { m.rights.join(", ") });
    Ok(m.rights)
}

/// Takes back one approved right (`Some`) or all of them (`None`), from Setari (P6-TUF-27 step 6). A program of the
/// module already running keeps what it started with until it ends; the next start gets the smaller list.
pub fn revoke(name: &str, right: Option<&str>) -> Result<Vec<String>, ModError> {
    grandfather()?;
    let m = installed()?.into_iter().find(|m| m.name == name).ok_or(ModError::NotInstalled)?;
    let mut list = approved(name);
    if list.iter().any(|r| r == "toate") {
        // "toate" (a module from before) becomes what it asks for, then that right comes off.
        list = m.rights.clone();
    }
    match right {
        Some(r) => list.retain(|x| x != r),
        None => list.clear(),
    }
    write_approved(name, &list)?;
    crate::info!("mod: {}: drept retras {}; raman: {}", name, right.unwrap_or("(toate)"), if list.is_empty() { String::from("doar dosarul lui") } else { list.join(", ") });
    Ok(list)
}

/// Every installed module with what it asks for and what is approved: `name<TAB>asked,...<TAB>approved,...` lines.
pub fn rights_table() -> Result<String, ModError> {
    grandfather()?;
    let mut out = String::new();
    for m in installed()? {
        out.push_str(&format!("{}\t{}\t{}\n", m.name, m.rights.join(","), approved(&m.name).join(",")));
    }
    Ok(out)
}

/// The rights a module asks for that are not approved (an update that wants more).
pub fn unapproved(m: &Manifest) -> Vec<String> {
    let ok = approved(&m.name);
    if ok.iter().any(|r| r == "toate") {
        return Vec::new();
    }
    m.rights.iter().filter(|r| r.as_str() != "fisiere-proprii" && !ok.contains(r)).cloned().collect()
}

/// The name of the module a program path belongs to (`/disk/modules/<name>/...`).
pub fn owner_of(path: &str) -> Option<String> {
    let canon = crate::proc::rights::canonical(path)?;
    let rest = canon.strip_prefix(ROOT)?.strip_prefix('/')?;
    let (name, _) = rest.split_once('/')?;
    installed().ok()?.into_iter().find(|m| m.name == name).map(|m| m.name)
}

/// The rights a module's program starts with.
pub fn rights_of(name: &str) -> crate::proc::rights::Rights {
    let _ = grandfather();
    crate::proc::rights::module_rights(name, &approved(name))
}

/// Starts a module's program. Returns its thread id.
pub fn start(name: &str) -> Result<u64, ModError> {
    let m = installed()?.into_iter().find(|m| m.name == name).ok_or(ModError::NotInstalled)?;
    if running_id(name).is_some() {
        return Err(ModError::Running);
    }
    let program = format!("{}/{}", dir(name), m.start.ok_or(ModError::NoProgram)?);
    // Logged before the spawn: the new program may run (and print) before the line after it.
    crate::info!("mod: pornesc {} ({})", name, program);
    let id = crate::proc::spawn_path_with(&program, &[&program], rights_of(name)).map_err(|_| ModError::Spawn)?;
    RUNNING.lock().push((String::from(name), id));
    crate::info!("mod: pornit {} (firul {})", name, id);
    Ok(id)
}

/// Stops a module's program and waits for it to end.
pub fn stop(name: &str) -> Result<(), ModError> {
    let id = running_id(name).ok_or(ModError::NotRunning)?;
    crate::proc::kill(id);
    let code = crate::proc::wait(id);
    RUNNING.lock().retain(|&(_, t)| t != id);
    crate::info!("mod: oprit {} (cod {})", name, code);
    Ok(())
}

/// Whether a module's program is running.
pub fn is_running(name: &str) -> bool {
    running_id(name).is_some()
}

/// Uninstalls a module (it must be stopped, and no other module may need it).
pub fn remove(name: &str) -> Result<(), ModError> {
    let present = installed()?;
    if !present.iter().any(|m| m.name == name) {
        return Err(ModError::NotInstalled);
    }
    if let Some(user) = present.iter().find(|m| m.depends.iter().any(|d| d == name)) {
        return Err(ModError::NeededBy(user.name.clone()));
    }
    if is_running(name) {
        return Err(ModError::Running);
    }
    remove_tree(&dir(name))?;
    let _ = remove_tree(&previous_dir(name));
    let _ = fs::remove(&approved_path(name));
    let names: Vec<String> = present.iter().filter(|m| m.name != name).map(|m| m.name.clone()).collect();
    write_index(&names)?;
    crate::info!("mod: sters {}", name);
    Ok(())
}
