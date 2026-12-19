//! Self-update with automatic return to the old version (task P6-50, command C-68 F3).
//!
//! `/bin/actualizeaza` keeps a copy of the running version in `boot/vechi/` (kernel, initrd.tar, VERSIUNE) and, after
//! putting the new files in place, writes `boot/incercare.txt` = "de-incercat" + the new version's name. At boot, after
//! the stick is mounted, `at_boot` reads that marker:
//! - "de-incercat": the first boot of the new version. The marker becomes "in-incercare"; a system thread confirms the
//!   version (removes the marker) once the system reached the desktop / shell and ran 60 s; if that does not happen in
//!   5 minutes it restarts the machine;
//! - "in-incercare": the previous boot of the new version never confirmed it (it crashed, hung or was cut off). The old
//!   files from `boot/vechi/` go back in place, the story is kept in `boot/revenit.txt`, and the machine restarts into
//!   the old version.
//! With `/usb/actualizare-automata` on the stick, `auto_update` runs `actualizeaza` at boot and restarts into the new
//! version when there is one.
//! P6-TUF-25 step 2 (decision of 5 Dec 11:49): `background_check` looks for a new release a few minutes after boot and
//! then once a day (`/bin/actualizeaza --automat`: a signed security fix is installed by itself, the rest only announced),
//! never while the board is busy (`update_refused`: the rules of `swap_refused` plus a long job running). An installed
//! fix waits for the next restart Adrian chooses (the desktop shows the restart notice); nothing restarts by itself.
//! Every confirmation and every return leaves a report in `raport/actualizare-<date>.txt` on the stick; with a GitHub
//! token on the stick (`github.token`, fine-grained, only "Contents" of the hub) it is also sent to the hub
//! (`Adriancu91/Cyber-hub`, `rezultate/os-actualizari/`) with `/bin/gh-trimite`.
//! Limit on the stick: a new kernel that fails before it mounts the stick cannot return by itself (it never reads the
//! marker); the old files are still in `boot/vechi/` for a manual return.
//! P6-553 (C-203 point 4): the own disk has no such limit. Its first program (`pornitor/`) starts the kernel of `boot/vechi/`
//! when the new one never got here; that kernel finds the marker, puts its own files back and restarts. A third state,
//! "se-pune" (written by `actualizeaza` before it touches the first file), covers an update cut half-way: also a return.
//! Idea: A/B updates with a trial boot and confirmation (as in phones and embedded systems); our own code.

use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The files that are kept and put back: (place on the stick, its copy in boot/vechi/).
const KEPT: [(&str, &str); 3] =
    [("boot/kernel", "boot/vechi/kernel"), ("boot/initrd.tar", "boot/vechi/initrd.tar"), ("VERSIUNE", "boot/vechi/VERSIUNE")];
const MARKER: &str = "boot/incercare.txt";
const STORY: &str = "boot/revenit.txt";
/// P6-550: the version that failed its trial; `/bin/actualizeaza` takes it again only when asked for by name.
const FAILED: &str = "boot/picata.txt";
/// P6-553: the starter's record of its tries (pornitor/src/lib.rs). It goes away as soon as the kernel reads the disk.
pub const STARTS: &str = "boot/pornitor.txt";
/// P6-553: files of the loader an update cut half-way may have left only under their `.vechi` name.
const LOADER: [&str; 4] = ["EFI/cyber/limine.efi", "EFI/BOOT/BOOTX64.EFI", "boot/limine/limine.conf", "boot/limine/limine-uefi-cd.bin"];
const CONFIRM_AFTER_MS: u64 = 60_000;
const TRIAL_LIMIT_MS: u64 = 5 * 60_000;

/// What `at_boot` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No marker: a normal boot.
    Normal,
    /// First boot of a new version: on trial until confirmed.
    Trial,
    /// The new version did not confirm: the old files are back (the machine must restart into them).
    Returned,
    /// The marker said to return but there is nothing to return to (or a file failed): marker removed.
    Failed(String),
}

static READY: AtomicBool = AtomicBool::new(false);
static TRIAL_DIR: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);
/// Test builds: shorter confirmation delay.
static CONFIRM_MS: AtomicU64 = AtomicU64::new(CONFIRM_AFTER_MS);

fn path(dir: &str, rel: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), rel)
}

pub(crate) fn write_file(p: &str, data: &[u8]) -> Result<(), String> {
    let _ = fs::remove(p);
    fs::create(p, Kind::File).map_err(|e| format!("{}: {}", p, e.message()))?;
    let mut at = 0;
    while at < data.len() {
        let n = fs::write(p, at as u64, &data[at..]).map_err(|e| format!("{}: {}", p, e.message()))?;
        if n == 0 {
            return Err(format!("{}: scriere incompleta", p));
        }
        at += n;
    }
    fs::flush(p).map_err(|e| format!("{}: {}", p, e.message()))
}

/// The marker's first line (the state) and second line (the version).
fn read_marker(dir: &str) -> Option<(String, String)> {
    let bytes = fs::read_all(&path(dir, MARKER)).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut lines = text.lines().map(str::trim);
    let state = String::from(lines.next().unwrap_or(""));
    let version = String::from(lines.next().unwrap_or("?"));
    Some((state, version))
}

/// P6-550: a version waits for its confirmation right now (its first boot).
pub fn confirming(dir: &str) -> bool {
    read_marker(dir).is_some_and(|(s, _)| s == "in-incercare")
}

/// P6-550: the story of an older return out of the way, before version `tag` is tried (again).
pub fn forget_return(dir: &str) {
    let _ = fs::remove(&path(dir, STORY));
}

/// P6-550: the last return was from version `tag` (a whole word: `os-76` is not `os-766`).
pub fn returned_from(dir: &str, tag: &str) -> bool {
    fs::read_all(&path(dir, STORY)).is_ok_and(|t| {
        String::from_utf8_lossy(&t).split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).any(|w| w == tag)
    })
}

/// P6-550: the end of the queue's `actualizare` row, once the machine runs from the stick at `dir`: `Ok` = release `tag`
/// is in place and confirmed, with what changed (its signed manifest); `Err` = why not.
pub fn updated(dir: &str, tag: &str) -> Result<String, String> {
    if read_marker(dir).is_some() {
        return Err(format!("{} e pe stick, dar n-a fost confirmata", tag));
    }
    let failed = fs::read_all(&path(dir, FAILED)).unwrap_or_default();
    if returned_from(dir, tag) || String::from_utf8_lossy(&failed).trim() == tag {
        return Err(format!("{} nu a pornit bine; merge versiunea veche", tag));
    }
    let text = String::from_utf8_lossy(&fs::read_all(&path(dir, "ACTUALIZARE.toml")).unwrap_or_default()).into_owned();
    let field = |k: &str| {
        text.lines().filter_map(|l| l.split_once('=')).find(|(n, _)| n.trim() == k).map(|(_, v)| String::from(v.trim().trim_matches('"')))
    };
    if field("versiune").map(|n| format!("os-{}", n)).as_deref() != Some(tag) {
        return Err(format!("pe stick nu e {}", tag));
    }
    let commit = |p: &str| {
        let v = fs::read_all(&path(dir, p)).unwrap_or_default();
        let line = String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim().replace("commit ", "");
        line.chars().take(8).collect::<String>()
    };
    let changes = field("schimbari").or_else(|| field("note")).filter(|t| !t.is_empty()).unwrap_or_else(|| String::from("fara lista de schimbari"));
    Ok(format!("{} merge (commit {}, inainte {}); schimbari: {}", tag, commit("VERSIUNE"), commit("boot/vechi/VERSIUNE"), changes))
}

/// Reads the marker on the stick mounted at `dir` and acts on it (see the module comment). Never restarts by itself.
pub fn at_boot(dir: &str) -> Outcome {
    act(dir, crate::boot::from_kept_copy())
}

/// `kept` = this kernel is the one of `boot/vechi/`.
fn act(dir: &str, kept: bool) -> Outcome {
    let marker = read_marker(dir);
    if kept {
        loader_back(dir);
    }
    let Some((state, version)) = marker else {
        if kept {
            crate::warn!("actualizare: merge copia din boot/vechi/: versiunea din boot/ nu are toate fisierele; `actualizeaza` o pune din nou");
        }
        return Outcome::Normal;
    };
    match state.as_str() {
        "de-incercat" if !kept => {
            if let Err(e) = write_file(&path(dir, MARKER), format!("in-incercare\n{}\n", version).as_bytes()) {
                crate::error!("actualizare: marcajul de incercare nu se poate scrie ({}); versiunea noua ramane fara revenire", e);
                return Outcome::Failed(e);
            }
            crate::info!(
                "actualizare: prima pornire a versiunii {}: o confirm dupa {} s de mers; altfel, la pornirea urmatoare, revin la cea veche",
                version,
                CONFIRM_MS.load(Ordering::Relaxed) / 1000
            );
            let _ = fs::remove(&path(dir, STARTS));
            *TRIAL_DIR.lock() = Some(String::from(dir));
            Outcome::Trial
        }
        "in-incercare" | "se-pune" | "de-incercat" => match put_back(dir) {
            Ok(()) => {
                let why = match state.as_str() {
                    "se-pune" => "nu a fost pusa intreaga (actualizarea s-a taiat la jumatate)",
                    "de-incercat" => "nu a pornit deloc (nu a ajuns sa citeasca discul)",
                    _ => "nu a ajuns la confirmare (oprire, blocare sau eroare la prima pornire)",
                };
                let note = format!(
                    "versiunea {} {};\ns-a revenit la versiunea veche din boot/vechi/ la pornirea din {}\n",
                    version,
                    why,
                    now_text()
                );
                let _ = write_file(&path(dir, STORY), note.as_bytes());
                // An update cut half-way says nothing about the version itself: it may be taken again.
                if state != "se-pune" {
                    let _ = write_file(&path(dir, FAILED), format!("{}\n", version).as_bytes());
                }
                report(dir, &format!("REVENIRE: {}", note));
                let _ = fs::remove(&path(dir, MARKER));
                let _ = fs::remove(&path(dir, STARTS));
                let _ = fs::flush(&path(dir, "boot"));
                crate::warn!("actualizare: versiunea {} nu s-a confirmat; am pus la loc versiunea veche (boot/vechi/), repornesc", version);
                Outcome::Returned
            }
            Err(e) => {
                crate::error!("actualizare: revenirea la versiunea veche a esuat: {}; raman pe versiunea {}", e, if kept { "din boot/vechi/" } else { version.as_str() });
                if kept {
                    return Outcome::Failed(e); // the marker stays: without it the next start would be the broken version
                }
                let _ = fs::remove(&path(dir, MARKER));
                Outcome::Failed(e)
            }
        },
        other => {
            crate::warn!("actualizare: {} are o stare necunoscuta ({}); il sterg", MARKER, other);
            let _ = fs::remove(&path(dir, MARKER));
            Outcome::Normal
        }
    }
}

/// P6-553: the loader's files an update cut half-way left under `<name>.vechi` get their names back.
fn loader_back(dir: &str) {
    for f in LOADER {
        let (dest, old) = (path(dir, f), format!("{}.vechi", path(dir, f)));
        if fs::kind(&dest).is_err() && fs::kind(&old).is_ok() {
            match fs::rename(&old, &dest) {
                Ok(()) => crate::warn!("actualizare: {} pus la loc din copia veche", f),
                Err(e) => crate::error!("actualizare: {}: {}", dest, e.message()),
            }
        }
    }
}

/// Free space left on the volume after the old files were copied next to the new ones (the reports, the marker).
const SPARE: u64 = 1 << 20;

/// P6-551: the name a file of the version that failed waits under while the old one takes its place.
fn failed_name(dest: &str) -> String {
    format!("{}.picat", dest)
}

/// P6-551 (found by the lab's bench, P6-TUF-117): without room for a third copy of kernel + initrd (~45 MB), the old files
/// are moved into place instead of copied (`boot/vechi/` is empty after it). Nothing is written but directory entries.
/// A move cut half-way goes on at the next boot: a kept file that is gone, with its `.picat` still there, was moved.
fn move_back(dir: &str) -> Result<(), String> {
    for (dest, kept) in KEPT {
        let (dest, kept) = (path(dir, dest), path(dir, kept));
        let aside = failed_name(&dest);
        if fs::kind(&kept).is_err() {
            if fs::kind(&aside).is_ok() && fs::kind(&dest).is_ok() {
                continue;
            }
            return Err(format!("{}: nu exista", kept));
        }
        if fs::kind(&dest).is_ok() {
            let _ = fs::remove(&aside); // of an older return; the file itself is still in its place
            fs::rename(&dest, &aside).map_err(|e| format!("{}: {}", aside, e.message()))?;
        }
        fs::rename(&kept, &dest).map_err(|e| format!("{}: {}", dest, e.message()))?;
        fs::flush(&dest).map_err(|e| format!("golirea discului: {}", e.message()))?;
    }
    for (dest, _) in KEPT {
        let _ = fs::remove(&failed_name(&path(dir, dest)));
    }
    fs::flush(&path(dir, "boot")).map_err(|e| format!("golirea discului: {}", e.message()))
}

/// The old files back in place: each written as `<name>.nou`, read back, then swapped in; without room for that (P6-551),
/// moved.
fn put_back(dir: &str) -> Result<(), String> {
    for (dest, _) in KEPT {
        let _ = fs::remove(&format!("{}.nou", path(dir, dest))); // a cut copy only takes room
    }
    if KEPT.iter().any(|(_, kept)| fs::kind(&path(dir, kept)).is_err()) && KEPT.iter().any(|(dest, _)| fs::kind(&failed_name(&path(dir, dest))).is_ok()) {
        crate::warn!("actualizare: o mutare inceputa la pornirea dinainte; o termin");
        return move_back(dir);
    }
    let mut olds: Vec<(String, Vec<u8>)> = Vec::new();
    for (dest, kept) in KEPT {
        let data = fs::read_all(&path(dir, kept)).map_err(|e| format!("{}: {}", kept, e.message()))?;
        if data.is_empty() {
            return Err(format!("{} e gol", kept));
        }
        olds.push((path(dir, dest), data));
    }
    let need = olds.iter().map(|(_, d)| d.len() as u64).sum::<u64>() + SPARE;
    if let Ok(Some((_, free))) = fs::space(&path(dir, "boot"))
        && free < need
    {
        crate::warn!("actualizare: {} MiB liberi, o copie cere {} MiB: mut fisierele vechi la loc", free >> 20, need >> 20);
        return move_back(dir);
    }
    for (dest, data) in &olds {
        let new = format!("{}.nou", dest);
        write_file(&new, data)?;
        if fs::read_all(&new).ok().as_deref() != Some(&data[..]) {
            return Err(format!("{}: ce am citit inapoi nu e ce am scris", new));
        }
    }
    for (dest, _) in &olds {
        let new = format!("{}.nou", dest);
        let _ = fs::remove(dest);
        fs::rename(&new, dest).map_err(|e| format!("{}: {}", dest, e.message()))?;
    }
    fs::flush(&path(dir, "boot")).map_err(|e| format!("golirea discului: {}", e.message()))
}

/// P6-75 (C-105): the old version from `boot/vechi/` back in place on purpose (the test cycle failed with the new one);
/// the story in `boot/revenit.txt` and a report, as for a return at boot. The caller restarts.
pub fn return_to_old(dir: &str, why: &str) -> Result<(), String> {
    put_back(dir)?;
    let _ = fs::remove(&path(dir, MARKER));
    let note = format!("{};\ns-a revenit la versiunea veche din boot/vechi/ ({})\n", why, now_text());
    let _ = write_file(&path(dir, STORY), note.as_bytes());
    report(dir, &format!("REVENIRE: {}", note));
    Ok(())
}

/// P6-TUF-08 (centre 09:35, variant A): why `porneste vechi` must not run now, if it must not. The command is red: it
/// changes the version under the board, so it is refused while the board may be busy with a test or a lab run
/// (`laborator-ocupat.txt` on the stick not saying LIBER, the automatic test list `auto/teste.txt`) and while a new
/// version is on trial (`boot/incercare.txt`: its own return must decide).
pub fn swap_refused(dir: &str) -> Option<String> {
    if let Ok(v) = fs::read_all(&path(dir, "laborator-ocupat.txt")) {
        let first = String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim().to_ascii_uppercase();
        if !first.starts_with("LIBER") {
            return Some(String::from("placa e ocupata (laborator-ocupat.txt pe stick nu spune LIBER)"));
        }
    }
    if fs::kind(&path(dir, "auto/teste.txt")).is_ok() {
        return Some(String::from("lista automata de teste (auto/teste.txt) e pe stick: un test al centrului e pornit"));
    }
    if let Some((state, version)) = read_marker(dir) {
        return Some(format!("versiunea {} e in incercare ({}); intai trebuie confirmata sau intoarsa", version, state));
    }
    None
}

/// P6-TUF-25 step 2: why the background update must not run now: the board busy (`swap_refused`) or a long job
/// (`lucrare`) running or waiting.
pub fn update_refused(dir: &str) -> Option<String> {
    swap_refused(dir).or_else(|| crate::shell::lucrare::running_job().map(|n| format!("lucrarea {} e in curs", n)))
}

/// P6-TUF-25 step 2: one background check: `/bin/actualizeaza --automat` unless the board is busy. Returns the exit
/// code (None = not run: busy or no network).
pub fn check_once(dir: &str) -> Option<i64> {
    if let Some(why) = update_refused(dir) {
        crate::info!("actualizare in fundal: sar peste ({})", why);
        return None;
    }
    if !crate::net::wait_ready(20_000) {
        crate::info!("actualizare in fundal: reteaua nu are adresa; sar peste");
        return None;
    }
    let id = crate::proc::spawn_path("/bin/actualizeaza", &["actualizeaza", "--automat"]).ok()?;
    let code = crate::proc::wait_child(id);
    if read_marker(dir).is_some_and(|(s, _)| s == "de-incercat") {
        let version = read_marker(dir).map(|(_, v)| v).unwrap_or_default();
        crate::info!("actualizare in fundal: reparatia de securitate {} e pusa; porneste la urmatoarea repornire", version);
        report(dir, &format!("INSTALAT SINGUR: reparatia de securitate {} ({}); porneste la urmatoarea repornire\n", version, now_text()));
    }
    Some(code)
}

/// P6-TUF-25 step 2: the system thread: first check 5 minutes after boot, then every 24 hours; after an error the
/// next try comes sooner (1 h, doubling up to 24 h).
#[cfg(not(feature = "qemu-test"))]
pub fn start_background_check() {
    crate::sched::spawn_system(|| {
        const DAY_MS: u64 = 24 * 3600 * 1000;
        let mut wait = 5 * 60 * 1000;
        let mut retry = 3600 * 1000;
        loop {
            crate::sched::sleep_ms(wait);
            wait = match check_once("/usb") {
                Some(1) => {
                    let w = retry;
                    retry = (retry * 2).min(DAY_MS);
                    w
                }
                _ => {
                    retry = 3600 * 1000;
                    DAY_MS
                }
            };
        }
    });
}

/// P6-TUF-08: swaps the running version (kernel, initrd, VERSIUNE) with the one kept in `boot/vechi/`, so the stick
/// always holds two and a second swap goes back. Each file is written as `.nou` next to its new place and read back
/// before anything is replaced; VERSIUNE goes last. Returns (the version now in place, the one now kept). The caller
/// checks `swap_refused` first and asks for the restart.
pub fn swap_with_old(dir: &str) -> Result<(String, String), String> {
    let first_line = |p: &str| {
        fs::read_all(&path(dir, p)).ok().and_then(|v| String::from_utf8_lossy(&v).lines().next().map(|l| String::from(l.trim())))
    };
    let (now, kept) = (first_line("VERSIUNE").unwrap_or_default(), first_line("boot/vechi/VERSIUNE").unwrap_or_default());
    if kept.is_empty() {
        return Err(String::from("nu exista o versiune de rezerva in boot/vechi/ (apare dupa prima actualizare)"));
    }
    for (dest, old) in KEPT {
        let (a, b) = (path(dir, dest), path(dir, old));
        let (cur, prev) = (fs::read_all(&a).map_err(|e| format!("{}: {}", dest, e.message()))?, fs::read_all(&b).map_err(|e| format!("{}: {}", old, e.message()))?);
        if cur.is_empty() || prev.is_empty() {
            return Err(format!("{} sau {} e gol", dest, old));
        }
        for (to, data) in [(&a, &prev), (&b, &cur)] {
            let new = format!("{}.nou", to);
            write_file(&new, data)?;
            if fs::read_all(&new).ok().as_deref() != Some(&data[..]) {
                return Err(format!("{}: ce am citit inapoi nu e ce am scris", new));
            }
        }
    }
    for (dest, old) in KEPT {
        for to in [path(dir, dest), path(dir, old)] {
            let new = format!("{}.nou", to);
            let _ = fs::remove(&to);
            fs::rename(&new, &to).map_err(|e| format!("{}: {}", to, e.message()))?;
        }
    }
    fs::flush(&path(dir, "boot")).map_err(|e| format!("golirea discului: {}", e.message()))?;
    let note = format!("porneste vechi: pe stick e acum {}, iar {} e pastrata in boot/vechi/ ({})\n", kept, now, now_text());
    let _ = write_file(&path(dir, STORY), note.as_bytes());
    report(dir, &format!("SCHIMB DE VERSIUNE: {}", note));
    crate::warn!("revenire: {}", note.trim());
    Ok((kept, now))
}

/// The system reached the desktop / shell (called by `main`): the trial thread may confirm the new version.
pub fn system_ready() {
    READY.store(true, Ordering::Release);
    if TRIAL_DIR.lock().is_some() {
        crate::sched::spawn_system(trial);
    }
}

fn trial() {
    let start = crate::time::uptime_ms().unwrap_or(0);
    loop {
        crate::sched::sleep_ms(500);
        let now = crate::time::uptime_ms().unwrap_or(0);
        if READY.load(Ordering::Acquire) && now >= CONFIRM_MS.load(Ordering::Relaxed) {
            break;
        }
        if now.saturating_sub(start) > TRIAL_LIMIT_MS {
            crate::error!("actualizare: versiunea noua nu s-a confirmat in 5 minute; repornesc (la pornire revin la cea veche)");
            crate::power::reboot(None);
        }
    }
    let Some(dir) = TRIAL_DIR.lock().take() else { return };
    let version = read_marker(&dir).map(|(_, v)| v).unwrap_or_default();
    match fs::remove(&path(&dir, MARKER)).and_then(|_| fs::flush(&path(&dir, "boot"))) {
        Ok(()) => {
            if fs::read_all(&path(&dir, FAILED)).is_ok_and(|t| String::from_utf8_lossy(&t).trim() == version) {
                let _ = fs::remove(&path(&dir, FAILED)); // P6-550: it failed before, now it runs
            }
            let secs = crate::time::uptime_ms().unwrap_or(0) / 1000;
            crate::info!("actualizare: versiunea {} confirmata (merge de {} s)", version, secs);
            report(&dir, &format!("CONFIRMAT: versiunea {} a pornit si a mers {} s fara probleme ({})\n", version, secs, now_text()));
        }
        Err(e) => crate::error!("actualizare: confirmarea nu s-a scris: {}", e.message()),
    }
}

/// With `/usb/actualizare-automata` on the stick: runs `/bin/actualizeaza` at boot; true = a new version is in place
/// (the caller restarts into it).
pub fn auto_update(dir: &str) -> bool {
    if fs::kind(&path(dir, "actualizare-automata")).is_err() {
        return false;
    }
    if read_marker(dir).is_some() {
        return false; // a version on trial is not replaced before it is confirmed
    }
    if !crate::net::wait_ready(20_000) {
        crate::warn!("actualizare automata: reteaua nu are adresa; sar peste");
        return false;
    }
    crate::info!("actualizare automata: caut o versiune noua ({}actualizare-automata)", path(dir, ""));
    let Ok(id) = crate::proc::spawn_path("/bin/actualizeaza", &["actualizeaza"]) else {
        crate::warn!("actualizare automata: /bin/actualizeaza nu porneste");
        return false;
    };
    let code = crate::proc::wait_child(id);
    let updated = code == 0 && read_marker(dir).is_some_and(|(s, _)| s == "de-incercat");
    crate::info!("actualizare automata: {}", if updated { "versiune noua pusa, repornesc" } else { "nimic nou" });
    updated
}

const HUB: &str = "Adriancu91/Cyber-hub";

/// The report on the stick, and in the hub when there is a token.
fn report(dir: &str, text: &str) {
    let stamp = crate::drivers::rtc::now()
        .map(|t| format!("{:04}{:02}{:02}-{:02}{:02}{:02}-{}", t.year, t.month, t.day, t.hour, t.minute, t.second, crate::time::uptime_ms().unwrap_or(0) % 1000))
        .unwrap_or_else(|| format!("pornire-{}", crate::time::uptime_ms().unwrap_or(0)));
    let _ = fs::create(&path(dir, "raport"), Kind::Dir);
    let file = path(dir, &format!("raport/actualizare-{}.txt", stamp));
    let body = format!("== Cyber Universe: actualizare ==\n{}", text);
    if let Err(e) = write_file(&file, body.as_bytes()) {
        crate::warn!("actualizare: raportul nu s-a scris: {}", e);
        return;
    }
    crate::info!("actualizare: raport {}", file);
    if fs::kind(&path(dir, "github.token")).is_err() {
        crate::info!("actualizare: fara github.token pe stick: raportul ramane doar pe stick");
        return;
    }
    if !crate::net::wait_ready(10_000) {
        crate::warn!("actualizare: reteaua nu are adresa: raportul ramane doar pe stick");
        return;
    }
    let dest = format!("rezultate/os-actualizari/actualizare-{}.txt", stamp);
    let msg = "cyber-universe: raport de actualizare (automat, din OS)";
    match crate::proc::spawn_path("/bin/gh-trimite", &["gh-trimite", &file, HUB, &dest, msg]) {
        Ok(id) => {
            let code = crate::proc::wait_child(id);
            crate::info!("actualizare: raportul {} in hub ({})", if code == 0 { "trimis" } else { "NU s-a trimis" }, dest);
        }
        Err(_) => crate::warn!("actualizare: /bin/gh-trimite nu porneste"),
    }
}

pub(crate) fn now_text() -> String {
    crate::drivers::rtc::now()
        .map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("(ceas necitit)"))
}

/// The scenario `revenire` (test builds): the three cases on the writable test stick mounted at /usb.
#[cfg(feature = "test-revenire")]
pub fn self_test() {
    let d = "/usb";
    let _ = fs::create("/usb/boot", Kind::Dir);
    let _ = fs::create("/usb/boot/vechi", Kind::Dir);
    let put = |rel: &str, data: &[u8]| write_file(&path(d, rel), data).expect("test: revenire: scriere");
    let get = |rel: &str| fs::read_all(&path(d, rel)).unwrap_or_default();
    put("boot/kernel", b"nucleu NOU");
    put("boot/initrd.tar", b"initrd NOU");
    put("VERSIUNE", b"commit nou\n");
    put("boot/vechi/kernel", b"nucleu VECHI");
    put("boot/vechi/initrd.tar", b"initrd VECHI");
    put("boot/vechi/VERSIUNE", b"commit vechi\n");

    assert!(at_boot(d) == Outcome::Normal, "test: fara marcaj = pornire normala");
    // 1. First boot of the new version -> trial -> confirmed after the (short) delay.
    put(MARKER, b"de-incercat\nos-999\n");
    CONFIRM_MS.store(crate::time::uptime_ms().unwrap_or(0) + 1500, Ordering::Relaxed);
    assert!(at_boot(d) == Outcome::Trial, "test: de-incercat -> incercare");
    assert!(get(MARKER).starts_with(b"in-incercare"), "test: marcajul trebuia sa devina in-incercare");
    system_ready();
    let deadline = crate::time::uptime_ms().unwrap_or(0) + 10_000;
    while fs::kind(&path(d, MARKER)).is_ok() {
        assert!(crate::time::uptime_ms().unwrap_or(0) < deadline, "test: versiunea noua nu s-a confirmat");
        crate::sched::sleep_ms(100);
    }
    assert!(get("boot/kernel") == b"nucleu NOU", "test: dupa confirmare ramane versiunea noua");
    let reports = || {
        fs::list("/usb/raport").unwrap_or_default().iter().filter(|(n, _)| n.starts_with("actualizare-")).count()
    };
    let deadline = crate::time::uptime_ms().unwrap_or(0) + 5000;
    while reports() < 1 {
        assert!(crate::time::uptime_ms().unwrap_or(0) < deadline, "test: raportul confirmarii lipseste");
        crate::sched::sleep_ms(100);
    }
    crate::info!("test: revenire: prima pornire confirmata");
    // 2. The trial boot never confirmed -> the old files go back.
    put(MARKER, b"in-incercare\nos-999\n");
    assert!(at_boot(d) == Outcome::Returned, "test: in-incercare -> revenire");
    assert!(get("boot/kernel") == b"nucleu VECHI" && get("boot/initrd.tar") == b"initrd VECHI" && get("VERSIUNE") == b"commit vechi\n", "test: fisierele vechi nu sunt la loc");
    assert!(fs::kind(&path(d, MARKER)).is_err() && get(STORY).windows(6).any(|w| w == b"os-999"), "test: marcaj sters, revenit.txt scris");
    assert!(fs::kind("/usb/boot/kernel.nou").is_err(), "test: a ramas kernel.nou");
    // P6-550: the failed version is remembered, by its whole name; `updated` (the queue's row) says what happened.
    assert!(get(FAILED) == b"os-999\n", "test: boot/picata.txt lipseste");
    assert!(returned_from(d, "os-999") && !returned_from(d, "os-99"), "test: revenit.txt: numele intreg");
    assert!(updated(d, "os-999").is_err_and(|e| e.contains("merge versiunea veche")), "test: updated dupa revenire");
    forget_return(d);
    let _ = fs::remove(&path(d, FAILED));
    put("ACTUALIZARE.toml", b"versiune = 999\nfel = \"mica\"\nminim = 0\nnote = \"n\"\nschimbari = \"P6-1: una; P6-2: doua\"\n");
    assert!(updated(d, "os-99").is_err_and(|e| e.contains("pe stick nu e os-99")), "test: updated: alta versiune");
    assert!(updated(d, "os-999").is_ok_and(|t| t.contains("os-999 merge") && t.contains("P6-2: doua")), "test: updated: {:?}", updated(d, "os-999"));
    put(MARKER, b"de-incercat\nos-999\n");
    assert!(updated(d, "os-999").is_err_and(|e| e.contains("confirmata")) && !confirming(d), "test: updated: in incercare");
    let _ = fs::remove(&path(d, MARKER));
    crate::info!("test: revenire: versiunea picata tinuta minte, capatul randului actualizare OK");
    assert!(reports() >= 2, "test: raportul revenirii lipseste");
    crate::info!("test: revenire: versiunea neconfirmata inlocuita cu cea veche");
    // P6-551: no room for a third copy: moved, whole and after a cut between two files.
    let nothing_left = || KEPT.iter().all(|(dest, kept)| fs::kind(&path(d, kept)).is_err() && fs::kind(&failed_name(&path(d, dest))).is_err());
    let set = || {
        for (dest, kept) in KEPT {
            put(dest, format!("{} nou", dest).as_bytes());
            put(kept, format!("{} vechi", dest).as_bytes());
        }
    };
    let old_back = || KEPT.iter().all(|(dest, _)| get(dest) == format!("{} vechi", dest).as_bytes());
    let saved: Vec<Vec<u8>> = KEPT.iter().flat_map(|(a, b)| [get(a), get(b)]).collect();
    set();
    assert!(move_back(d).is_ok() && old_back() && nothing_left(), "test: revenire prin mutare");
    set();
    fs::rename(&path(d, KEPT[0].0), &failed_name(&path(d, KEPT[0].0))).expect("test: mutare taiata");
    fs::rename(&path(d, KEPT[0].1), &path(d, KEPT[0].0)).expect("test: mutare taiata");
    assert!(put_back(d).is_ok() && old_back() && nothing_left(), "test: mutarea taiata nu s-a terminat");
    assert!(move_back(d).is_err() && old_back(), "test: a doua mutare fara copie: eroare, nimic atins");
    for ((a, b), data) in KEPT.iter().zip(saved.chunks(2)) {
        put(a, &data[0]);
        put(b, &data[1]);
    }
    crate::info!("test: revenire: fisierele vechi mutate la loc cand nu e loc de o copie, si dupa o mutare taiata");
    // P6-553: the kernel of boot/vechi/, started because the new one never read the disk: the old files back, the loader's
    // file whole again, the starter's record gone; an update cut half-way: the same, but the version is not marked as bad.
    for (state, kept, bad) in [("de-incercat", true, true), ("in-incercare", true, true), ("se-pune", true, false), ("se-pune", false, false)] {
        set();
        let _ = fs::remove(&path(d, FAILED));
        put(STARTS, b"vechi 1 os-999\n");
        put(MARKER, format!("{}\nos-999\n", state).as_bytes());
        let _ = fs::create_dirs("/usb/EFI/cyber");
        let _ = fs::remove("/usb/EFI/cyber/limine.efi");
        put("EFI/cyber/limine.efi.vechi", b"pornitorul de dinainte");
        assert!(act(d, kept) == Outcome::Returned && old_back(), "test: {} (copia veche: {})", state, kept);
        assert!(fs::kind(&path(d, MARKER)).is_err() && fs::kind(&path(d, STARTS)).is_err(), "test: {}: marcajele au ramas", state);
        assert!((get(FAILED) == b"os-999\n") == bad, "test: {}: boot/picata.txt", state);
        assert!((get("EFI/cyber/limine.efi") == b"pornitorul de dinainte") == kept, "test: {}: limine.efi", state);
    }
    put(MARKER, b"de-incercat\nos-999\n");
    let _ = fs::remove(&path(d, KEPT[2].1));
    assert!(matches!(act(d, true), Outcome::Failed(_)) && fs::kind(&path(d, MARKER)).is_ok(), "test: revenire picata din copia veche: marcajul ramane");
    let _ = fs::remove(&path(d, MARKER));
    assert!(act(d, true) == Outcome::Normal, "test: copia veche fara marcaj");
    for f in ["EFI/cyber/limine.efi", "EFI/cyber/limine.efi.vechi", "EFI/cyber"] {
        let _ = fs::remove(&path(d, f));
    }
    for ((a, b), data) in KEPT.iter().zip(saved.chunks(2)) {
        put(a, &data[0]);
        put(b, &data[1]);
    }
    crate::info!("test: revenire: pornit din boot/vechi/ si actualizare taiata: versiunea veche la loc, marcajele sterse");
    // 3. Return asked, nothing to return to -> marker removed, nothing touched.
    let _ = fs::remove("/usb/boot/vechi/initrd.tar");
    put("boot/kernel", b"nucleu NOU");
    put(MARKER, b"in-incercare\nos-1000\n");
    assert!(matches!(at_boot(d), Outcome::Failed(_)), "test: fara copie veche -> esec cinstit");
    assert!(get("boot/kernel") == b"nucleu NOU" && fs::kind(&path(d, MARKER)).is_err(), "test: fara copie: nimic atins, marcaj sters");
    crate::info!("test: revenire OK");
}
