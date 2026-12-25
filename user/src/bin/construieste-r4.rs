//! `construieste-r4 --dest D [--extractor propriu] [--al-doilea propriu]`: the R4 exam's items cut out of the PDF papers
//! without Python — `examene/r4/program/construieste.py` (1.9) of the hub, with the same options. From `D` it reads
//! `MANIFEST_R4_SURSE.json` and the PDF files of `fisiere/`, and writes into `D`, byte for byte as the Python program:
//! `text/<sha256>.txt`, `itemi_r4.jsonl`, `previzualizare.txt`, `raport_construire.json`, `MANIFEST.json`, `SHA256SUMS`,
//! and prints what its `main()` prints.
//!
//! The rules are all in the crate `construieste_r4` (user/construieste_r4, from the hub's `echipa-25/e25-note/construieste_r4`),
//! the PDF text in `pdf_text_r4` (the reader `propriu`, user/pdf_text_r4); this file only gives them the disk.
//!
//! Exit code: 0 = done; 1 = a refusal (`REFUZ: ...`) or a Python exception (its name), as Python; 3 = a limit of the crate
//! (`nesuportat: ...`: Python would have gone on another way, see the crate); 2 = asked wrongly (as argparse); 4 = the disk.
//! Stricter than Python in one way: nothing is written unless the whole run went through (Python may have written some
//! `text/` files before a refusal), and every file is written as `<name>.part`, read back, then renamed over the name.
//! `SHA256SUMS` is written last. The exam's texts are never printed: only the counts and the sums of `main()`.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use construieste_r4::{cititor_propriu, construieste::construieste, Eroare};
use cyber_user::{error_text, print, println};

cyber_user::entry!(main);
cyber_user::heap_mare!(8 * 1024 * 1024);

const USAGE: &str = "folosire: construieste-r4 --dest D [--extractor propriu] [--al-doilea propriu]";

/// Why it stopped: the exit code and the line to print.
type R<T> = Result<T, (i64, String)>;

fn disk(path: &str, e: i64) -> (i64, String) {
    (4, format!("construieste-r4: {}: {}", path, error_text(e)))
}

/// The whole file, or None when it is not there (or cannot be read: the crate then stops as Python would on a missing file).
fn read_opt(path: &str) -> R<Option<Vec<u8>>> {
    if cyber_user::stat(path) == cyber_user::E_NOT_FOUND {
        return Ok(None);
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(disk(path, fd));
    }
    let mut all = Vec::with_capacity(cyber_user::stat(path).max(0) as usize);
    let mut piece = alloc::vec![0u8; 1 << 20];
    let end = loop {
        let n = cyber_user::read(fd, &mut piece);
        if n <= 0 {
            break n;
        }
        all.extend_from_slice(&piece[..n as usize]);
    };
    cyber_user::close(fd);
    if end < 0 {
        return Err(disk(path, end));
    }
    Ok(Some(all))
}

/// One file written as `.part`, read back, then renamed over the name.
fn write_file(path: &str, bytes: &[u8]) -> R<()> {
    let (part, old) = (format!("{}.part", path), format!("{}.vechi", path));
    // a run cut between the two renames below left the file under `.vechi`: it gets its name back before anything is removed
    if cyber_user::stat(path) == cyber_user::E_NOT_FOUND && cyber_user::stat(&old) >= 0 {
        let n = cyber_user::rename(&old, path);
        if n < 0 {
            return Err(disk(&old, n));
        }
    }
    cyber_user::remove(&part);
    let made = cyber_user::create(&part, false);
    let fd = if made < 0 { made } else { cyber_user::open(&part) };
    if fd < 0 {
        return Err(disk(&part, fd));
    }
    let n = if bytes.is_empty() { 0 } else { cyber_user::write(fd as u64, bytes) };
    cyber_user::close(fd);
    if n != bytes.len() as i64 {
        cyber_user::remove(&part);
        return Err(if n < 0 { disk(&part, n) } else { (4, format!("construieste-r4: {}: scriere incompleta (discul e plin?)", part)) });
    }
    let s = cyber_user::sync(&part);
    if s < 0 {
        cyber_user::remove(&part);
        return Err(disk(&part, s));
    }
    let back = read_opt(&part).inspect_err(|_| {
        cyber_user::remove(&part);
    })?;
    if back.as_deref() != Some(bytes) {
        cyber_user::remove(&part);
        return Err((4, format!("construieste-r4: {}: recitit de pe disc, nu e la fel", part)));
    }
    let there = cyber_user::stat(path);
    if there == cyber_user::E_IS_DIR {
        cyber_user::remove(&part);
        return Err(disk(path, there));
    }
    // the OS's rename does not write over a name: the file before waits as `.vechi`, so a whole copy is on the disk at every step
    if there >= 0 {
        cyber_user::remove(&old);
        let n = cyber_user::rename(path, &old);
        if n < 0 {
            cyber_user::remove(&part);
            return Err(disk(path, n));
        }
    }
    let n = cyber_user::rename(&part, path);
    if n < 0 {
        if there < 0 {
            // no file before: the new one, whole and read back, is the only copy; it stays and its name is said
            return Err((4, format!("construieste-r4: {}: {}; fisierul nou, intreg si recitit, a ramas ca {}", path, error_text(n), part)));
        }
        if cyber_user::rename(&old, path) < 0 {
            return Err((4, format!("construieste-r4: {}: {}; fisierul dinainte e intreg in {}, cel nou in {}", path, error_text(n), old, part)));
        }
        cyber_user::remove(&part);
        return Err(disk(path, n));
    }
    if there >= 0 {
        cyber_user::remove(&old); // if it stays, the next run removes it
    }
    Ok(())
}

fn run(args: &[&str]) -> R<String> {
    let (mut dest, mut extractor, mut second) = (None, "propriu", None);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).copied();
        match (args[i], v) {
            ("--dest", Some(v)) => dest = Some(v),
            ("--extractor", Some(v)) if ["propriu", "pdftotext", "pypdf", "auto"].contains(&v) => extractor = v,
            ("--al-doilea", Some(v)) if ["pdftotext", "pypdf", "propriu"].contains(&v) => second = Some(v),
            _ => return Err((2, String::from(USAGE))),
        }
        i += 2;
    }
    let dest = dest.filter(|d| !d.is_empty()).ok_or_else(|| (2, String::from("eroare: lipseste --dest")))?.trim_end_matches('/');
    let dest = if dest.is_empty() { "/" } else { dest };
    // the crate asks for files by their path inside --dest; a disk error is kept and reported instead of the crate's result
    let mut disk_error: Option<(i64, String)> = None;
    let mut read = |rel: &str| -> Option<Vec<u8>> {
        match read_opt(&format!("{}/{}", dest, rel)) {
            Ok(b) => b,
            Err(e) => {
                disk_error.get_or_insert(e);
                None
            }
        }
    };
    let r = construieste(&mut read, &cititor_propriu, extractor, second);
    if let Some(e) = disk_error {
        return Err(e);
    }
    let r = match r {
        Ok(r) => r,
        Err(Eroare::Refuz(m)) => return Err((1, m)),
        Err(Eroare::Python(n)) => return Err((1, String::from(n))),
        Err(Eroare::Nesuportat(m)) => return Err((3, format!("nesuportat: {}", m))),
    };
    let text_dir = format!("{}/text", dest);
    if cyber_user::stat(&text_dir) == cyber_user::E_NOT_FOUND {
        let n = cyber_user::create(&text_dir, true);
        if n < 0 {
            return Err(disk(&text_dir, n));
        }
    }
    // in the crate's order (Python's), SHA256SUMS last whatever that order is
    let (sums, rest): (Vec<_>, Vec<_>) = r.fisiere.iter().partition(|f| f.0 == "SHA256SUMS");
    for (rel, bytes) in rest.into_iter().chain(sums) {
        write_file(&format!("{}/{}", dest, rel), bytes)?;
    }
    let s = cyber_user::sync(dest);
    if s < 0 {
        return Err(disk(dest, s));
    }
    Ok(r.ecran)
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    match run(&args) {
        Ok(screen) => {
            print!("{}", screen);
            0
        }
        Err((code, why)) => {
            println!("{}", why);
            code
        }
    }
}
