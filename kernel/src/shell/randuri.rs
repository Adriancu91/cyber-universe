//! P6-510 (Cyber-GPU note `C-201_jurnalul_gol`, 17 Dec): the rows of a long #513 run, first on the computer's own disk, then
//! on the stick. At 1.6 the stick stopped in the middle of a write right after the steps, and the 5 010 rows were lost.
//!
//! Files: `ciclu-auto-<date>-randuri-513.txt` (the rows) and `ciclu-auto-<date>-randuri-513-semne.txt` (what happened
//! after them: the memory released, the chain closed, ...), in `/disk/raport` when `/disk` is the own disk marked
//! `cyber.rw`. A file that reached the stick whole gets an empty `<name>.copiat` next to it on the disk; the ones without
//! it are copied at the next list, or before the next `trimite` (`copy_pending`). Nothing is deleted.
//! Without an own disk: only the stick, as in P6-507.
//!
//! P6-534 (Cyber-GPU note `C-201_1.7_randurile_taiate`): the file of a night is over 1 MiB, so `gh-trimite` cuts its middle,
//! exactly where the processor's rows are. They also go in a small file of their own, `ciclu-auto-<date>-procesorul-513.txt`,
//! on the same road; it reaches the hub whole.

use super::auto;
use super::raport;
use crate::fs::{self, FsError, Kind};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};

const DISK: &str = "/disk/raport";
const STICK: &str = "/usb/raport";
/// What the names of these files hold (the date comes before it).
const MARK: &str = "-randuri-513";
/// The same for the small file with only the processor's rows (P6-534).
const CPU_MARK: &str = "-procesorul-513";
/// What every processor row has: `procesorul in pasul N` and `procesorul in pasi` (the heap before and after the steps).
const CPU_ROW: &str = "procesorul in pas";

/// The file of signs of the run going on now; None = no long run between its rows and its report.
static SIGNS: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);
/// Z5-1 (e25-revizie-os): the file of the rows so far of the run going on now (the own disk) and how many rows are in it;
/// every checkpoint appends the new ones (never a rewrite: a cut in the middle of one keeps what was there).
static DRAFT: crate::sched::Mutex<Option<(String, usize)>> = crate::sched::Mutex::new(None);
/// What the name of that file has after `MARK`.
const DRAFT_MARK: &str = "-pe-parcurs";
/// The stick refused the rows: until the run's report, `progress` leaves it alone (every try may wait 5 s and more).
static STICK_FAILED: AtomicBool = AtomicBool::new(false);

fn ms() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

fn make_dir(dir: &str) -> Result<(), FsError> {
    match fs::create(dir, Kind::Dir) {
        Ok(()) | Err(FsError::AlreadyExists) => Ok(()),
        Err(e) => Err(e),
    }
}

/// `data` as the whole content of `path` (an unfinished file from before is replaced), flushed, its size read back.
fn put(path: &str, data: &[u8]) -> Result<(), String> {
    let err = |e: FsError| String::from(e.message());
    match fs::create(path, Kind::File) {
        Ok(()) => {}
        Err(FsError::AlreadyExists) => fs::truncate(path, 0).map_err(err)?,
        Err(e) => return Err(err(e)),
    }
    fs::write(path, 0, data).map_err(err)?;
    fs::flush(path).map_err(err)?;
    match fs::size(path) {
        Ok(n) if n == data.len() as u64 => Ok(()),
        Ok(n) => Err(format!("scrisi doar {} din {} octeti", n, data.len())),
        Err(e) => Err(err(e)),
    }
}

/// The processor's rows of a run, unchanged and in their order (P6-534); None = it has none.
fn cpu_rows(lines: &[String]) -> Option<(usize, String)> {
    let rows: Vec<&str> = lines.iter().map(String::as_str).filter(|l| l.contains(CPU_ROW)).collect();
    if rows.is_empty() { None } else { Some((rows.len(), rows.join("\n") + "\n")) }
}

/// The small file's path for the rows file `path` (the same folder, date and number).
fn cpu_path(path: &str) -> String {
    path.replace(MARK, CPU_MARK)
}

/// Saves the rows before anything that could stop the machine. `board` = false (SIMULARE): only `/tmp`.
/// Returns the rows that say where they are, or why not: the whole file's, then the small one's (P6-534; the log cuts a
/// long row, so each has its own).
pub fn save(board: bool, lines: &[String]) -> Vec<String> {
    const WHAT: &str = "randurile rularii, scrise inainte de eliberarea memoriei (P6-507)";
    end_signs();
    let draft = DRAFT.lock().take();
    let text = lines.join("\n") + "\n";
    let base = format!("ciclu-auto-{}{}", auto::date_stamp(), MARK);
    if !board || !fs::own_disk_writable() {
        let dir = if board { STICK } else { "/tmp" };
        let t0 = ms();
        let keys = raport::secrets();
        let text = raport::hide_secrets(&text, &keys);
        let _ = make_dir(dir);
        let path = auto::free_name(&format!("{}/{}", dir, base));
        let mut said = alloc::vec![match put(&path, text.as_bytes()) {
            Ok(()) => format!("{}: {} ({} randuri, {} octeti, {} ms)", WHAT, path, lines.len(), text.len(), ms().saturating_sub(t0)),
            Err(why) => return alloc::vec![format!("randurile rularii NU s-au putut scrie in {} (P6-507): {}; rularea continua", path, why)],
        }];
        if let Some((n, cpu)) = cpu_rows(lines) {
            let cpu = raport::hide_secrets(&cpu, &keys);
            said.push(cpu_said(n, cpu.len(), &cpu_path(&path), put(&cpu_path(&path), cpu.as_bytes())));
        }
        return said;
    }
    // The own disk first. Nothing here touches the stick: the key files (there too) are read only for the stick's copy,
    // and until then only what looks like a key is hidden.
    let t0 = ms();
    let text = raport::hide_secrets(&text, &[]);
    let made = make_dir(DISK);
    let path = auto::free_name(&format!("{}/{}", DISK, base));
    let on_disk = made.map_err(|e| String::from(e.message())).and_then(|_| put(&path, text.as_bytes()));
    // The small file right after it, still before the stick is touched (P6-534).
    let cpu = cpu_rows(lines).map(|(n, t)| (n, raport::hide_secrets(&t, &[]), cpu_path(&path)));
    let cpu_on_disk = cpu.as_ref().filter(|_| on_disk.is_ok()).map(|(_, t, to)| put(to, t.as_bytes()));
    let first = match &on_disk {
        Ok(()) => {
            // Z5-1: the whole file is in place; the one of the rows so far is only a part of it.
            if let Some((d, _)) = &draft {
                let _ = fs::remove(d);
            }
            *SIGNS.lock() = Some(format!("{}-semne.txt", path.trim_end_matches(".txt")));
            format!("{}, pe discul propriu: {} ({} randuri, {} octeti, {} ms)", WHAT, path, lines.len(), text.len(), ms().saturating_sub(t0))
        }
        Err(why) => format!("randurile rularii NU s-au putut scrie in {} (P6-510): {}", path, why),
    };
    let mut cpu_row = String::new();
    if let (Some((n, t, to)), Some(done)) = (&cpu, &cpu_on_disk) {
        cpu_row = cpu_said(*n, t.len(), to, done.clone());
        sign(&cpu_row);
    }
    sign(&format!("{}; urmeaza copia pe stick", first));
    let t1 = ms();
    let name = path.rsplit('/').next().unwrap_or("");
    let second = match to_stick(name, text.as_bytes()) {
        Ok(to) => {
            if on_disk.is_ok() {
                note_copied(&path);
            }
            let said = format!("copia pe stick: {} ({} ms)", to, ms().saturating_sub(t1));
            if let Some((_, t, from)) = &cpu {
                match to_stick(from.rsplit('/').next().unwrap_or(""), t.as_bytes()) {
                    Ok(to) => {
                        if matches!(cpu_on_disk, Some(Ok(()))) {
                            note_copied(from);
                        }
                        cpu_row.push_str(&format!("; copia pe stick: {}", to));
                    }
                    Err(why) => {
                        STICK_FAILED.store(true, Ordering::Release);
                        cpu_row.push_str(&format!("; copia pe stick NU s-a scris: {}; se face la pornirea urmatoare", why));
                    }
                }
            }
            said
        }
        Err(why) => {
            STICK_FAILED.store(true, Ordering::Release);
            format!("copia pe stick NU s-a scris: {} ({} ms); rularea continua, copia se face la pornirea urmatoare", why, ms().saturating_sub(t1))
        }
    };
    let mut out = alloc::vec![format!("{}; {}", first, second)];
    if !cpu_row.is_empty() {
        out.push(cpu_row);
    }
    out
}

/// Z5-1 (e25-revizie-os): the rows of the long run so far in one file on the own disk
/// (`ciclu-auto-<date>-randuri-513-pe-parcurs.txt`, the same name for the whole run), so a run cut by the watchdog, a
/// panic or the list's clock keeps them; each call appends only the rows added since the last one that worked.
/// `save` removes it once the whole file is in place, otherwise `copy_pending` takes it to the stick at the next list.
/// Nothing without an own disk, nothing in SIMULARE without the board's road. Returns a row only when the write failed.
pub fn draft(board: bool, lines: &[String]) -> Option<String> {
    if !board || !fs::own_disk_writable() {
        return None;
    }
    let known = DRAFT.lock().clone();
    let (path, done) = match known {
        Some(k) => k,
        None => {
            let _ = make_dir(DISK);
            let p = auto::free_name(&format!("{}/ciclu-auto-{}{}{}", DISK, auto::date_stamp(), MARK, DRAFT_MARK));
            match fs::create(&p, Kind::File) {
                Ok(()) | Err(FsError::AlreadyExists) => {}
                Err(e) => return Some(format!("randurile de pana acum NU s-au putut scrie in {} (Z5-1): {}; rularea continua", p, e.message())),
            }
            *DRAFT.lock() = Some((p.clone(), 0));
            (p, 0)
        }
    };
    let new = lines.get(done.min(lines.len())..).unwrap_or(&[]);
    if new.is_empty() {
        return None;
    }
    let text = raport::hide_secrets(&(new.join("\n") + "\n"), &[]);
    let err = |e: FsError| format!("randurile de pana acum NU s-au putut scrie in {} (Z5-1): {}; rularea continua", path, e.message());
    let at = match fs::size(&path) {
        Ok(n) => n,
        Err(e) => return Some(err(e)),
    };
    match fs::write(&path, at, text.as_bytes()).and_then(|_| fs::flush(&path)) {
        Ok(()) => {
            *DRAFT.lock() = Some((path, lines.len()));
            None
        }
        // The rows not written wait for the next checkpoint; a part already on the disk may come twice then.
        Err(e) => Some(err(e)),
    }
}

/// R4-2 (e25-revizie-os): a new long run begins: the file of the rows so far of a run before it in this power-on is let
/// go (that run returned an error before its `save`, so `DRAFT` still named it). Its file stays on the own disk and
/// `copy_pending` takes it to the stick at the next list; before, the new run went on in that file from the old run's
/// row count (its first rows never written) and its `save` removed the file, with the old run's rows in it.
pub fn new_run() {
    DRAFT.lock().take();
}

/// Z5-1, test builds: the file of the rows so far of the run going on now and its rows (None = no such file).
#[cfg(feature = "test-auto")]
pub(super) fn draft_now() -> Option<(String, usize)> {
    DRAFT.lock().clone()
}

/// What the run's row says about the small file (P6-534).
fn cpu_said(rows: usize, bytes: usize, path: &str, done: Result<(), String>) -> String {
    match done {
        Ok(()) => format!("randurile procesorului, si separat (P6-534): {} ({} randuri, {} octeti)", path, rows, bytes),
        Err(why) => format!("randurile procesorului NU s-au putut scrie separat in {} (P6-534): {}", path, why),
    }
}

/// `data` (the keys hidden) as `/usb/raport/<name>`. A stick that does not answer is left after the first question.
fn to_stick(name: &str, data: &[u8]) -> Result<String, String> {
    fs::list("/usb").map_err(|e| format!("stick-ul nu raspunde sau nu e montat: {}", e.message()))?;
    make_dir(STICK).map_err(|e| format!("{}: {}", STICK, e.message()))?;
    let path = format!("{}/{}", STICK, name);
    let text = raport::hide_secrets(&String::from_utf8_lossy(data), &raport::secrets());
    put(&path, text.as_bytes()).map_err(|why| format!("{}: {}", path, why))?;
    Ok(path)
}

fn copied_mark(path: &str) -> String {
    format!("{}.copiat", path.trim_end_matches(".txt"))
}

fn note_copied(path: &str) {
    let _ = fs::create(&copied_mark(path), Kind::File).and_then(|_| fs::flush(path));
}

/// One line with the time in the file of signs of the run going on (the own disk only). Nothing outside such a run.
pub(super) fn sign(text: &str) {
    let Some(path) = SIGNS.lock().clone() else { return };
    let line = raport::hide_secrets(&format!("{}: {}\n", auto::now_text(), text), &[]);
    let _ = fs::create(&path, Kind::File);
    let at = fs::size(&path).unwrap_or(0);
    let _ = fs::write(&path, at, line.as_bytes()).and_then(|_| fs::flush(&path));
}

/// Whether `progress` leaves `path` alone: it is on the stick, and the stick refused this run's rows.
pub(super) fn skip(path: &str) -> bool {
    path.starts_with("/usb/") && STICK_FAILED.load(Ordering::Acquire)
}

/// The run's report is written (or another run starts): no more signs, the stick is tried again.
pub(super) fn end_signs() {
    *SIGNS.lock() = None;
    STICK_FAILED.store(false, Ordering::Release);
}

/// Copies to the stick the files of earlier long runs that never reached it whole. Returns the rows that say so (empty =
/// nothing was waiting). Stops at the first failure: a bad stick would only refuse the others too.
pub(super) fn copy_pending() -> Vec<String> {
    let mut out = Vec::new();
    if !fs::own_disk_writable() {
        return out;
    }
    let Ok(all) = fs::list(DISK) else { return out };
    let now = SIGNS.lock().clone();
    let draft = DRAFT.lock().clone();
    let mut waiting: Vec<String> = all
        .iter()
        .filter(|(n, k)| *k == Kind::File && (n.contains(MARK) || n.contains(CPU_MARK)) && n.ends_with(".txt"))
        .map(|(n, _)| format!("{}/{}", DISK, n))
        .filter(|p| Some(p) != now.as_ref() && draft.as_ref().is_none_or(|(d, _)| d != p))
        .filter(|p| !all.iter().any(|(m, _)| *m == copied_mark(p).trim_start_matches(DISK).trim_start_matches('/')))
        .collect();
    waiting.sort();
    for path in waiting {
        let name = path.rsplit('/').next().unwrap_or("");
        let done = fs::read_all(&path).map_err(|e| String::from(e.message())).and_then(|d| to_stick(name, &d).map(|to| (to, d.len())));
        match done {
            Ok((to, n)) => {
                note_copied(&path);
                out.push(format!("randuri ramase pe discul propriu, copiate acum pe stick (P6-510): {} ({} octeti)", to, n));
            }
            Err(why) => {
                out.push(format!("randuri ramase pe discul propriu, NEcopiate pe stick (P6-510): {}: {}", path, why));
                break;
            }
        }
    }
    out
}
