//! `desface <rationament|planificare|context|cod> <dosarul EXAMEN> <dosarul de iesire> [--texte <id-text.jsonl> | --parquet <fisier>]`:
//! the unpacked files of Kronos's new exams (what `examene/<exam>/program/construieste.py` of the hub makes), without
//! Python. The rules are in the crate `desface_examene` (user/desface_examene); this file gives it the disk.
//!
//! Stricter than the Python tool in one way: a file gets its name only if it is right. It is written as `<name>.part`,
//! its sum, lines and bytes are compared with `MANIFEST.json` (`desfacute`), it is read back from the disk, and only then
//! renamed; at any refusal or error the `.part` files are removed. A file that already exists is never replaced.
//!
//! `--texte` (context only): lines `{"id": …, "text": …}` taken out of the FineWeb-2 parquet file, for `itemi_c2.jsonl`; the
//! crate checks the sum of every document it uses. Without it only `itemi_c1.jsonl` is made.
//! `--parquet` (context only, instead of `--texte`): the FineWeb-2 parquet file itself (`test/000_00000.parquet`); its
//! SHA-256 must be the `sha256_parquet` of `c2_documente.json` (for the real exam the same as `alege_fineweb.SHA256_PARQUET`),
//! then the texts of the documents are read from it here (`desface_parquet.rs`), one group of rows at a time.
//!
//! The texts of the exams are never printed: the program's lines may end up in public reports.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use cyber_crypto::{Digest, sha2::Sha256};
use cyber_user::{error_text, println};
use desface_examene::json::{self, V};
use desface_examene::{Disc, Eroare, Rezultat, cod, context, planificare, rationament};

#[path = "../desface_parquet.rs"]
mod desface_parquet;
/// Zstandard (RFC 8878), the OS's own (the browser's), for the parquet pages: included, not copied.
#[path = "../../../pagina/src/zstd.rs"]
#[allow(dead_code)]
mod zstd;

cyber_user::entry!(main);
cyber_user::heap_mare!(4 * 1024 * 1024);

const USAGE: &str = "folosire: desface <rationament|planificare|context|cod> <dosarul EXAMEN> <dosarul de iesire> [--texte <id-text.jsonl> | --parquet <fisier>]";

/// Where the texts of C2 / C3 come from.
#[derive(Clone, Copy)]
enum Texts<'a> {
    Lines(&'a str),
    Parquet(&'a str),
}
/// Rows are written to the disk in pieces of about this size.
const PIECE: usize = 256 * 1024;

/// Why it stopped, with the program's exit code: 2 = asked wrongly, 3 = the exam is not right, 4 = the disk.
type R<T> = Result<T, (i64, String)>;

fn disk(path: &str, e: i64) -> (i64, String) {
    (4, format!("{}: {}", path, error_text(e)))
}

/// Gives every piece of the file at `path` to `f`.
fn read_pieces(path: &str, f: &mut dyn FnMut(&[u8])) -> R<()> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(disk(path, fd));
    }
    let mut piece = alloc::vec![0u8; PIECE];
    let end = loop {
        let n = cyber_user::read(fd, &mut piece);
        if n <= 0 {
            break n;
        }
        f(&piece[..n as usize]);
    };
    cyber_user::close(fd);
    if end < 0 { Err(disk(path, end)) } else { Ok(()) }
}

fn read_all(path: &str) -> R<Vec<u8>> {
    let mut all = Vec::with_capacity(cyber_user::stat(path).max(0) as usize);
    read_pieces(path, &mut |p| all.extend_from_slice(p))?;
    Ok(all)
}

/// The folder `EXAMEN/`. The crate only asks "is it there": an error of the disk is kept here, not taken for a missing file.
struct Exam<'a> {
    dir: &'a str,
    error: RefCell<Option<(i64, String)>>,
}

impl Disc for Exam<'_> {
    fn citeste(&self, name: &str) -> Option<Vec<u8>> {
        let path = format!("{}/{}", self.dir, name);
        if cyber_user::stat(&path) == cyber_user::E_NOT_FOUND {
            return None;
        }
        read_all(&path).map_err(|e| self.error.borrow_mut().get_or_insert(e).0).ok()
    }
}

/// The files being made, one after the other, each as `<name>.part` in `dir`.
struct Out<'a> {
    dir: &'a str,
    names: Vec<String>,
    fd: i64,
    waiting: Vec<u8>,
    /// The first error; after it nothing more is written (the crate has no way to be told).
    error: Option<(i64, String)>,
}

impl Out<'_> {
    fn part(&self, name: &str) -> String {
        format!("{}/{}.part", self.dir, name)
    }

    fn flush(&mut self) {
        if self.error.is_none() && !self.waiting.is_empty() {
            let n = cyber_user::write(self.fd as u64, &self.waiting);
            if n != self.waiting.len() as i64 {
                let path = self.part(self.names.last().map_or("", |n| n));
                self.error = Some(if n < 0 { disk(&path, n) } else { (4, format!("{}: scriere incompleta (discul e plin?)", path)) });
            }
        }
        self.waiting.clear();
    }

    fn close(&mut self) {
        self.flush();
        if self.fd >= 0 {
            cyber_user::close(self.fd);
            self.fd = -1;
        }
    }

    fn begin(&mut self, name: &str) {
        self.close();
        self.names.push(name.into());
        let path = self.part(name);
        cyber_user::remove(&path); // left by a run that was cut
        let made = cyber_user::create(&path, false);
        self.fd = if made < 0 { made } else { cyber_user::open(&path) };
        if self.fd < 0 {
            self.error.get_or_insert(disk(&path, self.fd));
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) {
        if self.names.last().is_none_or(|n| n != name) {
            self.begin(name);
        }
        self.waiting.extend_from_slice(bytes);
        if self.waiting.len() >= PIECE {
            self.flush();
        }
    }
}

/// What the refusal of the crate may show: one message quotes the start of a text, after `: '`.
fn without_text(e: Eroare) -> String {
    let m = e.mesaj();
    let cut = [": '", ": \""].iter().filter_map(|q| m.find(q)).min().unwrap_or(m.len());
    match e {
        Eroare::Refuz(_) => String::from(m[..cut].trim_start_matches("REFUZ: ")),
        Eroare::Python(_) => format!("fisierele examenului nu au forma asteptata ({})", &m[..cut]),
    }
}

fn exam_error(e: Eroare) -> (i64, String) {
    (3, without_text(e))
}

/// The folder where automatic reports are taken from and sent to the public hub. The kernel resolves `.` and `..`
/// (`fs::vfs::components`), so they are resolved here too: `/usb/./raport` is `/usb/raport`.
fn goes_to_the_hub(dir: &str) -> bool {
    let mut parts: Vec<&str> = Vec::new();
    for p in dir.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.get(1).is_some_and(|p| p.eq_ignore_ascii_case("raport"))
}

fn run(exam: &str, dir: &str, out_dir: &str, texts: Option<Texts>) -> R<()> {
    let names: &[&str] = match exam {
        "rationament" => &["itemi_rat.jsonl"],
        "planificare" => &["itemi_plan.jsonl"],
        "context" if texts.is_some() => &["itemi_c1.jsonl", "itemi_c2.jsonl"],
        "context" => &["itemi_c1.jsonl"],
        "cod" => &["itemi_cod.jsonl", "generare_cod.jsonl"],
        _ => return Err((2, format!("examen necunoscut: {}", exam))),
    };
    if texts.is_some() && exam != "context" {
        return Err((2, String::from("--texte merge doar la context; --parquet la fel")));
    }
    if goes_to_the_hub(out_dir) {
        return Err((2, format!("{}: de acolo rapoartele urca in hub; fisierele desfacute contin textele examenului", out_dir)));
    }
    // Everything that can refuse at once: the manifest, the files already there, the room on the disk.
    let manifest = json::citeste(&read_all(&format!("{}/MANIFEST.json", dir))?).map_err(exam_error)?;
    let mut bytes = 0;
    let (mut there, mut missing) = (None, None);
    for name in names {
        let want = manifest.cheie("desfacute").and_then(|d| d.cheie(name)).map_err(|_| (3, format!("MANIFEST.json nu are {} la `desfacute`", name)))?;
        let size = want.cheie("octeti").and_then(|o| o.intreg()).unwrap_or(0).max(0) as u64;
        bytes += size;
        let path = format!("{}/{}", out_dir, name);
        // R21-1: a rename cut right after its new entry left the name with size 0 (the whole file is still the `.part`): made again.
        if size > 0 && cyber_user::stat(&path) == 0 {
            cyber_user::remove(&path);
        }
        let first = if cyber_user::stat(&path) >= 0 { &mut there } else { &mut missing };
        first.get_or_insert(path);
    }
    match (there, missing) {
        (Some(p), None) => return Err((2, format!("{} exista deja: nu scriu peste el", p))),
        (Some(p), Some(m)) => {
            return Err((2, format!("{} exista deja, iar {} lipseste: nu scriu peste el; daca e dintr-o rulare oprita, sterge-l si ruleaza din nou", p, m)));
        }
        _ => {}
    }
    if cyber_user::stat(out_dir) == cyber_user::E_NOT_FOUND {
        let made = cyber_user::create(out_dir, true);
        if made < 0 {
            return Err(disk(out_dir, made));
        }
    }
    // A run that was cut may have left its `.part` files (up to 113 MB): their room is ours.
    for name in names {
        cyber_user::remove(&format!("{}/{}.part", out_dir, name));
    }
    if let Ok((_, free)) = cyber_user::fs_space(out_dir) {
        if free < bytes + (1 << 20) {
            return Err((4, format!("{}: {} MiB liberi, fisierele desfacute cer {} MiB", out_dir, free >> 20, (bytes >> 20) + 1)));
        }
    }
    let texts: Option<Vec<(String, String)>> = match texts {
        None => None,
        Some(Texts::Parquet(path)) => Some(from_parquet(dir, path)?),
        Some(Texts::Lines(path)) => {
            let field = |r: &V, k: &str| r.cheie(k).and_then(|v| v.text().map(String::from));
            let rows = json::citeste_jsonl(&read_all(path)?).map_err(exam_error)?;
            Some(rows.iter().map(|r| Ok((field(r, "id")?, field(r, "text")?))).collect::<Result<_, Eroare>>().map_err(exam_error)?)
        }
    };

    let source = Exam { dir, error: RefCell::new(None) };
    let mut out = Out { dir: out_dir, names: Vec::new(), fd: -1, waiting: Vec::with_capacity(2 * PIECE), error: None };
    let r = {
        let mut write = |name: &str, b: &[u8]| out.write(name, b);
        match exam {
            "rationament" => rationament::principal(&source, false, &mut write),
            "planificare" => planificare::principal(&source, false, &mut write),
            "context" => context::principal(&source, texts.as_deref(), &mut write),
            _ => cod::principal(&source, true, &mut write),
        }
    };
    for (name, ..) in &r.fisiere {
        if !out.names.contains(name) {
            out.begin(name); // a file without rows
        }
    }
    out.close();
    let done = match source.error.take().or(out.error.take()) {
        Some(e) => Err(e),
        None => keep(&out, &r, names, &manifest),
    };
    if done.is_err() {
        for name in &out.names {
            cyber_user::remove(&out.part(name));
        }
        cyber_user::sync(out_dir);
    }
    done
}

/// The SHA-256 of a whole file, in hex.
fn sum_of(path: &str) -> R<String> {
    let mut sha = Sha256::new();
    read_pieces(path, &mut |p| sha.update(p))?;
    let mut s = [0u8; 32];
    sha.finish_into(&mut s);
    Ok(s.iter().map(|b| format!("{:02x}", b)).collect())
}

/// `--parquet`: the file is checked at its sum (the one `c2_documente.json` names) before anything is read from it, then
/// the (id, text) of the documents of `c2_documente.json` are taken out of it. Only names and numbers are printed.
fn from_parquet(dir: &str, path: &str) -> R<Vec<(String, String)>> {
    let docs = json::citeste(&read_all(&format!("{}/c2_documente.json", dir))?).map_err(exam_error)?;
    let want_sum = docs.cheie("sha256_parquet").and_then(|s| s.text().map(String::from)).map_err(|_| (3, String::from("c2_documente.json nu are sha256_parquet")))?;
    let mut wanted: Vec<String> = Vec::new();
    for d in docs.cheie("documente").and_then(|l| l.lista()).map_err(exam_error)? {
        wanted.push(d.cheie("id").and_then(|i| i.text().map(String::from)).map_err(exam_error)?);
    }
    let len = cyber_user::stat(path);
    if len < 0 {
        return Err(disk(path, len));
    }
    let sum = sum_of(path)?;
    if sum != want_sum {
        return Err((3, format!("suma lui {} nu e {} (e {})", path, want_sum, sum)));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(disk(path, fd));
    }
    let mut failed: Option<(i64, String)> = None;
    let mut read_at = |at: u64, buf: &mut [u8]| -> Result<(), String> {
        if cyber_user::seek(fd, at as i64, 0) != at as i64 {
            failed = Some(disk(path, -1));
            return Err(String::from("disc"));
        }
        let mut got = 0;
        while got < buf.len() {
            let n = cyber_user::read(fd, &mut buf[got..]);
            if n <= 0 {
                failed = Some(disk(path, if n < 0 { n } else { -1 }));
                return Err(String::from("disc"));
            }
            got += n as usize;
        }
        Ok(())
    };
    let read = desface_parquet::documents(len as u64, &mut read_at, &wanted);
    cyber_user::close(fd);
    if let Some(e) = failed {
        return Err(e);
    }
    let read = read.map_err(|e| (3, format!("{}: {}", path, e)))?;
    println!("desface: parquet: {} randuri in {} grupuri, suma {}; {} din {} documente gasite", read.rows, read.groups, sum, read.found.len(), wanted.len());
    Ok(read.found)
}

/// The files made against the manifest and against the disk; the good ones get their names.
fn keep(out: &Out, r: &Rezultat, names: &[&str], manifest: &V) -> R<()> {
    // Shown even when the crate refuses below: which sum came out helps to find why.
    for (name, sum, rows, bytes) in &r.fisiere {
        println!("desface: {}: {} randuri, {} octeti, sha256 {}", name, rows, bytes, sum);
    }
    match &r.iesire {
        Ok(0) => {}
        Ok(3) => return Err((3, String::from("un fisier desfacut nu are suma din MANIFEST.json"))),
        Ok(c) => return Err((3, format!("desfacerea s-a oprit cu codul {}", c))),
        Err(e) => return Err(exam_error(e.clone())),
    }
    if r.fisiere.len() != names.len() {
        return Err((3, format!("{} fisiere desfacute, astept {}", r.fisiere.len(), names.len())));
    }
    for (name, sum, rows, bytes) in &r.fisiere {
        let want = manifest.cheie("desfacute").and_then(|d| d.cheie(name)).map_err(exam_error)?;
        let number = |k: &str, n: usize| want.cheie(k).is_err() || want.cheie(k).is_ok_and(|v| json::egal_int(n as i64, v));
        if want.cheie("sha256").and_then(|s| s.text()).ok() != Some(sum.as_str()) || !number("randuri", *rows) || !number("octeti", *bytes) {
            return Err((3, format!("{} nu are suma, randurile sau octetii din MANIFEST.json", name)));
        }
        let part = out.part(name);
        let s = cyber_user::sync(&part);
        if s < 0 {
            return Err(disk(&part, s));
        }
        let mut sha = Sha256::new();
        read_pieces(&part, &mut |p| sha.update(p))?;
        let mut back = [0u8; 32];
        sha.finish_into(&mut back);
        if back.iter().map(|b| format!("{:02x}", b)).collect::<String>() != *sum {
            return Err((4, format!("{}: recitit de pe disc, are alta suma", part)));
        }
    }
    for (i, (name, ..)) in r.fisiere.iter().enumerate() {
        let path = format!("{}/{}", out.dir, name);
        let n = cyber_user::rename(&out.part(name), &path);
        if n < 0 {
            // All or none: the files of an exam belong together.
            for (name, ..) in &r.fisiere[..i] {
                cyber_user::remove(&format!("{}/{}", out.dir, name));
            }
            return Err(disk(&path, n));
        }
    }
    let s = cyber_user::sync(out.dir);
    if s < 0 { Err(disk(out.dir, s)) } else { Ok(()) }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let (exam, dir, out, texts) = match args[..] {
        [e, d, o] if !e.starts_with('-') => (e, d, o, None),
        [e, d, o, "--texte", t] => (e, d, o, Some(Texts::Lines(t))),
        [e, d, o, "--parquet", p] => (e, d, o, Some(Texts::Parquet(p))),
        _ => {
            println!("{}", USAGE);
            return 2;
        }
    };
    let (dir, out) = (dir.trim_end_matches('/'), out.trim_end_matches('/'));
    match run(exam, dir, out, texts) {
        Ok(()) => {
            println!("desface: {}: DESFACUT in {}: sumele = MANIFEST.json, recitite de pe disc la fel", exam, out);
            0
        }
        Err((code, why)) => {
            println!("desface: {}: REFUZAT: {}", exam, why);
            code
        }
    }
}
