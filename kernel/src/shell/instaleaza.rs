//! P6-552 (C-203, PLAN-OS 3.6; Adrian 18 Dec 22:39 "da" for the OS on the Kingston SSD, at the probe): the OS that runs
//! from the stick is put on the computer's own data partition (`/disk`, marked `cyber.rw`), next to what is already there:
//!
//!   instaleaza-os         what it would do; nothing is written
//!   instaleaza-os scrie   does it; only with the stick file `hub/permite-disc` (used up after a good installation)
//!   instaleaza-os firmware   P6-565 (Adrian, 21 Dec 08:10: "da"): only the board's four files, from the stick on the disk
//!   instaleaza-os kronos     P6-571 (C-205 p. 1, Adrian 21 Dec 22:36: "da"): Kronos's conversation models (`kronos/`), the
//!                            texts of his notes and the named training packages, from the stick on the disk ([`KRONOS_DIRS`])
//!
//! No partition is made, formatted or changed, and none of the files already on the disk is removed or written over,
//! except the files of an OS installed there before. Written: `EFI/BOOT/BOOTX64.EFI` (our starter, P6-553), `EFI/cyber/limine.efi`, `boot/limine/limine.conf`,
//! `boot/kernel`, `boot/initrd.tar`, `VERSIUNE`, `ACTUALIZARE.toml` (if the stick has it), and the files of `config/` the
//! disk does not have (the settings). P6-555 (Adrian, 19 Dec 11:07: "da", the keys on the disk too, so the OS works without
//! the stick): also `github.token` and, of `hub/`, the keys, the switches and the journals of numbers ([`hub_file`]). The
//! stick keeps its own. The NVIDIA firmware goes there only by `instaleaza-os firmware`, each file checked against Cyber-GPU's
//! pinned size and SHA-256 before and after; it never goes in the repo, in an image or in the hub. Every other secret (the vault, `claude.key`, the passwords, the remote screen's key), the lists and
//! the one-use `permite-disc` stay on the stick only; the rows at the end name what was left behind.
//!
//! A cut at any moment leaves a disk that either does not start (the firmware goes on to the stick / Windows) or starts a
//! whole OS: every file is first written as `<name>.nou` and read back (SHA-256); then the old starter, if any, goes away,
//! the files get their names, and `EFI/BOOT/BOOTX64.EFI` comes last.

use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};

const FROM: &str = "/usb";
const TO: &str = "/disk";
const STARTER: &str = "EFI/BOOT/BOOTX64.EFI";
/// P6-553: on the disk the first program is ours (`pornitor/`, carried in the initrd): it starts Limine, the one of the
/// version in `boot/` or the one of `boot/vechi/` when the new version does not start.
const OUR_STARTER: &str = "/etc/pornitor.efi";
const LIMINE: &str = "EFI/cyber/limine.efi";
/// Every file of the OS that must be there, in the order they are put in place: `VERSIUNE` first (it says the other
/// files are ours, so a cut installation can be run again), the starter last.
const FILES: [&str; 6] = ["VERSIUNE", "boot/kernel", "boot/initrd.tar", crate::pornire::CONF, LIMINE, STARTER];
const OPTIONAL: &str = "ACTUALIZARE.toml";
const BLOCK: usize = 1 << 20;
/// Free space kept on the disk beyond the OS: room for the two more copies an update needs, and for the reports.
const COPIES: u64 = 3;
const SPARE: u64 = 4 << 20;
const P: &str = "instaleaza-os";
const TOKEN: &str = "github.token";
/// P6-555: the switches of `hub/` that are neither `permite-…` nor a key nor a `.conf`.
const SWITCHES: [&str; 5] = ["asculta", "la-pornire", "coada-pornita", "coada-reporneste", "panou-la-pornire"];
/// The journals of the numbers / IDs already used: the two copies are joined, so a command that ran never runs again.
const JOURNALS: [&str; 4] = [super::agentplaca::JOURNAL, super::urgenta::JOURNAL, super::panou::COMMAND_JOURNAL, "facute.txt"];

fn at(dir: &str, rel: &str) -> String {
    format!("{}/{}", dir, rel)
}

/// Where a file of the disk comes from.
fn source(rel: &str) -> String {
    match rel {
        STARTER => String::from(OUR_STARTER),
        LIMINE => at(FROM, STARTER),
        _ => at(FROM, rel),
    }
}

fn err(what: &str, e: fs::FsError) -> String {
    format!("{}: {}", what, e.message())
}

/// `instaleaza-os [scrie | firmware]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let write = match args {
        [] => false,
        ["scrie"] => true,
        ["firmware"] => return firmware(&pinned()),
        ["kronos"] => return kronos(),
        _ => {
            return vec![format!(
                "folosire: {} (doar arata) | {} scrie (cere fisierul hub/{} pe stick) | {} firmware (fisierele placii video de pe stick pe disc) | {} kronos (modelele de conversatie, textele notelor si pachetele de antrenare de pe stick pe disc)",
                P, P, super::agentplaca::DISK_KEY, P, P
            )];
        }
    };
    let mut rows = Vec::new();
    if let Err(e) = run(write, &mut rows) {
        rows.push(format!("{}: REFUZAT: {}", P, e));
    }
    rows
}

/// A file of the board's firmware under `firmware/`: its path there, its size, its SHA-256.
type Pin = (&'static str, u64, [u8; 32]);

fn pinned() -> Vec<Pin> {
    nvidia_ga104::firmware::GSP_570_144.iter().map(|p| (p.path, p.size, p.sha256)).collect()
}

/// P6-565: the files `pins` and the licence next to them, from the stick on the own disk. From the stick's OS: `/usb` (or the
/// second stick) -> `/disk`; from the disk's own OS: the stick is `/usb2`, the disk `/usb`.
fn firmware(pins: &[Pin]) -> Vec<String> {
    let mut rows = Vec::new();
    let (sticks, to): (&[&str], &str) = if fs::started_from_own_disk() { (&["/usb2"], "/usb") } else { (&["/usb", "/usb2"], TO) };
    match firmware_run(pins, sticks, to, &mut rows) {
        Ok(()) => rows.push(format!("{} firmware: GATA: firmware-ul placii e si pe discul propriu; OS-ul pornit fara stick il gaseste acolo", P)),
        Err(e) => rows.push(format!("{} firmware: REFUZAT: {}", P, e)),
    }
    rows
}

fn firmware_run(pins: &[Pin], sticks: &[&str], to: &str, rows: &mut Vec<String>) -> Result<(), String> {
    if !fs::own_disk_writable() || fs::kind(&at(to, "cyber.rw")).is_err() {
        return Err(format!("{} nu e o partitie a discului propriu cu cyber.rw", to));
    }
    let place = |dir: &str, rel: &str| format!("{}/firmware/{}", dir, rel);
    let is = |path: &str, pin: &Pin| Ok::<bool, String>(fs::size(path) == Ok(pin.1) && pass(path, None)? == pin.2);
    let mut todo: Vec<(String, &str)> = Vec::new();
    let mut need = SPARE;
    // Every file is found and checked before the first one is written.
    for pin in pins {
        if is(&place(to, pin.0), pin)? {
            rows.push(format!("{} firmware: {}: deja pe disc, suma SHA-256 buna", P, pin.0));
            continue;
        }
        let Some(from) = sticks.iter().map(|d| place(d, pin.0)).find(|p| fs::kind(p) == Ok(Kind::File)) else {
            return Err(format!("{} nu e pe stick; nimic scris", pin.0));
        };
        if !is(&from, pin)? {
            return Err(format!("{}: nu e fisierul oficial 570.144 (marimea sau suma SHA-256 difera); nimic scris", from));
        }
        need += pin.1;
        todo.push((from, pin.0));
    }
    let free = fs::space(to).ok().flatten().map(|(_, f)| f).unwrap_or(0);
    if free < need {
        return Err(format!("e nevoie de {} MiB liberi pe disc, sunt {}; nimic scris", need >> 20, free >> 20));
    }
    for (from, rel) in &todo {
        let dest = place(to, rel);
        if let Err(e) = copy_new(from, &dest).map(|_| ()) {
            let _ = fs::remove(&format!("{}.nou", dest));
            return Err(e);
        }
        into_place(&dest)?;
        let _ = super::auto::push_safety_clock(120_000);
        rows.push(format!("{} firmware: {}: copiat si recitit, suma SHA-256 buna", P, rel));
    }
    // NVIDIA's licence stays next to its files.
    let licence = nvidia_ga104::fw_check::LICENCE;
    if let Some(from) = sticks.iter().map(|d| place(d, licence)).find(|p| fs::kind(p) == Ok(Kind::File)) {
        if fs::kind(&place(to, licence)).is_err() {
            copy_new(&from, &place(to, licence)).map(|_| ())?;
            into_place(&place(to, licence))?;
        }
    } else {
        rows.push(format!("{} firmware: ATENTIE: {} nu e pe stick, langa fisiere", P, licence));
    }
    Ok(())
}

/// The SHA-256 of `path`, read block by block; with `to`, every block is also written there.
fn pass(path: &str, to: Option<&str>) -> Result<[u8; 32], String> {
    let size = fs::size(path).map_err(|e| err(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut pos = 0u64;
    while pos < size {
        let n = (size - pos).min(BLOCK as u64) as usize;
        let got = fs::read(path, pos, &mut buf[..n]).map_err(|e| err(path, e))?;
        if got == 0 {
            return Err(format!("{}: citire scurta la {}", path, pos));
        }
        h.update(&buf[..got]);
        if let Some(to) = to
            && fs::write(to, pos, &buf[..got]).map_err(|e| err(to, e))? != got
        {
            return Err(format!("{}: discul nu a primit tot blocul", to));
        }
        pos += got as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok(d)
}

/// `from` -> `<to>.nou`, read back and compared; the SHA-256 of what was copied.
fn copy_new(from: &str, to: &str) -> Result<[u8; 32], String> {
    let new = format!("{}.nou", to);
    if let Some((dir, _)) = to.rsplit_once('/') {
        fs::create_dirs(dir).map_err(|e| err(dir, e))?;
    }
    let _ = fs::remove(&new); // of a cut installation
    fs::create(&new, Kind::File).map_err(|e| err(&new, e))?;
    let want = pass(from, Some(&new))?;
    fs::flush(&new).map_err(|e| err(&new, e))?;
    if pass(&new, None)? != want {
        return Err(format!("{}: ce am citit inapoi nu e ce am scris", new));
    }
    Ok(want)
}

/// `<to>.nou` becomes `to`.
fn into_place(to: &str) -> Result<(), String> {
    if fs::kind(to).is_ok() {
        fs::remove(to).map_err(|e| err(to, e))?;
    }
    fs::rename(&format!("{}.nou", to), to).map_err(|e| err(to, e))?;
    fs::flush(to).map_err(|e| err(to, e))
}

/// P6-571 (C-205 p. 1): what Kronos needs from the stick so that the OS started from the disk works without it: the
/// conversation models (`kronos/`, read by `kronos` from `/disk/kronos` or `/usb/kronos`), the texts of his notes
/// (`--note-kronos <dosar>/antrenare`, `NOTE_FILES` of `kronos.rs`) and the packages asked for by name
/// (`antrenare copiaza-pachet <nume>`). Not `antrenare/pachet`: on the disk that is where `copiaza-pachet` puts the one
/// package in use; not `antrenare/date` (`antrenare copiaza-date` has its own checks).
pub const KRONOS_DIRS: [&str; 5] = ["kronos", "antrenare/validare", "antrenare/examen_bpb", "antrenare/martori", "antrenare/pachete"];
const KRONOS_MAX_FILES: usize = 4000;
const KRONOS_MAX_DEPTH: usize = 6;
/// Free space kept on the disk beyond the copy (the reports and the next checkpoints are written there too); at most
/// an eighth of a small disk.
const KRONOS_SPARE: u64 = 256 << 20;
const SUMS: &str = "SHA256SUMS";

fn hex(d: &[u8; 32]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

/// `instaleaza-os kronos`: from the stick's OS `/usb` (or the second stick) -> `/disk`; from the disk's own OS `/usb2` -> `/usb`.
fn kronos() -> Vec<String> {
    let mut rows = Vec::new();
    let (sticks, to): (&[&str], &str) = if fs::started_from_own_disk() { (&["/usb2"], "/usb") } else { (&["/usb", "/usb2"], TO) };
    if let Err(e) = kronos_run(sticks, to, &mut rows) {
        rows.push(format!("{} kronos: REFUZAT: {}", P, e));
    }
    rows
}

/// Every file under `root/rel`, as paths relative to `root`; the pieces of a cut copy (`.nou`, `.tmp`) are not files.
fn walk(root: &str, rel: &str, depth: usize, out: &mut Vec<String>) -> Result<(), String> {
    let dir = at(root, rel);
    let mut items = fs::list(&dir).map_err(|e| err(&dir, e))?;
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, kind) in items {
        if name == "." || name == ".." || name.ends_with(".nou") || name.ends_with(".tmp") {
            continue;
        }
        let r = format!("{}/{}", rel, name);
        match kind {
            Kind::Dir if depth >= KRONOS_MAX_DEPTH => return Err(format!("{}: prea multe dosare unul in altul; nimic scris", at(root, &r))),
            Kind::Dir => walk(root, &r, depth + 1, out)?,
            _ => {
                if out.len() >= KRONOS_MAX_FILES {
                    return Err(format!("mai mult de {} fisiere sub {}; nimic scris", KRONOS_MAX_FILES, dir));
                }
                out.push(r);
            }
        }
    }
    Ok(())
}

/// The SHA-256 the stick itself gives for `rel` (a `<name>.sha256` next to it, or its line in the folder's
/// `SHA256SUMS`), if any: the first 64 hexadecimal characters, lower case.
fn declared(stick: &str, rel: &str) -> Option<String> {
    let (dir, name) = rel.rsplit_once('/')?;
    let first = |t: &[u8]| -> Option<String> {
        let t = core::str::from_utf8(t).ok()?.trim();
        let h = t.get(..64)?;
        h.bytes().all(|b| b.is_ascii_hexdigit()).then(|| h.to_ascii_lowercase())
    };
    if let Ok(t) = fs::read_all(&format!("{}/{}.sha256", at(stick, dir), name)) {
        return first(&t);
    }
    let t = fs::read_all(&format!("{}/{}", at(stick, dir), SUMS)).ok()?;
    let t = core::str::from_utf8(&t).ok()?;
    t.lines().find_map(|l| {
        let (h, n) = l.trim().split_once(char::is_whitespace)?;
        (n.trim().trim_start_matches('*') == name).then(|| first(h.as_bytes())).flatten()
    })
}

fn kronos_run(sticks: &[&str], to: &str, rows: &mut Vec<String>) -> Result<(), String> {
    if !fs::own_disk_writable() || fs::kind(&at(to, "cyber.rw")).is_err() {
        return Err(format!("{} nu e o partitie a discului propriu cu cyber.rw", to));
    }
    let k = |p: &str| format!("{} kronos: {}", P, p);
    // (stick, relative path, size, SHA-256)
    let mut todo: Vec<(String, String, u64, [u8; 32])> = Vec::new();
    let (mut same, mut kept, mut found) = (0usize, Vec::new(), 0usize);
    let space = fs::space(to).ok().flatten();
    let mut need = space.map_or(KRONOS_SPARE, |(total, _)| KRONOS_SPARE.min(total / 8));
    // Every file is found, summed and checked against what the stick declares before the first one is written.
    for d in KRONOS_DIRS {
        let Some(stick) = sticks.iter().find(|s| fs::kind(&at(s, d)) == Ok(Kind::Dir)) else {
            rows.push(k(&format!("{}/ nu e pe stick; sarit", d)));
            continue;
        };
        found += 1;
        let mut files = Vec::new();
        walk(stick, d, 1, &mut files)?;
        for rel in files {
            let from = at(stick, &rel);
            let size = fs::size(&from).map_err(|e| err(&from, e))?;
            let sum = pass(&from, None)?;
            let _ = super::auto::push_safety_clock(120_000);
            if let Some(want) = declared(stick, &rel)
                && want != hex(&sum)
            {
                return Err(format!("{}: suma SHA-256 nu e cea scrisa pe stick langa el; nimic scris", from));
            }
            let dest = at(to, &rel);
            if fs::kind(&dest) == Ok(Kind::File) {
                if fs::size(&dest) == Ok(size) && pass(&dest, None)? == sum {
                    same += 1;
                } else {
                    kept.push(rel);
                }
                continue;
            }
            need += size;
            todo.push((String::from(*stick), rel, size, sum));
        }
    }
    if found == 0 {
        return Err(format!("niciunul din {} nu e pe stick; nimic scris", KRONOS_DIRS.join("/, ")));
    }
    let free = space.map(|(_, f)| f).unwrap_or(0);
    if free < need {
        return Err(format!("e nevoie de {} MiB liberi pe disc, sunt {}; nimic scris", need >> 20, free >> 20));
    }
    // A package's `SHA256SUMS` comes after its files, so a half copy is never taken for a whole package.
    todo.sort_by_key(|t| t.1.ends_with(SUMS));
    let mut bytes = 0u64;
    for (stick, rel, size, sum) in &todo {
        let dest = at(to, rel);
        match copy_new(&at(stick, rel), &dest) {
            Ok(got) if got == *sum => {}
            Ok(_) => {
                let _ = fs::remove(&format!("{}.nou", dest));
                return Err(format!("{}: s-a schimbat pe stick in timpul copierii; oprit (ce e copiat ramane bun)", at(stick, rel)));
            }
            Err(e) => {
                let _ = fs::remove(&format!("{}.nou", dest));
                return Err(e);
            }
        }
        into_place(&dest)?;
        bytes += size;
        let _ = super::auto::push_safety_clock(120_000);
        rows.push(k(&format!("{}: copiat si recitit, suma SHA-256 buna ({} octeti)", rel, size)));
    }
    if !kept.is_empty() {
        rows.push(k(&format!("ATENTIE: {} fisiere sunt altfel pe disc decat pe stick si au ramas cum erau pe disc: {}", kept.len(), names(&kept))));
    }
    rows.push(k(&format!(
        "GATA: {} fisiere copiate ({} MiB), {} deja pe disc; OS-ul pornit fara stick are modelul de conversatie, textele notelor si pachetele",
        todo.len(),
        bytes >> 20,
        same
    )));
    Ok(())
}

/// The settings (`config/`) the disk does not have yet, never a secret.
fn settings() -> Vec<String> {
    fs::list(&at(FROM, "config"))
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, k)| *k == Kind::File && !crate::proc::rights::is_secret_name(&n.to_ascii_lowercase()))
        .map(|(n, _)| format!("config/{}", n))
        .filter(|f| fs::kind(&at(TO, f)).is_err())
        .collect()
}

/// P6-555: whether this file of `hub/` goes on the disk: a permission, a key, a setting, a switch or a journal of numbers.
/// Never `permite-disc` (one use, for this stick) nor the state of a cycle or list in progress.
fn hub_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let n = n.as_str();
    !n.starts_with(super::agentplaca::DISK_KEY)
        && (n.starts_with("permite-") || n.ends_with(".cheie") || n.ends_with(".conf") || SWITCHES.contains(&n) || JOURNALS.contains(&n))
}

fn is_journal(rel: &str) -> bool {
    rel.strip_prefix("hub/").is_some_and(|n| JOURNALS.iter().any(|j| j.eq_ignore_ascii_case(n)))
}

/// The files of `dir/hub` that [`hub_file`] takes, as `hub/<name>`.
fn hub_files(dir: &str) -> Vec<String> {
    let list = fs::list(&at(dir, "hub")).unwrap_or_default();
    list.into_iter().filter(|(n, k)| *k == Kind::File && hub_file(n)).map(|(n, _)| format!("hub/{}", n)).collect()
}

/// P6-555: the token and the files of `hub/` the stick has for the disk.
fn keys() -> Vec<String> {
    let token = (fs::kind(&at(FROM, TOKEN)) == Ok(Kind::File)).then(|| String::from(TOKEN));
    token.into_iter().chain(hub_files(FROM)).collect()
}

/// The lines of the disk's journal, then those only the stick's has.
fn joined(disk: &str, stick: &str) -> String {
    let mut out = String::new();
    let more = stick.lines().filter(|l| !disk.lines().any(|d| d.trim_end() == l.trim_end()));
    for l in disk.lines().chain(more).filter(|l| !l.trim().is_empty()) {
        out.push_str(l.trim_end());
        out.push('\n');
    }
    out
}

/// The journal `rel` of both places -> `<disk>.nou`, read back and compared.
fn join_new(rel: &str) -> Result<(), String> {
    let to = at(TO, rel);
    let read = |p: &str| fs::read_all(p).map(|b| String::from(String::from_utf8_lossy(&b))).map_err(|e| err(p, e));
    let stick = read(&at(FROM, rel))?;
    // A journal of the disk that cannot be read is not taken as empty: a used number would count as new.
    let disk = if fs::kind(&to).is_ok() { read(&to)? } else { String::new() };
    let text = joined(&disk, &stick);
    let new = format!("{}.nou", to);
    fs::create_dirs(&at(TO, "hub")).map_err(|e| err("hub", e))?;
    crate::revenire::write_file(&new, text.as_bytes())?;
    if fs::read_all(&new).map_err(|e| err(&new, e))? != text.as_bytes() {
        return Err(format!("{}: ce am citit inapoi nu e ce am scris", new));
    }
    Ok(())
}

/// The names of the keys, for the rows (never what is in them).
fn names(files: &[String]) -> String {
    files.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", ")
}

/// What of the stick's root is not copied (names only).
fn left_behind() -> Vec<String> {
    let ours = ["EFI", "boot", "VERSIUNE", "ACTUALIZARE.toml", "config", "cyber.rw", "raport"];
    fs::list(FROM)
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, _)| !ours.iter().any(|o| o.eq_ignore_ascii_case(n)) && fs::kind(&at(TO, n)).is_err())
        .map(|(n, k)| if k == Kind::Dir { format!("{}/", n) } else { n })
        .collect()
}

fn run(write: bool, rows: &mut Vec<String>) -> Result<(), String> {
    if fs::started_from_own_disk() {
        return Err(String::from("OS-ul e deja pornit de pe discul propriu; versiunile noi vin cu `actualizeaza`"));
    }
    if !fs::own_disk_writable() || fs::kind(&at(TO, "cyber.rw")).is_err() {
        return Err(String::from("/disk nu e o partitie a discului propriu cu cyber.rw"));
    }
    for f in FILES {
        if fs::kind(&source(f)) != Ok(Kind::File) {
            return Err(format!("{} lipseste", source(f)));
        }
    }
    if fs::kind(&at(FROM, "boot/incercare.txt")).is_ok() {
        return Err(String::from("versiunea de pe stick e in incercare; intai trebuie confirmata"));
    }
    if let Some((run, now)) = crate::versiune::restart_needed() {
        return Err(format!("merge {}, dar pe stick e {}: intai o repornire", run, now));
    }
    let Some(version) = crate::versiune::running() else {
        return Err(String::from("versiunea pornita nu se cunoaste"));
    };
    let there = fs::read_all(&at(TO, "VERSIUNE")).ok().map(|b| String::from(String::from_utf8_lossy(&b).lines().next().unwrap_or("?").trim()));
    if there.is_none() && FILES.iter().any(|f| fs::kind(&at(TO, f)).is_ok()) {
        return Err(String::from("pe disc sunt fisiere de pornire care nu sunt ale OS-ului nostru (fara VERSIUNE); nu scriu peste ele"));
    }
    let mut files: Vec<&str> = Vec::from(FILES);
    if fs::kind(&at(FROM, OPTIONAL)).is_ok() {
        files.insert(1, OPTIONAL);
    }
    let mut total = 0;
    for f in &files {
        total += fs::size(&source(f)).map_err(|e| err(f, e))?;
    }
    let need = total * COPIES + SPARE;
    let free = fs::space(TO).ok().flatten().map(|(_, f)| f).unwrap_or(0);
    let settings = settings();
    let keys = keys();
    rows.push(format!(
        "{}: {} de pe stick pe discul propriu ({}): {} fisiere, {} MiB; liberi {} MiB; pe disc acum: {}",
        P,
        version,
        TO,
        files.len() + settings.len(),
        total >> 20,
        free >> 20,
        there.as_deref().unwrap_or("niciun OS")
    ));
    rows.push(format!("{}: datele de pe disc nu se ating: nicio partitie schimbata, niciun fisier al altcuiva sters", P));
    if free < need {
        return Err(format!("e nevoie de {} MiB liberi (versiunea, copia de intoarcere, una noua)", need >> 20));
    }
    let key = format!("{}/hub/{}", FROM, super::agentplaca::DISK_KEY);
    if keys.iter().any(|k| k == TOKEN) {
        rows.push(format!("{}: cheile care merg si pe disc: {}", P, names(&keys)));
    } else {
        rows.push(format!("{}: ATENTIE: {} nu e pe stick: pornit de pe disc fara stick, OS-ul nu aude hub-ul; merg si pe disc: {}", P, TOKEN, names(&keys)));
    }
    // Nothing is taken away from the disk here: a permission withdrawn from the stick is only said.
    let only_disk: Vec<String> = hub_files(TO).into_iter().filter(|f| fs::kind(&at(FROM, f)).is_err()).collect();
    if !only_disk.is_empty() {
        rows.push(format!("{}: ATENTIE: raman pe disc, desi pe stick nu mai sunt: {}", P, names(&only_disk)));
    }
    if !write {
        rows.push(format!("{}: nimic scris; pentru instalare: `{} scrie`, cu fisierul {} pe stick", P, P, key));
        return Ok(());
    }
    if fs::kind(&key) != Ok(Kind::File) {
        return Err(format!("scrie pe disc: fara fisierul {} nu ruleaza; nimic scris", key));
    }
    // 1. Every file whole next to its place; nothing that starts has changed yet.
    let all: Vec<String> = files.iter().map(|f| String::from(*f)).chain(settings.iter().cloned()).chain(keys.iter().cloned()).collect();
    for f in &all {
        let copied = if is_journal(f) { join_new(f) } else { copy_new(&source(f), &at(TO, f)).map(|_| ()) };
        if let Err(e) = copied {
            for f in &all {
                let _ = fs::remove(&format!("{}.nou", at(TO, f)));
            }
            return Err(format!("{}; pe disc nu s-a schimbat nimic", e));
        }
        let _ = super::auto::push_safety_clock(120_000);
    }
    rows.push(format!("{}: {} fisiere copiate si recitite, aceleasi sume SHA-256", P, all.len()));
    // 2. Into place, the starter last. The marks of an older OS there go away: its kept version is not ours.
    let place = || -> Result<(), String> {
        if fs::kind(&at(TO, STARTER)).is_ok() {
            fs::remove(&at(TO, STARTER)).map_err(|e| err(STARTER, e))?;
            fs::flush(TO).map_err(|e| err(TO, e))?;
        }
        for f in ["boot/incercare.txt", "boot/vechi/kernel", "boot/vechi/initrd.tar", "boot/vechi/VERSIUNE", "boot/vechi/limine.efi", "boot/vechi/limine.conf", crate::revenire::STARTS] {
            let _ = fs::remove(&at(TO, f));
        }
        for f in all.iter().filter(|f| *f != STARTER) {
            into_place(&at(TO, f))?;
        }
        // The stick may be on "Windows next" (`porneste garda`): the disk's own copy starts the OS.
        crate::pornire::choose(TO, crate::pornire::Choice::OsUnguarded)?;
        into_place(&at(TO, STARTER))?;
        fs::flush(TO).map_err(|e| err(TO, e))
    };
    place().map_err(|e| format!("{}; instalarea nu e intreaga: discul nu porneste, porneste de pe stick si ruleaz-o din nou", e))?;
    rows.push(format!("{}: pe disc: {}", P, crate::pornire::status(TO).trim_start_matches("porneste: ")));
    let left = left_behind();
    if !left.is_empty() {
        rows.push(format!("{}: raman doar pe stick: {}", P, left.join(", ")));
        if left.iter().any(|n| n.eq_ignore_ascii_case("firmware/")) {
            rows.push(format!("{}: firmware-ul placii merge pe disc cu `{} firmware`", P, P));
        }
    }
    let stamp = crate::drivers::rtc::now()
        .map(|t| format!("{:04}{:02}{:02}-{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("fara-ceas"));
    if !keys.is_empty() {
        rows.push(format!("{}: cheile sunt acum si pe disc: scoaterea stick-ului nu mai opreste ce permit ele", P));
    }
    rows.push(format!("{}: {}", P, super::agentplaca::use_up_disk_key(&at(FROM, "hub"), &stamp).trim()));
    rows.push(format!("{}: GATA: {} e pe discul propriu; calculatorul porneste de pe el cand BIOS-ul il alege (stick-ul ramane de salvare)", P, version));
    Ok(())
}

/// P6-565: stand-ins for the board's files (NOT NVIDIA files): the size and the sum decide, as for the real ones.
#[cfg(feature = "test-instaleaza")]
fn stand_ins() -> Vec<(Pin, Vec<u8>)> {
    [("nvidia/ga102/gsp/unu.bin", 700_000usize), ("nvidia/ga102/gsp/doi.bin", 3_000_001)]
        .into_iter()
        .map(|(path, n)| {
            let b: Vec<u8> = (0..n).map(|i| (i * 31 + i / 257) as u8).collect();
            let mut h = Sha256::new();
            h.update(&b);
            let mut d = [0u8; 32];
            h.finish_into(&mut d);
            ((path, n as u64, d), b)
        })
        .collect()
}

#[cfg(feature = "test-instaleaza")]
fn firmware_self_test() {
    let has = |rows: &[String], t: &str| rows.iter().any(|r| r.contains(t));
    let files = stand_ins();
    let pins: Vec<Pin> = files.iter().map(|(p, _)| *p).collect();
    let on = |dir: &str, i: usize| format!("{}/firmware/{}", dir, pins[i].0);
    let put = |p: &str, t: &[u8]| crate::revenire::write_file(p, t).expect("test: firmware: scriere");
    // The real pins against a stick without the files: refused, nothing on the disk.
    assert!(has(&command(&["firmware"]), "nu e pe stick; nimic scris") && fs::kind("/disk/firmware").is_err(), "test: firmware: lipsa");
    fs::create_dirs("/usb/firmware/nvidia/ga102/gsp").expect("test: firmware: dosar");
    put(&on("/usb", 0), &files[0].1);
    let mut wrong = files[1].1.clone();
    wrong[2_999_999] ^= 1;
    put(&on("/usb", 1), &wrong);
    let r = firmware(&pins);
    assert!(has(&r, "nu e fisierul oficial") && fs::kind("/disk/firmware").is_err(), "test: firmware: un bit schimbat: {:?}", r);
    put(&on("/usb", 1), &files[1].1);
    put("/usb/firmware/LICENCE.nvidia", b"licenta de proba\n");
    // A copy cut on the disk earlier: another content under the right name.
    fs::create_dirs("/disk/firmware/nvidia/ga102/gsp").expect("test: firmware: dosar");
    put(&on("/disk", 0), b"taiat");
    let r = firmware(&pins);
    assert!(has(&r, "GATA") && !has(&r, "deja") && !has(&r, "ATENTIE"), "test: firmware: {:?}", r);
    let r = firmware(&pins);
    assert!(r.iter().filter(|x| x.contains("deja pe disc")).count() == 2 && has(&r, "GATA"), "test: firmware a doua oara: {:?}", r);
    for (i, (_, b)) in files.iter().enumerate() {
        assert!(fs::read_all(&on("/disk", i)).unwrap() == *b, "test: firmware: {} pe disc", i);
    }
    assert!(fs::kind("/disk/firmware/LICENCE.nvidia").is_ok(), "test: firmware: licenta");
    crate::info!("test: instalare: firmware-ul (fisiere de proba): lipsa si un bit schimbat refuzate, copia taiata refacuta, a doua oara nimic de facut OK");
}

/// P6-571: Kronos's files (stand-ins) from the stick on the disk.
#[cfg(feature = "test-instaleaza")]
fn kronos_self_test() {
    let has = |rows: &[String], t: &str| rows.iter().any(|r| r.contains(t));
    let put = |p: &str, t: &[u8]| crate::revenire::write_file(p, t).expect("test: kronos: scriere");
    let sum = |t: &[u8]| {
        let mut h = Sha256::new();
        h.update(t);
        let mut d = [0u8; 32];
        h.finish_into(&mut d);
        hex(&d)
    };
    let model: Vec<u8> = (0..2_500_000usize).map(|i| (i * 7 + i / 991) as u8).collect();
    let (a, b) = (b"fereastra de proba\n".as_slice(), b"{\"reteta\": 1}\n".as_slice());
    for d in ["/usb/kronos", "/usb/antrenare/validare/1", "/usb/antrenare/pachete/P1", "/usb/antrenare/pachet"] {
        fs::create_dirs(d).expect("test: kronos: dosar");
    }
    let r = kronos();
    assert!(has(&r, "kronos/ nu e pe stick") || has(&r, "GATA"), "test: kronos: {:?}", r);
    put("/usb/kronos/kronos_513_q8_0.kgr", &model);
    put("/usb/kronos/kronos_513_q8_0.kgr.sha256", format!("{}  kronos_513_q8_0.kgr\n", "0".repeat(64)).as_bytes());
    put("/usb/antrenare/validare/1/validare_curata.txt", "Bună ziua, România.\n".as_bytes());
    put("/usb/antrenare/pachete/P1/ferestre.bin", a);
    put("/usb/antrenare/pachete/P1/reteta.json", b);
    put("/usb/antrenare/pachete/P1/SHA256SUMS", format!("{}  ferestre.bin\n{} *reteta.json\n", sum(a), sum(b)).as_bytes());
    put("/usb/antrenare/pachet/start.kgr", b"pachetul in lucru");
    // A wrong sum next to the model: refused before anything is written.
    let r = kronos();
    assert!(has(&r, "nu e cea scrisa pe stick") && fs::kind("/disk/kronos").is_err() && fs::kind("/disk/antrenare/pachete").is_err(), "test: kronos: suma gresita: {:?}", r);
    put("/usb/kronos/kronos_513_q8_0.kgr.sha256", format!("{}  kronos_513_q8_0.kgr\n", sum(&model)).as_bytes());
    // A copy cut earlier (a `.nou` left) and a disk file the stick has otherwise (kept).
    fs::create_dirs("/disk/kronos").expect("test: kronos: dosar");
    put("/disk/kronos/kronos_513_q8_0.kgr.nou", b"taiat");
    fs::create_dirs("/disk/antrenare/validare/1").expect("test: kronos: dosar");
    put("/disk/antrenare/validare/1/validare_curata.txt", b"textul de pe disc");
    let r = kronos();
    for l in &r {
        crate::info!("{}", l);
    }
    assert!(has(&r, "GATA: 5 fisiere copiate") && has(&r, "ATENTIE: 1 fisiere") && has(&r, "antrenare/validare/1/validare_curata.txt"), "test: kronos: {:?}", r);
    assert!(fs::read_all("/disk/kronos/kronos_513_q8_0.kgr").unwrap() == model && fs::kind("/disk/kronos/kronos_513_q8_0.kgr.nou").is_err(), "test: kronos: modelul");
    assert!(fs::read_all("/disk/antrenare/pachete/P1/reteta.json").unwrap() == b && fs::kind("/disk/antrenare/pachete/P1/SHA256SUMS").is_ok(), "test: kronos: pachetul");
    assert!(fs::read_all("/disk/antrenare/validare/1/validare_curata.txt").unwrap() == b"textul de pe disc", "test: kronos: fisierul de pe disc a fost scris peste");
    assert!(fs::kind("/disk/antrenare/pachet/start.kgr").is_err(), "test: kronos: antrenare/pachet nu se copiaza");
    let r = kronos();
    assert!(has(&r, "GATA: 0 fisiere copiate (0 MiB), 5 deja pe disc"), "test: kronos a doua oara: {:?}", r);
    // The disk's own copy as the stick has it, for the start from the disk.
    put("/disk/antrenare/validare/1/validare_curata.txt", "Bună ziua, România.\n".as_bytes());
    crate::info!("test: instalare: Kronos (fisiere de proba): suma gresita refuzata, copia taiata refacuta, fisierul altfel de pe disc neatins, a doua oara nimic de facut OK");
}

/// Scenario `instaleaza-os`: from the stick the installation, then (tools/after-instaleaza-os.sh) the same kernel started
/// from the disk it wrote.
#[cfg(feature = "test-instaleaza")]
pub fn self_test() {
    let has = |rows: &[String], t: &str| rows.iter().any(|r| r.contains(t));
    let data = || fs::read_all("/disk/antrenare/date.txt").unwrap_or_default();
    if fs::started_from_own_disk() {
        assert!(crate::versiune::running().as_deref() == Some("os-551 proba"), "test: instalare: versiunea {:?}", crate::versiune::running());
        assert!(data() == b"datele lui Kronos\n", "test: instalare: datele");
        assert!(fs::read_all("/usb/config/settings.toml").is_ok(), "test: instalare: setarile");
        // P6-555: without the stick the keys are there, and as hidden from programs as on the stick.
        assert!(fs::read_all("/usb/github.token").is_ok_and(|t| t.starts_with(b"token de proba")), "test: instalare: tokenul");
        assert!(fs::kind("/usb/hub/permite-test-placa").is_ok() && fs::kind("/usb/hub/permite-disc").is_err(), "test: instalare: permisiunile");
        for p in ["/usb/github.token", "/disk/github.token", "/usb/hub/live.cheie", "/disk/hub/live.cheie", "/disk/github.token.nou", "/disk/hub/live.cheie.nou"] {
            assert!(crate::proc::rights::is_secret(p), "test: instalare: {} se vede", p);
        }
        // P6-565: the board's files where the driver looks for them, without the stick; nothing to copy without a stick.
        for ((path, size, sha), _) in stand_ins() {
            let p = format!("/usb/firmware/{}", path);
            assert!(fs::size(&p) == Ok(size) && pass(&p, None) == Ok(sha), "test: instalare: {}", p);
        }
        let r = firmware(&stand_ins().iter().map(|(p, _)| *p).collect::<Vec<Pin>>());
        assert!(has(&r, "deja pe disc") && has(&r, "GATA"), "test: instalare: firmware de pe disc: {:?}", r);
        // P6-571: Kronos's model, texts and package where `kronos` / `--note-kronos` / `copiaza-pachet` look for them.
        for p in ["/usb/kronos/kronos_513_q8_0.kgr", "/usb/antrenare/validare/1/validare_curata.txt", "/usb/antrenare/pachete/P1/SHA256SUMS"] {
            assert!(fs::kind(p) == Ok(Kind::File), "test: instalare: {} lipseste de pe disc", p);
        }
        let r = command(&["scrie"]);
        assert!(has(&r, "REFUZAT: OS-ul e deja pornit de pe discul propriu"), "test: instalare: {:?}", r);
        crate::info!("test: instalare: pornit de pe discul instalat, cu versiunea, setarile, cheile si datele la loc OK");
        return;
    }
    let key = "/usb/hub/permite-disc";
    let show = command(&[]);
    assert!(has(&show, "niciun OS") && has(&show, "nimic scris"), "test: instalare: {:?}", show);
    let no_key = command(&["scrie"]);
    assert!(has(&no_key, "REFUZAT: scrie pe disc: fara fisierul") && ["boot", "hub", TOKEN].iter().all(|f| fs::kind(&at(TO, f)).is_err()), "test: instalare fara cheie: {:?}", no_key);
    let _ = fs::create("/usb/hub", Kind::Dir);
    let put = |p: &str, t: &[u8]| crate::revenire::write_file(p, t).expect("test: instalare: scriere");
    put(key, b"da\n");
    // P6-555: what the stick's `hub/` holds: permissions, keys, journals; and what must not go on the disk.
    let key_bytes = b"cheie-de-proba-canalul-viu-0123456789-abcdef";
    put("/usb/hub/live.cheie", key_bytes);
    put("/usb/hub/agent-placa.txt", b"40 gata\n41 gata\n");
    for f in ["permite-test-placa", "coada-pornita", "ciclu.txt", "coada-lista-stare.txt", "permite-disc-folosit-20261208"] {
        put(&format!("/usb/hub/{}", f), b"da\n");
    }
    // Somebody else's starter is never written over.
    fs::create_dirs("/disk/EFI/BOOT").expect("test: dosar");
    put("/disk/EFI/BOOT/BOOTX64.EFI", b"al altcuiva");
    let other = command(&["scrie"]);
    assert!(has(&other, "nu sunt ale OS-ului nostru") && fs::read_all("/disk/EFI/BOOT/BOOTX64.EFI").unwrap() == b"al altcuiva", "test: instalare: {:?}", other);
    let _ = fs::remove("/disk/EFI/BOOT/BOOTX64.EFI");
    crate::info!("test: instalare: fara cheie / alt sistem pe disc: refuzat, nimic scris");
    // The stick is on "Windows next"; a cut installation left a piece.
    crate::pornire::choose("/usb", crate::pornire::Choice::Windows).expect("test: porneste windows");
    put("/disk/boot-rest.txt", b"x");
    for round in 1..=2 {
        if round == 2 {
            // As a cut between two files of the first installation leaves it.
            for f in [STARTER, "boot/kernel"] {
                fs::remove(&at(TO, f)).expect("test: instalare taiata");
            }
            // The OS of the disk took a number meanwhile; the stick got another one and a new token.
            put("/disk/hub/agent-placa.txt", b"40 gata\n41 gata\n43 gata\n");
            put("/usb/hub/agent-placa.txt", b"40 gata\n41 gata\n42 gata\n");
            put("/disk/github.token", b"token vechi");
            put("/disk/hub/permite-rotire", b"da\n");
        }
        put(key, b"da\n");
        let r = command(&["scrie"]);
        for l in &r {
            crate::info!("{}", l);
        }
        assert!(has(&r, "GATA: os-551 proba") && has(&r, "implicit \"Cyber Universe OS\"") && has(&r, "cheile care merg si pe disc: github.token, hub/"), "test: instalare {}: {:?}", round, r);
        assert!(fs::kind(key).is_err(), "test: instalare: cheia nu s-a consumat");
        assert!(data() == b"datele lui Kronos\n" && fs::read_all("/disk/boot-rest.txt").unwrap() == b"x", "test: instalare: datele");
        assert!(fs::read_all("/disk/boot/kernel").unwrap() == fs::read_all("/usb/boot/kernel").unwrap(), "test: instalare: nucleul");
        assert!(fs::read_all("/disk/EFI/cyber/limine.efi").unwrap() == fs::read_all("/usb/EFI/BOOT/BOOTX64.EFI").unwrap(), "test: instalare: Limine");
        assert!(fs::read_all("/disk/EFI/BOOT/BOOTX64.EFI").unwrap() == fs::read_all(OUR_STARTER).unwrap(), "test: instalare: pornitorul");
        assert!(fs::read_all("/disk/github.token").unwrap() == fs::read_all("/usb/github.token").unwrap(), "test: instalare: tokenul");
        assert!(fs::read_all("/disk/hub/live.cheie").unwrap() == key_bytes && !has(&r, "cheie-de-proba"), "test: instalare: live.cheie");
        let journal = fs::read_all("/disk/hub/agent-placa.txt").unwrap();
        let want: &[u8] = if round == 1 { b"40 gata\n41 gata\n" } else { b"40 gata\n41 gata\n43 gata\n42 gata\n" };
        assert!(journal == want, "test: instalare: jurnalul {:?}", String::from_utf8_lossy(&journal));
        assert!(has(&r, "desi pe stick nu mai sunt: hub/permite-rotire") == (round == 2) && fs::kind("/disk/hub/permite-rotire").is_ok() == (round == 2), "test: instalare: {:?}", r);
        for f in ["permite-test-placa", "coada-pornita"] {
            assert!(fs::kind(&format!("/disk/hub/{}", f)).is_ok(), "test: instalare: {} lipseste", f);
        }
        for (n, _) in fs::list("/disk/hub").unwrap() {
            assert!(hub_file(&n), "test: instalare: {} nu avea ce cauta pe disc", n);
        }
    }
    firmware_self_test();
    kronos_self_test();
    crate::info!("test: instalare: de doua ori la rand (si dupa una taiata), cheile si pe disc, cheia de unica folosinta, datele neatinse OK");
}
