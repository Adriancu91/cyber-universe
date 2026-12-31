//! P6-445 (C-197 note of the centre 13 Dec 08:25; Adrian's "Da la tot" 13 Dec 08:15, `PLAN-OS.md` step 1.3): Kronos's
//! start package (`S181_R0_t152_s1163_start`, 5 files) from the stick to the OS's own disk `CYBERDATE`, where
//! `--start-pachet` / `--rata-kronos` read it:
//!
//!   antrenare copiaza-pachet            /usb/antrenare/pachet -> /disk/antrenare/pachet
//!   antrenare copiaza-pachet <nume>     /usb/antrenare/pachete/<nume> -> /disk/antrenare/pachet (P6-554)
//!   antrenare copiaza-pachet <sursa>    <sursa> -> /disk/antrenare/pachet
//!
//! Writes only under `/disk/antrenare/pachet`, and only when `/disk` is marked `cyber.rw`. The package's own
//! `SHA256SUMS` is the list of what is copied and the proof of every byte (the same pattern as `copiaza-date`):
//! - the source's `SHA256SUMS` must list the four package files (`FORMAT.md`, `ferestre.bin`, `reteta.json`,
//!   `start_f32.kgr`), with plain names only, before anything is written;
//! - the destination's old `SHA256SUMS` goes first and the new one comes last, so a half copy is never taken for a
//!   package (`--start-pachet` then refuses with `LIPSESTE PACHETUL`);
//! - every file goes to `<nume>.tmp` while its SHA-256 is computed from the bytes read; a different SHA-256 = the copy
//!   stops; only a whole, right file is renamed into place; a file already there with the right SHA-256 is kept;
//! - at the end the destination is checked exactly as `antrenare pachet` checks it (sums re-read from the disk, recipe,
//!   windows, start keys); a failed check removes the new `SHA256SUMS`.
//! Nothing at the source is changed.
//!
//! P6-581 (K-C1): a package whose `SHA256SUMS` lists `index.json` brings its own sequence of data. The chunks that index
//! names and that lie next to it in the source (Kronos's `bucata_00027.bin` of `S218_kc1_t304`) are copied too, each checked
//! against the index's SHA-256 (the index itself is checked by `SHA256SUMS`), before `SHA256SUMS` is written; the others
//! (W2's 27) are left where they are, in the data folder, and found there by the training (`package_data_513`).
//!
//! P6-717 (C-216, note of 31 Dec 07:17): a chunk that the package's `SHA256SUMS` lists too (every file of the folder in
//! `SHA256SUMS`, the form `antrenare verifica-pachet` wants) is copied as a file of the package; its sum must be the same in
//! `SHA256SUMS` and in `index.json`. Before, such a package was refused ("are numele unui fisier al pachetului").
//!
//! P6-569: started from the own disk, a package that is not on that disk is taken from the stick (`/usb2`, `fs::on_stick`).
//!
//! P6-554 (C-203 point 5): several packages wait on the stick, and a row of the hub's queue names the one its training
//! needs. When that one cannot be put on the disk, another package left there loses its `SHA256SUMS` (its files stay), so
//! the training after it refuses (`LIPSESTE PACHETUL`) instead of running on the wrong recipe or seed.

use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};

/// Where the package is copied from by default (the centre puts the 5 files in `E:\antrenare\pachet\`).
pub const SOURCE: &str = "/usb/antrenare/pachet";
/// P6-554: where the packages asked for by name are (one folder each).
pub const NAMED: &str = "/usb/antrenare/pachete";
/// P6-554: what the row of a refused package starts with (read by `coada_lista::results_of`).
pub const NOT_THERE: &str = "PACHETUL CERUT NU E PE DISC";
/// The only place this command writes (= `antrenare_mini::PACHET_513_DIR`).
pub const DEST: &str = super::antrenare_mini::PACHET_513_DIR;
const BLOCK: usize = 1 << 20;
/// Free space kept on the disk beyond the copy (at most a sixteenth of a small disk).
const SPARE: u64 = 64 << 20;
const P: &str = "antrenare copiaza-pachet";
/// RO77-1: what a whole copy prints (read by the automatic list, `auto.rs`): copied and checked, or already there.
pub const DONE: &str = ": GATA: ";
pub const THERE: &str = ": DEJA PE DISC: ";
/// The package's own file names (`antrenare pachet`'s four + `index.json`): never the name of a chunk.
const FILES_OF_PACKAGE: [&str; 5] = ["FORMAT.md", "ferestre.bin", "reteta.json", "start_f32.kgr", "index.json"];

fn now_ms() -> u64 {
    crate::time::since_boot_us().unwrap_or(0) / 1000
}

fn hex(d: &[u8; 32]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

/// P6-554: a package's name: one plain folder name, as Kronos's (`S181_R0_t152_s1163_start`).
pub fn is_name(s: &str) -> bool {
    s.len() <= 64 && s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// `antrenare copiaza-pachet [nume | sursa]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let (src, name) = match args {
        [] => (fs::on_stick(SOURCE), None),
        [s] if s.starts_with('/') => (String::from(s.trim_end_matches('/')), None),
        [s] if is_name(s) => (fs::on_stick(&format!("{}/{}", NAMED, s)), Some(*s)),
        _ => return vec![format!("folosire: {} [sursa] (implicit {} -> {}; un nume = {}/<nume>)", P, SOURCE, DEST, NAMED)],
    };
    let mut rows = Vec::new();
    if let Err(e) = copy(&src, &mut rows) {
        rows.push(format!("{}: REFUZAT: {}", P, e));
        if let Some(name) = name {
            let here: Vec<String> = fs::list(&fs::on_stick(NAMED)).unwrap_or_default().into_iter().filter(|(n, k)| *k == Kind::Dir && is_name(n)).map(|(n, _)| n).collect();
            rows.push(format!("{}: {}: {}; {}; pe stick, in {}: {}", P, NOT_THERE, name, retire(), NAMED, if here.is_empty() { String::from("niciun pachet") } else { here.join(", ") }));
        }
    }
    rows
}

/// P6-554: the package asked for is not on the disk: the one that is there no longer counts as one.
fn retire() -> String {
    let sums = format!("{}/SHA256SUMS", DEST);
    if fs::kind(&sums).is_err() {
        return String::from("pe disc nu e niciun pachet intreg");
    }
    match fs::remove(&sums).and_then(|_| fs::flush("/disk")) {
        Ok(()) => String::from("SHA256SUMS al pachetului vechi de pe disc scos (--start-pachet refuza)"),
        Err(e) => format!("ATENTIE: pachetul vechi a ramas pe disc ({}: {})", sums, e.message()),
    }
}

/// Copies one file `from` -> `to` through `to.tmp`, checking its SHA-256 against `want`.
fn copy_file(from: &str, to: &str, size: u64, want: &str, buf: &mut [u8]) -> Result<(), String> {
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    let tmp = format!("{}.tmp", to);
    if fs::kind(&tmp).is_ok() {
        fs::remove(&tmp).map_err(|x| e(&tmp, x))?;
    }
    fs::create(&tmp, Kind::File).map_err(|x| e(&tmp, x))?;
    let mut h = Sha256::new();
    let mut at = 0u64;
    while at < size {
        let n = core::cmp::min(buf.len() as u64, size - at) as usize;
        let got = match fs::read(from, at, &mut buf[..n]) {
            Ok(0) => Err(format!("{}: citire scurta la {}", from, at)),
            Ok(g) => Ok(g),
            Err(x) => Err(e(from, x)),
        };
        let got = match got {
            Ok(g) => g,
            Err(m) => {
                let _ = fs::remove(&tmp);
                return Err(m);
            }
        };
        h.update(&buf[..got]);
        match fs::write(&tmp, at, &buf[..got]) {
            Ok(w) if w == got => {}
            Ok(_) => {
                let _ = fs::remove(&tmp);
                return Err(format!("{}: discul nu a primit tot blocul (plin?)", tmp));
            }
            Err(x) => {
                let _ = fs::remove(&tmp);
                return Err(e(&tmp, x));
            }
        }
        at += got as u64;
    }
    let mut out = [0u8; 32];
    h.finish_into(&mut out);
    if hex(&out) != want {
        let _ = fs::remove(&tmp);
        return Err(format!("{}: SHA-256 citit de pe sursa nu e cel din SHA256SUMS", from));
    }
    if fs::kind(to).is_ok() {
        fs::remove(to).map_err(|x| e(to, x))?;
    }
    fs::rename(&tmp, to).map_err(|x| e(to, x))?;
    fs::flush("/disk").map_err(|x| e("golirea discului", x))
}

fn copy(src: &str, rows: &mut Vec<String>) -> Result<(), String> {
    use super::antrenare_pachet as pk;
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
    let sums_bytes = fs::read_all(&format!("{}/SHA256SUMS", src)).map_err(|x| format!("sursa {}/SHA256SUMS: {}; nimic scris", src, x.message()))?;
    let list = pk::sums(core::str::from_utf8(&sums_bytes).map_err(|_| String::from("sursa: SHA256SUMS nu e text; nimic scris"))?)
        .map_err(|e| format!("sursa: {}; nimic scris", e))?;
    for f in pk::FILES {
        if !list.iter().any(|(_, n)| n == f) {
            return Err(format!("sursa: {} lipseste din SHA256SUMS; nimic scris", f));
        }
    }
    if list.iter().any(|(_, n)| n == "SHA256SUMS" || n.ends_with(".tmp")) {
        return Err(String::from("sursa: SHA256SUMS listeaza un nume nepermis; nimic scris"));
    }
    let mut sizes = Vec::new();
    for (_, n) in &list {
        let p = format!("{}/{}", src, n);
        sizes.push(fs::size(&p).map_err(|x| format!("sursa {}: {}; nimic scris", p, x.message()))?);
    }
    // P6-581: the package's own sequence: the chunks its index names that are next to it in the source.
    let mut stream: Vec<(String, u64, String)> = Vec::new();
    let mut away = 0usize;
    let mut listed = 0usize;
    if let Some((want_ix, _)) = list.iter().find(|(_, n)| n == "index.json") {
        let ib = fs::read_all(&format!("{}/index.json", src)).map_err(|x| format!("sursa index.json: {}; nimic scris", x.message()))?;
        if &super::antrenare::sha256_hex(&ib) != want_ix {
            return Err(String::from("sursa: index.json: SHA-256 nu e cel din SHA256SUMS; nimic scris"));
        }
        let ix = super::date_bucati::read_index(src).map_err(|e| format!("sursa: {}; nimic scris", e))?;
        for c in &ix.chunks {
            if c.file == "SHA256SUMS" || c.file.ends_with(".tmp") || FILES_OF_PACKAGE.contains(&c.file.as_str()) {
                return Err(format!("sursa: bucata {} are numele unui fisier al pachetului; nimic scris", c.file));
            }
            // P6-717 (C-216, the centre's note of 31 Dec 07:17 (2)): a chunk that SHA256SUMS lists is a file of the package
            // (Kronos's linia_noua_16x768: SHA256SUMS over every file, the form `antrenare verifica-pachet` wants); it is
            // copied with the others, checked by SHA256SUMS, and its sum there must be the index's.
            if let Some((want, _)) = list.iter().find(|(_, n)| n == &c.file) {
                if !want.eq_ignore_ascii_case(&c.sha256) {
                    return Err(format!("sursa: {}: suma din SHA256SUMS nu e cea din index.json; nimic scris", c.file));
                }
                match fs::size(&c.path) {
                    Ok(sz) if sz == c.symbols * ix.width => listed += 1,
                    Ok(sz) => return Err(format!("sursa: {}: {} octeti, indexul cere {}; nimic scris", c.file, sz, c.symbols * ix.width)),
                    Err(_) => return Err(format!("sursa: {}: e in SHA256SUMS, dar nu e langa pachet; nimic scris", c.file)),
                }
                continue;
            }
            match fs::size(&c.path) {
                Ok(sz) if sz == c.symbols * ix.width => stream.push((c.file.clone(), sz, c.sha256.clone())),
                Ok(sz) => return Err(format!("sursa: {}: {} octeti, indexul cere {}; nimic scris", c.file, sz, c.symbols * ix.width)),
                Err(_) => away += 1,
            }
        }
    }
    let need: u64 = sizes.iter().sum::<u64>() + stream.iter().map(|(_, s, _)| *s).sum::<u64>() + sums_bytes.len() as u64;
    rows.push(format!("{}: sursa {}: {} fisiere in SHA256SUMS, {} octeti (SHA256SUMS: SHA-256 {})", P, src, list.len(), need, super::antrenare::sha256_hex(&sums_bytes)));
    // Already there, whole and right: nothing to write.
    // P6-581: and the package's own chunks are there too (their SHA-256 is checked again by the training).
    let stream_there = stream.iter().all(|(n, sz, _)| fs::size(&format!("{}/{}", DEST, n)).is_ok_and(|d| d == *sz));
    if stream_there && fs::read_all(&format!("{}/SHA256SUMS", DEST)).is_ok_and(|b| b == sums_bytes) {
        let mut chk = Vec::new();
        let t0 = now_ms();
        if pk::check(DEST, &mut chk).is_ok() {
            rows.push(format!("{}: DEJA PE DISC: {} are acelasi SHA256SUMS si trece verificarea pachetului ({} ms); nimic scris", P, DEST, now_ms().saturating_sub(t0)));
            return Ok(());
        }
    }
    if let Ok(Some((total, free))) = fs::space("/disk") {
        let spare = SPARE.min(total / 16);
        let kept: u64 = list
            .iter()
            .zip(&sizes)
            .filter(|((_, n), s)| fs::size(&format!("{}/{}", DEST, n)).is_ok_and(|d| d == **s))
            .map(|(_, s)| *s)
            .sum::<u64>()
            + stream.iter().filter(|(n, s, _)| fs::size(&format!("{}/{}", DEST, n)).is_ok_and(|d| d == *s)).map(|(_, s, _)| *s).sum::<u64>();
        if free.saturating_add(kept) < need.saturating_add(spare) {
            return Err(format!("pe /disk sunt liberi {} MiB, copia cere {} MiB (+{} MiB rezerva); nimic scris", free >> 20, need >> 20, spare >> 20));
        }
    }
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    fs::create_dirs(DEST).map_err(|x| e(DEST, x))?;
    // The old sums go first: from here until the end a cut leaves no SHA256SUMS, so --start-pachet refuses.
    let dest_sums = format!("{}/SHA256SUMS", DEST);
    if fs::kind(&dest_sums).is_ok() {
        fs::remove(&dest_sums).map_err(|x| e("SHA256SUMS vechi", x))?;
        fs::flush("/disk").map_err(|x| e("golirea discului", x))?;
        rows.push(format!("{}: SHA256SUMS vechi de pe disc scos (pana la capat, --start-pachet refuza)", P));
    }
    let t_all = now_ms();
    let mut buf = vec![0u8; BLOCK];
    let (mut copied, mut kept, mut bytes) = (0usize, 0usize, 0u64);
    for ((want, n), size) in list.iter().zip(&sizes) {
        let from = format!("{}/{}", src, n);
        let to = format!("{}/{}", DEST, n);
        if fs::size(&to).is_ok_and(|s| s == *size) && super::date_bucati::sha256_file(&to, None).is_ok_and(|h| &h == want) {
            kept += 1;
            bytes += size;
            rows.push(format!("{}: {}: deja pe disc, acelasi SHA-256", P, n));
            continue;
        }
        let t0 = now_ms();
        copy_file(&from, &to, *size, want, &mut buf).map_err(|m| format!("{}; copia oprita (fara SHA256SUMS pe disc)", m))?;
        let ms = now_ms().saturating_sub(t0).max(1);
        rows.push(format!("{}: {}: {} octeti copiati, SHA-256 bun ({} MB/s)", P, n, size, size / 1000 / ms));
        copied += 1;
        bytes += size;
    }
    for (n, size, want) in &stream {
        let (from, to) = (format!("{}/{}", src, n), format!("{}/{}", DEST, n));
        if fs::size(&to).is_ok_and(|s| s == *size) && super::date_bucati::sha256_file(&to, None).is_ok_and(|h| &h == want) {
            rows.push(format!("{}: sirul pachetului (P6-581): {}: deja pe disc, acelasi SHA-256 ca in index.json", P, n));
            continue;
        }
        let t0 = now_ms();
        copy_file(&from, &to, *size, want, &mut buf).map_err(|m| format!("{} (sirul pachetului, SHA-256 din index.json); copia oprita (fara SHA256SUMS pe disc)", m))?;
        let ms = now_ms().saturating_sub(t0).max(1);
        rows.push(format!("{}: sirul pachetului (P6-581): {}: {} octeti copiati, SHA-256 = index.json ({} MB/s)", P, n, size, size / 1000 / ms));
    }
    if listed > 0 {
        rows.push(format!("{}: sirul pachetului (P6-717): {} bucati in SHA256SUMS, copiate cu pachetul (suma = index.json)", P, listed));
    }
    if !stream.is_empty() || away > 0 {
        rows.push(format!(
            "{}: sirul pachetului (P6-581): {} bucati langa pachet, {} cautate la antrenare in {} (index.json de acolo neatins)",
            P, stream.len(), away, super::date_bucati::DIRS.join(" / ")
        ));
    }
    fs::bucati::write_safe(&dest_sums, &sums_bytes).map_err(|x| e("SHA256SUMS nou", x))?;
    fs::flush("/disk").map_err(|x| e("golirea discului", x))?;
    rows.push(format!(
        "{}: {} fisiere copiate, {} gasite deja pe disc, {} octeti in {} ms; SHA256SUMS scris ultimul",
        P,
        copied,
        kept,
        bytes,
        now_ms().saturating_sub(t_all)
    ));
    // The check after, read back from the disk, as `antrenare pachet` does.
    let t0 = now_ms();
    let mut chk = Vec::new();
    match pk::check(DEST, &mut chk) {
        Ok(()) => {
            rows.extend(chk);
            rows.push(format!("{}: GATA: {} = PACHET BUN (recitit de pe disc in {} ms); --start-pachet / --rata-kronos citesc de acum de aici", P, DEST, now_ms().saturating_sub(t0)));
            Ok(())
        }
        Err(m) => {
            rows.extend(chk);
            let _ = fs::remove(&dest_sums);
            let _ = fs::flush("/disk");
            Err(format!("pachetul de pe disc nu trece verificarea: {}; SHA256SUMS scos", m))
        }
    }
}
