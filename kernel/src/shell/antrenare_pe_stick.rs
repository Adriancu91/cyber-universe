//! P6-537 (C-201, the centre's request of 18 Dec 07:58): the models of the long #513 runs from the OS's own disk to the
//! stick, from one line of the automatic list, so that the centre can hand them to Kronos in Windows:
//!
//!   antrenare model-pe-stick               every /disk/antrenare/punct-513/model_513_pas_<N>.kgr -> /usb/kgr-din-os/
//!   antrenare model-pe-stick <N> [<N>...]  only the models of those steps
//!
//! Writes only under `/usb/kgr-din-os`; nothing on the own disk is changed, nothing is sent to the board:
//! - every model goes to `<nume>.part` while its SHA-256 is computed from the bytes read; then the copy is read back
//!   from the stick, and only a copy with the same SHA-256 gets the real name;
//! - a model already on the stick with the same SHA-256 is kept; another file under the same name is never written over;
//! - the free space of the stick is checked before each model. A model that cannot be copied does not stop the others.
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
const BLOCK: usize = 1 << 20;
/// Free space kept on the stick beyond the copy (at most a sixteenth of a small stick): the reports go there too.
const SPARE: u64 = 64 << 20;
/// The list's safety clock is pushed to at least this much after every block moved.
const CLOCK_MS: u64 = 120_000;
const P: &str = "antrenare model-pe-stick";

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

/// `antrenare model-pe-stick [<N>...]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let Some(want) = steps(args) else {
        return vec![format!("folosire: {} [<pas>...] (modelele {}/model_513_pas_<pas>.kgr, toate sau doar cele spuse, pe stick in {})", P, SOURCE, DEST)];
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

/// The SHA-256 of `path` (`size` bytes), read block by block; with `to`, every block is also written there.
fn pass(path: &str, size: u64, to: Option<&str>) -> Result<String, String> {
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
    if let Ok(there) = fs::size(&to) {
        let sha = pass(&from, size, None)?;
        if there == size && pass(&to, size, None)? == sha {
            return Ok(format!("{}: DEJA PE STICK, aceiasi octeti ({} octeti; SHA-256 {})", to, size, sha));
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
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    fs::create(&part, Kind::File).map_err(|x| e(&part, x))?;
    let done = (|| {
        let sha = pass(&from, size, Some(&part))?;
        fs::flush("/usb").map_err(|x| e("golirea stick-ului", x))?;
        let back = pass(&part, size, None)?;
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
    let s = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0) / 1000;
    Ok(format!("{}: COPIAT SI RECITIT de pe stick, ACEIASI OCTETI ({} octeti; SHA-256 {}; {} s)", to, size, sha, s))
}
