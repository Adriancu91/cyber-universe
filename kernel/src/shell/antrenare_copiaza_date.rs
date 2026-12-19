//! P6-423 (C191-7, step 1 of the longer runs in the OS; Adrian 9 Dec 19:04: "orice test si antrenament il reglam pe
//! OS-ul nostru", the runs read Kronos's data from the OS's own disk `CYBERDATE`): `antrenare copiaza-date [sursa]`
//! copies Kronos's data (the chunks + `index.json`, the format of `date_bucati.rs`) from the stick to the own disk:
//!
//!   antrenare copiaza-date            /usb/antrenare/date -> /disk/antrenare/date
//!   antrenare copiaza-date <sursa>    <sursa> -> /disk/antrenare/date
//!
//! Writes only under `/disk/antrenare/date`, and only when `/disk` is marked `cyber.rw` (C-188: the SATA partition
//! `CYBERDATE`). Safe at any cut:
//! - the old `index.json` at the destination goes first, the new one comes last (written with the safe rewrite), so a
//!   half copy is never taken for data (`--date-reale` then reads the stick, as today);
//! - every chunk goes to `<nume>.tmp` while its SHA-256 (and the whole sequence's) is computed from the bytes read
//!   from the source; a different SHA-256 = the copy stops, nothing more is written; only a whole, right chunk is
//!   renamed into place;
//! - a chunk already at the destination with the right size and SHA-256 is kept (a cut copy resumes);
//! - at the end the destination is checked exactly as Kronos checks it at start-up (`date_bucati::check`); a failed
//!   check removes the new `index.json`.
//! Nothing at the source is changed. Nothing is deleted except this command's own `.tmp` files and the destination's
//! `index.json` it replaces.

use super::date_bucati;
use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};

/// Where the data is copied from by default (the stick, as Kronos copies it: `E:\antrenare\date\`).
pub const SOURCE: &str = "/usb/antrenare/date";
/// The only place this command writes (the own disk, `CYBERDATE`).
pub const DEST: &str = "/disk/antrenare/date";
/// Bytes read and written at a time.
const BLOCK: usize = 1 << 20;
/// Free space kept on the disk beyond the copy (at most a sixteenth of a small disk, e.g. the 38 MiB test disk).
const SPARE: u64 = 64 << 20;

const P: &str = "antrenare copiaza-date";

fn hex(d: &[u8; 32]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

fn now_ms() -> u64 {
    crate::time::since_boot_us().unwrap_or(0) / 1000
}

/// `antrenare copiaza-date [sursa]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let src = match args {
        [] => String::from(SOURCE),
        [s] if !s.starts_with("--") => String::from(s.trim_end_matches('/')),
        _ => return vec![format!("folosire: {} [sursa] (implicit {} -> {})", P, SOURCE, DEST)],
    };
    let mut rows = Vec::new();
    match copy(&src, &mut rows) {
        Ok(()) => {}
        Err(e) => rows.push(format!("{}: REFUZAT: {}", P, e)),
    }
    rows
}

/// The copy itself; `Err` = why it stopped (what was written before is said in `rows`).
fn copy(src: &str, rows: &mut Vec<String>) -> Result<(), String> {
    if src == DEST || src.starts_with("/disk") {
        return Err(format!("sursa {} e pe discul propriu; copiez doar de pe stick (sau alt dosar) pe {}", src, DEST));
    }
    if fs::vfs::same_place(src, DEST) {
        // P6-551: started from the own disk, /usb is that disk: the copy would remove its own source.
        return Err(format!("{} si {} sunt acelasi dosar (OS-ul e pornit de pe discul propriu); nimic de copiat", src, DEST));
    }
    if fs::kind("/disk/cyber.rw").is_err() {
        return Err(String::from("/disk nu are cyber.rw (discul propriu CYBERDATE nu e montat cu scriere); nimic scris"));
    }
    let ix = date_bucati::read_index(src).map_err(|e| format!("sursa: {}; nimic scris", e))?;
    if ix.partial {
        return Err(format!("sursa {}: indexul e partial; nimic scris", src));
    }
    let index_bytes = fs::read_all(&format!("{}/index.json", src)).map_err(|e| format!("sursa: index.json: {}; nimic scris", e.message()))?;
    for c in &ix.chunks {
        if c.file.is_empty() || c.file.contains('/') || c.file.contains('\\') || c.file.contains("..") {
            return Err(format!("sursa: numele bucatii `{}` nu e un nume simplu; nimic scris", c.file));
        }
    }
    let need: u64 = ix.chunks.iter().map(|c| c.symbols * ix.width).sum::<u64>() + index_bytes.len() as u64;
    rows.push(format!(
        "{}: sursa {}: {} bucati, {} simboluri ({} octeti), amprenta {}",
        P,
        src,
        ix.chunks.len(),
        ix.total,
        need,
        date_bucati::fingerprint(&ix)
    ));
    // Already there, whole and right: nothing to write.
    if fs::read_all(&format!("{}/index.json", DEST)).is_ok_and(|b| b == index_bytes) {
        if let Ok(d) = date_bucati::read_index(DEST) {
            let t0 = now_ms();
            let c = date_bucati::check(&d, None);
            if c.ok() {
                rows.push(format!(
                    "{}: DEJA PE DISC: {} are acelasi index.json si trece verificarea lui Kronos ({} octeti in {} ms); nimic scris",
                    P,
                    DEST,
                    c.bytes,
                    now_ms().saturating_sub(t0)
                ));
                return Ok(());
            }
        }
    }
    if let Ok(Some((total, free))) = fs::space("/disk") {
        let spare = SPARE.min(total / 16);
        // Chunks already in place count as free for this check (they are kept).
        if free < need.saturating_add(spare) {
            let kept: u64 = ix
                .chunks
                .iter()
                .filter(|c| fs::size(&format!("{}/{}", DEST, c.file)).is_ok_and(|s| s == c.symbols * ix.width))
                .map(|c| c.symbols * ix.width)
                .sum();
            if free.saturating_add(kept) < need.saturating_add(spare) {
                return Err(format!("pe /disk sunt liberi {} MiB, copia cere {} MiB (+{} MiB rezerva); nimic scris", free >> 20, need >> 20, spare >> 20));
            }
        }
    }
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    fs::create_dirs(DEST).map_err(|x| e(DEST, x))?;
    // The old index goes first: from here until the end a cut leaves no index, so no half copy is ever read as data.
    let dest_index = format!("{}/index.json", DEST);
    if fs::kind(&dest_index).is_ok() {
        fs::remove(&dest_index).map_err(|x| e("index.json vechi", x))?;
        fs::flush("/disk").map_err(|x| e("golirea discului", x))?;
        rows.push(format!("{}: index.json vechi de pe disc scos (pana la capat, --date-reale citeste de pe stick)", P));
    }
    let t_all = now_ms();
    let mut all = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let (mut copied, mut kept) = (0usize, 0usize);
    let mut bytes = 0u64;
    for c in &ix.chunks {
        let from = format!("{}/{}", src, c.file);
        let to = format!("{}/{}", DEST, c.file);
        let size = c.symbols * ix.width;
        match fs::size(&from) {
            Ok(s) if s == size => {}
            Ok(s) => return Err(format!("sursa {}: {} octeti, indexul cere {}; copia oprita (bucatile copiate pana aici raman, fara index)", from, s, size)),
            Err(x) => return Err(format!("sursa {}: {}; copia oprita (fara index pe disc)", from, x.message())),
        }
        // Already in place with the right size and SHA-256 (a copy cut earlier): kept, read once for the total.
        if fs::size(&to).is_ok_and(|s| s == size) {
            let mut probe = all.clone();
            if let Ok(h) = date_bucati::sha256_file(&to, Some(&mut probe)) {
                if h == c.sha256 {
                    all = probe;
                    kept += 1;
                    bytes += size;
                    continue;
                }
            }
        }
        let tmp = format!("{}.tmp", to);
        if fs::kind(&tmp).is_ok() {
            fs::remove(&tmp).map_err(|x| e(&tmp, x))?;
        }
        fs::create(&tmp, Kind::File).map_err(|x| e(&tmp, x))?;
        let t0 = now_ms();
        let mut h = Sha256::new();
        let mut at = 0u64;
        while at < size {
            let want = core::cmp::min(BLOCK as u64, size - at) as usize;
            let got = fs::read(&from, at, &mut buf[..want]).map_err(|x| e(&from, x))?;
            if got == 0 {
                let _ = fs::remove(&tmp);
                return Err(format!("{}: citire scurta la {}; copia oprita (fara index pe disc)", from, at));
            }
            h.update(&buf[..got]);
            all.update(&buf[..got]);
            match fs::write(&tmp, at, &buf[..got]) {
                Ok(n) if n == got => {}
                Ok(_) => {
                    let _ = fs::remove(&tmp);
                    return Err(format!("{}: discul nu a primit tot blocul (plin?); copia oprita (fara index pe disc)", tmp));
                }
                Err(x) => {
                    let _ = fs::remove(&tmp);
                    return Err(format!("{}: {}; copia oprita (fara index pe disc)", tmp, x.message()));
                }
            }
            at += got as u64;
        }
        let mut out = [0u8; 32];
        h.finish_into(&mut out);
        if hex(&out) != c.sha256 {
            let _ = fs::remove(&tmp);
            return Err(format!("{}: SHA-256 citit de pe sursa nu e cel din index; copia oprita (fara index pe disc)", from));
        }
        if fs::kind(&to).is_ok() {
            fs::remove(&to).map_err(|x| e(&to, x))?;
        }
        fs::rename(&tmp, &to).map_err(|x| e(&to, x))?;
        fs::flush("/disk").map_err(|x| e("golirea discului", x))?;
        let ms = now_ms().saturating_sub(t0).max(1);
        rows.push(format!("{}: {}: {} octeti copiati, SHA-256 bun ({} MB/s)", P, c.file, size, size / 1000 / ms));
        copied += 1;
        bytes += size;
    }
    let mut out = [0u8; 32];
    all.finish_into(&mut out);
    if hex(&out) != ix.sha256_tot {
        return Err(String::from("SHA-256 al intregului sir nu e cel din index; fara index pe disc"));
    }
    fs::bucati::write_safe(&dest_index, &index_bytes).map_err(|x| e("index.json nou", x))?;
    fs::flush("/disk").map_err(|x| e("golirea discului", x))?;
    let ms_copy = now_ms().saturating_sub(t_all);
    rows.push(format!(
        "{}: {} bucati copiate, {} gasite deja pe disc (acelasi SHA-256), {} octeti in {} ms; index.json scris ultimul",
        P, copied, kept, bytes, ms_copy
    ));
    // The check after: the destination exactly as Kronos checks it at start-up, read back from the disk.
    let d = match date_bucati::read_index(DEST) {
        Ok(d) => d,
        Err(x) => {
            let _ = fs::remove(&dest_index);
            return Err(format!("indexul citit inapoi: {}; index.json scos", x));
        }
    };
    let t0 = now_ms();
    let c = date_bucati::check(&d, None);
    if !c.ok() {
        let _ = fs::remove(&dest_index);
        let _ = fs::flush("/disk");
        for (f, p) in &c.wrong {
            rows.push(format!("{}: GRESIT pe disc: {}: {}", P, f, p));
        }
        return Err(String::from("datele de pe disc nu trec verificarea lui Kronos; index.json scos"));
    }
    rows.push(format!(
        "{}: GATA: {} trece verificarea lui Kronos ({} bucati, {} octeti recititi in {} ms; amprenta {}); --date-reale citeste de acum de aici",
        P,
        DEST,
        d.chunks.len(),
        c.bytes,
        now_ms().saturating_sub(t0),
        date_bucati::fingerprint(&d)
    ));
    Ok(())
}
