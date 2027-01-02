//! P6-537 (C-201, the centre's request of 18 Dec 07:58): the models of the long #513 runs from the OS's own disk to the
//! stick, from one line of the automatic list, so that the centre can hand them to Kronos in Windows:
//!
//!   antrenare model-pe-stick               every /disk/antrenare/punct-513/model_513_pas_<N>.kgr -> /usb/kgr-din-os/
//!   antrenare model-pe-stick <N> [<N>...]  only the models of those steps
//!   antrenare model-pe-stick ultimul       P6-737: only the model of the last finished #513 run (the one `run kronos
//!                                          ... ultimul-513` takes), so a list written in the evening need not know
//!                                          its step; `ultimul-513` is the same word
//!
//! Writes only under `/usb/kgr-din-os`; nothing on the own disk is changed, nothing is sent to the board:
//! - every model goes to `<nume>.part` while its SHA-256 is computed from the bytes read; then the copy is read back
//!   from the stick, and only a copy with the same SHA-256 gets the real name;
//! - a model already on the stick with the same SHA-256 is kept; another file under the same name is never written over;
//! - the free space of the stick is checked before each model. A model that cannot be copied does not stop the others.
//! - P6-762 (RO79-3 / R79-2): after a copy read back whole (or an old copy compared whole), its SHA-256 goes next to it,
//!   `<nume>.sha256` (`<sha>  <nume>`, the `sha256sum -c` form). A later run still reads the model on the disk whole,
//!   but when that SHA-256 and the size match the recorded one it does not read the stick's copy again (the night
//!   list's bare `model-pe-stick` read every old model back from the stick at ~5.6 MB/s). A `.sha256` that does not
//!   match, or none, = the old whole comparison; an existing `.sha256` is never written over.
//! The only thing removed is this command's own `.part`.

use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{Digest, sha2::Sha256};

/// Where the #513 models are (next to the checkpoint, `gpu_i14::CKPT_513_PATH`).
const SOURCE: &str = "/disk/antrenare/punct-513";
/// The only place this command writes.
const DEST: &str = "/usb/kgr-din-os";
/// P6-740: 4 MiB per file write (was 1 MiB): the file system's own writes (FAT, FSInfo, the directory entry: ~6 small
/// scattered commands, each a whole erase-block rewrite on a flash stick) come once per 4 MiB instead of once per MiB.
const BLOCK: usize = 4 << 20;
/// Free space kept on the stick beyond the copy (at most a sixteenth of a small stick): the reports go there too.
const SPARE: u64 = 64 << 20;
/// The list's safety clock is pushed to at least this much after every block moved.
const CLOCK_MS: u64 = 120_000;
const P: &str = "antrenare model-pe-stick";
/// P6-742 (C-221 (B)): a `pe parcurs` row (the list's report, the system log the live tours read) every this many bytes of
/// each pass, so a copy of ~1 h is not an hour of silence (1 Jan 04:19: 505 MiB, one row at the end, after 61 minutes).
const PROGRESS_EVERY: u64 = 64 << 20;

/// The step of `model_513_pas_<N>.kgr` or of its sibling `model_513_pas_<N>-<k>.kgr`; None for any other name.
fn step_of(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("model_513_pas_")?.strip_suffix(".kgr")?;
    let (n, k) = rest.split_once('-').unwrap_or((rest, "2"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(n) && digits(k) { n.parse().ok() } else { None }
}

/// The steps asked for; `None` = a word that is not a step.
pub fn steps(args: &[&str]) -> Option<Vec<u64>> {
    args.iter().map(|a| if a.bytes().all(|b| b.is_ascii_digit()) { a.parse().ok() } else { None }).collect()
}

/// P6-737: the words that stand for the model of the last finished #513 run.
pub fn is_last(args: &[&str]) -> bool {
    matches!(args, ["ultimul"]) || args == [super::coada_lista::LAST_MODEL]
}

/// `antrenare model-pe-stick [<N>... | ultimul]`.
pub fn command(args: &[&str]) -> Vec<String> {
    if is_last(args) {
        // Found by the checkpoint's signature (`antrenare_model513::last_model`), so a model of the same step from
        // another run is never taken; the file must be in SOURCE, the only folder this command copies from.
        let name = super::antrenare_model513::last_model().and_then(|path| match path.strip_prefix(SOURCE).and_then(|r| r.strip_prefix('/')) {
            Some(n) if !n.contains('/') && step_of(n).is_some() => Ok(String::from(n)),
            _ => Err(format!("{} nu e in {}", path, SOURCE)),
        });
        return match name {
            Err(why) => vec![format!("{}: REFUZAT: ultimul model: {}; nimic scris", P, why)],
            Ok(n) => {
                let mut rows = vec![format!("{}: ultimul model = {}/{} (al ultimei rulari terminate)", P, SOURCE, n)];
                match copy(&n) {
                    Ok(row) => {
                        rows.push(format!("{}: {}", P, row));
                        rows.push(format!("{}: GATA: 1 modele bune in {}, 0 nereusite", P, DEST));
                    }
                    Err(e) => {
                        rows.push(format!("{}: {}: NU E PE STICK: {}", P, n, e));
                        rows.push(format!("{}: INCOMPLET: 0 modele bune in {}, 1 nereusite", P, DEST));
                    }
                }
                rows
            }
        };
    }
    let Some(want) = steps(args) else {
        return vec![format!("folosire: {} [<pas>... | ultimul] (modelele {}/model_513_pas_<pas>.kgr, toate, doar cele spuse sau doar al ultimei rulari terminate, pe stick in {})", P, SOURCE, DEST)];
    };
    let mut rows = Vec::new();
    let mut names: Vec<(u64, String)> = match fs::list(SOURCE) {
        Ok(l) => l.into_iter().filter(|(_, k)| *k == Kind::File).filter_map(|(n, _)| step_of(&n).map(|s| (s, n))).collect(),
        Err(e) => return vec![format!("{}: REFUZAT: {}: {}; nimic scris", P, SOURCE, e.message())],
    };
    names.sort();
    let mut bad = 0usize;
    for s in want.iter().filter(|s| !names.iter().any(|(n, _)| n == *s)) {
        rows.push(format!("{}: LIPSESTE: niciun model al pasului {} in {}", P, s, SOURCE));
        bad += 1;
    }
    names.retain(|(s, _)| want.is_empty() || want.contains(s));
    if names.is_empty() {
        rows.push(format!("{}: REFUZAT: niciun model de copiat din {}; nimic scris", P, SOURCE));
        return rows;
    }
    let mut good = 0usize;
    for (_, name) in &names {
        match copy(name) {
            Ok(row) => {
                good += 1;
                rows.push(format!("{}: {}", P, row));
            }
            Err(e) => {
                bad += 1;
                rows.push(format!("{}: {}: NU E PE STICK: {}", P, name, e));
            }
        }
    }
    rows.push(format!("{}: {}: {} modele bune in {}, {} nereusite", P, if bad == 0 { "GATA" } else { "INCOMPLET" }, good, DEST, bad));
    rows
}

/// The SHA-256 of `path` (`size` bytes), read block by block; with `to`, every block is also written there. With `what`
/// (P6-742), a `pe parcurs` row every `PROGRESS_EVERY` bytes: how far, how fast.
fn pass(path: &str, size: u64, to: Option<&str>, what: Option<&str>) -> Result<String, String> {
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    let mut next_row = PROGRESS_EVERY;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut at = 0u64;
    while at < size {
        let n = core::cmp::min(BLOCK as u64, size - at) as usize;
        let got = fs::read(path, at, &mut buf[..n]).map_err(|e| format!("{}: {}", path, e.message()))?;
        if got == 0 {
            return Err(format!("{}: citire scurta la {}", path, at));
        }
        h.update(&buf[..got]);
        if let Some(to) = to {
            match fs::write(to, at, &buf[..got]) {
                Ok(w) if w == got => {}
                Ok(_) => return Err(format!("{}: stick-ul nu a primit tot blocul (plin?)", to)),
                Err(e) => return Err(format!("{}: {}", to, e.message())),
            }
        }
        at += got as u64;
        let _ = super::auto::push_safety_clock(CLOCK_MS);
        if let Some(what) = what
            && at >= next_row
            && at < size
        {
            next_row = at + PROGRESS_EVERY;
            let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0).max(1);
            super::auto::progress(&format!("{}: {}: {} / {} MiB in {} s ({} KB/s)", P, what, at >> 20, size >> 20, ms / 1000, at / ms));
        }
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok(d.iter().map(|b| format!("{:02x}", b)).collect())
}

/// One model; `Ok` = the row that says it is on the stick, whole.
fn copy(name: &str) -> Result<String, String> {
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    let (from, to) = (format!("{}/{}", SOURCE, name), format!("{}/{}", DEST, name));
    let size = fs::size(&from).map_err(|x| e(&from, x))?;
    heal(&to);
    heal(&format!("{}.sha256", to));
    if let Ok(there) = fs::size(&to) {
        // P6-742: comparing an old model with its copy reads both whole (~1 min per 500 MiB): say it as it goes.
        super::auto::progress(&format!("{}: {}: e deja pe stick un fisier cu acest nume ({} MiB); il compar cu cel de pe disc", P, name, there >> 20));
        if there != size {
            return Err(format!("pe stick e alt fisier cu acelasi nume ({} octeti); nu scriu peste el", there));
        }
        let sha = pass(&from, size, None, Some(&format!("{}: citit de pe disc", name)))?;
        // P6-762: the copy was read back whole when it was written (or compared whole later); with the same sum on
        // record, the disk's bytes just read are those bytes.
        if recorded(&to, name).as_deref() == Some(sha.as_str()) {
            return Ok(format!("{}: DEJA PE STICK, aceiasi octeti ({} octeti; SHA-256 {}; ca in {}.sha256, scrisa dupa recitirea copiei; copia nu e recitita)", to, size, sha, name));
        }
        if pass(&to, size, None, Some(&format!("{}: citit de pe stick", name)))? == sha {
            return Ok(format!("{}: DEJA PE STICK, aceiasi octeti ({} octeti; SHA-256 {}{})", to, size, sha, record(&to, name, &sha)));
        }
        return Err(format!("pe stick e alt fisier cu acelasi nume ({} octeti); nu scriu peste el", there));
    }
    fs::create_dirs(DEST).map_err(|x| e(DEST, x))?;
    let part = format!("{}.part", to);
    if fs::kind(&part).is_ok() {
        fs::remove(&part).map_err(|x| e(&part, x))?; // left by a cut
    }
    if let Ok(Some((total, free))) = fs::space("/usb") {
        let spare = SPARE.min(total / 16);
        if free < size.saturating_add(spare) {
            return Err(format!("pe stick sunt liberi {} MiB, modelul cere {} MiB (+{} MiB rezerva)", free >> 20, size >> 20, spare >> 20));
        }
    }
    let now = || crate::time::uptime_ms().unwrap_or(0);
    let t0 = now();
    let (n0, b0, _) = crate::drivers::usb::storage::write_stats();
    let mut t_written = t0;
    fs::create(&part, Kind::File).map_err(|x| e(&part, x))?;
    // P6-742: the start of each model and the end of its write, as they happen (the verdict row still comes at the end).
    super::auto::progress(&format!("{}: {}: incep copierea pe stick ({} MiB, {} KiB pe comanda)", P, name, size >> 20, if crate::drivers::usb::storage::big_writes() { 64 } else { 4 }));
    let done = (|| {
        let sha = pass(&from, size, Some(&part), Some(&format!("{}: scris", name)))?;
        fs::flush("/usb").map_err(|x| e("golirea stick-ului", x))?;
        t_written = now();
        let ms = t_written.saturating_sub(t0).max(1);
        super::auto::progress(&format!("{}: {}: scris si golit ({} MiB in {} s, {} KB/s); recitesc de pe stick", P, name, size >> 20, ms / 1000, size / ms));
        let back = pass(&part, size, None, Some(&format!("{}: recitit", name)))?;
        if back != sha {
            return Err(format!("recitit de pe stick: SHA-256 {}, pe disc {}", back, sha));
        }
        Ok(sha)
    })();
    let sha = match done {
        Ok(s) => s,
        Err(m) => {
            let _ = fs::remove(&part);
            let _ = fs::flush("/usb");
            return Err(m);
        }
    };
    fs::rename(&part, &to).map_err(|x| e(&to, x))?;
    fs::flush("/usb").map_err(|x| e("golirea stick-ului", x))?;
    let t1 = now();
    let s = t1.saturating_sub(t0) / 1000;
    // P6-740 (C-221 (B)): the speed of the write part (read from the disk + written + synced) and of the read-back, and
    // what the stick's commands carried, so the next run on the workstation gives the figure before / after.
    let (n1, b1, _) = crate::drivers::usb::storage::write_stats();
    let ms_w = t_written.saturating_sub(t0).max(1);
    let ms_r = t1.saturating_sub(t_written).max(1);
    Ok(format!(
        "{}: COPIAT SI RECITIT de pe stick, ACEIASI OCTETI ({} octeti; SHA-256 {}; {} s: scris {} ms = {} KB/s, recitit {} ms = {} KB/s; {} comenzi WRITE(10), {} KiB, {} KiB pe comanda{})",
        to, size, sha, s, ms_w, size / ms_w, ms_r, size / ms_r, n1 - n0, (b1 - b0) >> 10,
        if crate::drivers::usb::storage::big_writes() { 64 } else { 4 },
        record(&to, name, &sha)
    ))
}

/// RO92-1 (e25-revizie-os T92): a rename `<to>.part` -> `<to>` cut in the middle (`fat32::rename`) leaves one file under
/// both names, the new one maybe still with size 0. The `.part` was written whole, flushed (and, for a model, read back)
/// before the rename, so the name `<to>` goes and the rename is done again, as `bucati::recover` does. Nothing changes when
/// the two are not one file (a foreign file keeps its name; a `.part` of a write cut earlier is removed later, as today).
fn heal(to: &str) {
    let part = format!("{}.part", to);
    if fs::kind(&part).is_ok() && fs::kind(to).is_ok() && matches!(fs::drop_name_if_shared(to, &part), Ok(true)) {
        let _ = fs::rename(&part, to);
        let _ = fs::flush("/usb");
    }
}

/// P6-762: the `.sha256` line for `name` (`sha256sum` form, one line).
fn sum_line(sha: &str, name: &str) -> String {
    format!("{}  {}\n", sha, name)
}

/// P6-762: the SHA-256 recorded next to the copy `to`, if its `.sha256` is exactly our line for `name`.
fn recorded(to: &str, name: &str) -> Option<String> {
    let path = format!("{}.sha256", to);
    let n = fs::size(&path).ok()?;
    if n != (64 + 2 + name.len() + 1) as u64 {
        return None;
    }
    let mut buf = vec![0u8; n as usize];
    if fs::read(&path, 0, &mut buf).ok()? != buf.len() {
        return None;
    }
    let text = core::str::from_utf8(&buf).ok()?;
    let sha = text.get(..64)?;
    let hex = sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (hex && text == sum_line(sha, name)).then(|| String::from(sha))
}

/// P6-762: writes `<to>.sha256` after the copy was read back whole; never over an existing file. The text to add to the
/// verdict row (empty when written; a failure does not undo the copy, it only means the next run compares whole).
/// RO91-1 (e25-revizie-os T91): the sum goes to `<to>.sha256.part` first and gets its real name only when written whole,
/// as the model does; a failure removes that own `.part`, so a broken `.sha256` (never written over later) is not left.
fn record(to: &str, name: &str, sha: &str) -> String {
    let path = format!("{}.sha256", to);
    if fs::kind(&path).is_ok() {
        // RO91-1: a foreign `.sha256` that is not this copy's sum is said, so `sha256sum -c` failing on it is not a surprise.
        let warn = if recorded(to, name).as_deref() == Some(sha) { "" } else { " (ATENTIE: nu e suma acestei copii)" };
        return format!("; {}.sha256 exista deja, nu scriu peste el{}", name, warn);
    }
    let part = format!("{}.part", path);
    if fs::kind(&part).is_ok() {
        let _ = fs::remove(&part); // own, left by a cut
    }
    let line = sum_line(sha, name);
    let done = fs::create(&part, Kind::File)
        .and_then(|_| fs::write(&part, 0, line.as_bytes()))
        .and_then(|w| if w == line.len() { Ok(()) } else { Err(fs::FsError::NoSpace) })
        .and_then(|_| fs::flush("/usb"))
        .and_then(|_| fs::rename(&part, &path))
        .and_then(|_| fs::flush("/usb"));
    match done {
        Ok(()) => format!("; suma in {}.sha256", name),
        Err(e) => {
            let _ = fs::remove(&part);
            let _ = fs::flush("/usb");
            format!("; suma nescrisa ({}.sha256: {})", name, e.message())
        }
    }
}
