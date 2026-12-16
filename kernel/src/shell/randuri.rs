//! P6-510 (Cyber-GPU note `C-201_jurnalul_gol`, 17 Dec): the rows of a long #513 run, first on the computer's own disk, then
//! on the stick. At 1.6 the stick stopped in the middle of a write right after the steps, and the 5 010 rows were lost.
//!
//! Files: `ciclu-auto-<date>-randuri-513.txt` (the rows) and `ciclu-auto-<date>-randuri-513-semne.txt` (what happened
//! after them: the memory released, the chain closed, ...), in `/disk/raport` when `/disk` is the own disk marked
//! `cyber.rw`. A file that reached the stick whole gets an empty `<name>.copiat` next to it on the disk; the ones without
//! it are copied at the next list, or before the next `trimite` (`copy_pending`). Nothing is deleted.
//! Without an own disk: only the stick, as in P6-507.

use super::auto;
use super::raport;
use crate::fs::{self, FsError, Kind};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};

const DISK: &str = "/disk/raport";
const STICK: &str = "/usb/raport";
/// What the names of these files hold (the date comes before it).
const MARK: &str = "-randuri-513";

/// The file of signs of the run going on now; None = no long run between its rows and its report.
static SIGNS: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);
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

/// Saves the rows before anything that could stop the machine. `board` = false (SIMULARE): only `/tmp`.
/// Returns the row that says where they are, or why not.
pub fn save(board: bool, lines: &[String]) -> String {
    const WHAT: &str = "randurile rularii, scrise inainte de eliberarea memoriei (P6-507)";
    end_signs();
    let text = lines.join("\n") + "\n";
    let base = format!("ciclu-auto-{}{}", auto::date_stamp(), MARK);
    if !board || !fs::own_disk_writable() {
        let dir = if board { STICK } else { "/tmp" };
        let t0 = ms();
        let text = raport::hide_secrets(&text, &raport::secrets());
        let _ = make_dir(dir);
        let path = auto::free_name(&format!("{}/{}", dir, base));
        return match put(&path, text.as_bytes()) {
            Ok(()) => format!("{}: {} ({} randuri, {} octeti, {} ms)", WHAT, path, lines.len(), text.len(), ms().saturating_sub(t0)),
            Err(why) => format!("randurile rularii NU s-au putut scrie in {} (P6-507): {}; rularea continua", path, why),
        };
    }
    // The own disk first. Nothing here touches the stick: the key files (there too) are read only for the stick's copy,
    // and until then only what looks like a key is hidden.
    let t0 = ms();
    let text = raport::hide_secrets(&text, &[]);
    let made = make_dir(DISK);
    let path = auto::free_name(&format!("{}/{}", DISK, base));
    let on_disk = made.map_err(|e| String::from(e.message())).and_then(|_| put(&path, text.as_bytes()));
    let first = match &on_disk {
        Ok(()) => {
            *SIGNS.lock() = Some(format!("{}-semne.txt", path.trim_end_matches(".txt")));
            format!("{}, pe discul propriu: {} ({} randuri, {} octeti, {} ms)", WHAT, path, lines.len(), text.len(), ms().saturating_sub(t0))
        }
        Err(why) => format!("randurile rularii NU s-au putut scrie in {} (P6-510): {}", path, why),
    };
    sign(&format!("{}; urmeaza copia pe stick", first));
    let t1 = ms();
    let name = path.rsplit('/').next().unwrap_or("");
    let second = match to_stick(name, text.as_bytes()) {
        Ok(to) => {
            if on_disk.is_ok() {
                note_copied(&path);
            }
            format!("copia pe stick: {} ({} ms)", to, ms().saturating_sub(t1))
        }
        Err(why) => {
            STICK_FAILED.store(true, Ordering::Release);
            format!("copia pe stick NU s-a scris: {} ({} ms); rularea continua, copia se face la pornirea urmatoare", why, ms().saturating_sub(t1))
        }
    };
    format!("{}; {}", first, second)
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
    let mut waiting: Vec<String> = all
        .iter()
        .filter(|(n, k)| *k == Kind::File && n.contains(MARK) && n.ends_with(".txt"))
        .map(|(n, _)| format!("{}/{}", DISK, n))
        .filter(|p| Some(p) != now.as_ref())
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
