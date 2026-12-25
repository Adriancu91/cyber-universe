//! `note-r4`: the R4 exam's mark without Python — `examene/r4/program/noteaza.py` and `scurgeri.py` of the hub, with the same
//! options. The rules are all in the crate `note_r4` (user/note_r4, from the hub's `echipa-25/e25-note/note_r4`); this file
//! only gives it the disk:
//!
//!   note-r4 noteaza --dest D --raspunsuri biti.jsonl --excluse scurgeri_r4.json --iesire nota_r4.json
//!   note-r4 scurgeri --dest D --antrenare a.txt [b.jsonl c.parquet ...] [--data-surse AAAA-LL-ZZ] [--caractere N] --iesire s.json
//!
//! What it writes (the file of `--iesire`) and prints is, byte for byte, what the Python programs write and print (the
//! seconds of the `scurgeri` lines are the OS's own clock). A refusal (`REFUZ: ...`) or a Python exception (its name) is
//! printed as Python prints it on stderr, and the exit code is 1, as Python's. Beyond Python: 2 = asked wrongly, 4 = the disk.
//!
//! The training files of `scurgeri` are read in pieces (`.txt`, `.jsonl`): a file of several GB never sits whole in memory;
//! the cutting is the crate's (`TaietorTxt`, `TaietorJsonl`), the same as `scurgeri::principal`, proved identical whatever the
//! pieces (`note_r4/tests/bucati.rs`). A `.parquet` file is read whole (Python maps it in memory), up to `PARQUET_MAX`.
//! The output file is written as `<iesire>.part`, read back, then renamed: a cut run leaves no half file under the name.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cyber_user::{error_text, print, println};
use note_r4::json;
use note_r4::pyfmt::{dumps, Js};
use note_r4::scurgeri::{self, Cautare};
use note_r4::text::{TaietorJsonl, TaietorTxt};
use note_r4::{data, noteaza, Eroare};

cyber_user::entry!(main);
cyber_user::heap_mare!(4 * 1024 * 1024);

const USAGE: &str = "folosire: note-r4 noteaza --dest D --raspunsuri biti.jsonl --excluse scurgeri_r4.json --iesire nota_r4.json | note-r4 scurgeri --dest D --antrenare a.txt [b.jsonl ...] [--data-surse AAAA-LL-ZZ] [--caractere N] --iesire s.json";
/// Pieces in which the training files are read.
const PIECE: usize = 1 << 20;
/// A `.parquet` training file is read whole; past this the run stops before reading it (the OS's memory).
const PARQUET_MAX: u64 = 1 << 30;

/// Why it stopped: the exit code and the line to print.
type R<T> = Result<T, (i64, String)>;

fn disk(path: &str, e: i64) -> (i64, String) {
    (4, format!("note-r4: {}: {}", path, error_text(e)))
}

/// As Python stops: `REFUZ: ...` or the exception's name, exit code 1.
fn python(e: Eroare) -> (i64, String) {
    (1, e.mesaj())
}

/// Gives every piece of the file at `path` to `f`; `Ok(false)` = there is no such file (Python's `FileNotFoundError`).
fn read_pieces(path: &str, f: &mut dyn FnMut(&[u8]) -> Result<(), Eroare>) -> R<bool> {
    if cyber_user::stat(path) == cyber_user::E_NOT_FOUND {
        return Ok(false);
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(disk(path, fd));
    }
    let mut piece = alloc::vec![0u8; PIECE];
    let end = loop {
        let n = cyber_user::read(fd, &mut piece);
        if n <= 0 {
            break Ok(n);
        }
        if let Err(e) = f(&piece[..n as usize]) {
            break Err(python(e));
        }
    };
    cyber_user::close(fd);
    match end {
        Ok(n) if n < 0 => Err(disk(path, n)),
        Ok(_) => Ok(true),
        Err(e) => Err(e),
    }
}

/// The whole file, or None when it is not there.
fn read_all(path: &str) -> R<Option<Vec<u8>>> {
    let mut all = Vec::with_capacity(cyber_user::stat(path).max(0) as usize);
    let there = read_pieces(path, &mut |p| {
        all.extend_from_slice(p);
        Ok(())
    })?;
    Ok(there.then_some(all))
}

/// `--iesire` written as `.part`, read back, then renamed over the name (Python writes it in place).
fn write_out(path: &str, text: &str) -> R<()> {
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
    let n = cyber_user::write(fd as u64, text.as_bytes());
    cyber_user::close(fd);
    if n != text.len() as i64 {
        cyber_user::remove(&part);
        return Err(if n < 0 { disk(&part, n) } else { (4, format!("note-r4: {}: scriere incompleta (discul e plin?)", part)) });
    }
    let s = cyber_user::sync(&part);
    if s < 0 {
        cyber_user::remove(&part);
        return Err(disk(&part, s));
    }
    let back = read_all(&part).inspect_err(|_| {
        cyber_user::remove(&part);
    })?;
    if back.as_deref() != Some(text.as_bytes()) {
        cyber_user::remove(&part);
        return Err((4, format!("note-r4: {}: recitit de pe disc, nu e la fel", part)));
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
            return Err((4, format!("note-r4: {}: {}; fisierul nou, intreg si recitit, a ramas ca {}", path, error_text(n), part)));
        }
        if cyber_user::rename(&old, path) < 0 {
            return Err((4, format!("note-r4: {}: {}; fisierul dinainte e intreg in {}, cel nou in {}", path, error_text(n), old, part)));
        }
        cyber_user::remove(&part);
        return Err(disk(path, n));
    }
    if there >= 0 {
        cyber_user::remove(&old); // if it stays, the next run removes it
    }
    let dir = path.rsplit_once('/').map_or("/", |(d, _)| if d.is_empty() { "/" } else { d });
    let s = cyber_user::sync(dir);
    if s < 0 { Err(disk(dir, s)) } else { Ok(()) }
}

fn opt<'a>(a: &[&'a str], k: &str) -> Option<&'a str> {
    a.iter().position(|x| *x == k).and_then(|i| a.get(i + 1).copied())
}

fn need<'a>(a: &[&'a str], k: &str) -> R<&'a str> {
    opt(a, k).ok_or_else(|| (2, format!("eroare: lipseste {}", k)))
}

fn now_s() -> f64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms) as f64 / 1000.0
}

fn mark(a: &[&str]) -> R<String> {
    let dest = need(a, "--dest")?.trim_end_matches('/');
    let (rasp, exc, out) = (need(a, "--raspunsuri")?, need(a, "--excluse")?, need(a, "--iesire")?);
    let man = read_all(&format!("{}/MANIFEST.json", dest))?;
    let itemi = read_all(&format!("{}/{}", dest, noteaza::ITEMI))?;
    let sc = read_all(exc)?;
    let r = read_all(rasp)?;
    // `Path(--raspunsuri).name`
    let name = rasp.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let rez = noteaza::principal(&noteaza::Intrari {
        manifest: man.as_deref(),
        itemi: itemi.as_deref(),
        excluse: sc.as_deref(),
        raspunsuri: r.as_deref(),
        nume_raspunsuri: name,
    });
    match rez.iesire {
        Ok(_) => {
            if let Some(f) = &rez.fisier {
                write_out(out, f)?;
            }
            Ok(rez.ecran)
        }
        Err(e) => Err(python(e)),
    }
}

/// `scurgeri.py main`, the training files in pieces. The same steps and the same lines as `scurgeri::principal`; the lines
/// printed before a refusal stay in `screen` (Python had printed them).
fn leaks(a: &[&str], screen: &mut String) -> R<()> {
    let dest = need(a, "--dest")?.trim_end_matches('/');
    let out = need(a, "--iesire")?;
    let i = a.iter().position(|x| *x == "--antrenare").ok_or((2, String::from("eroare: lipseste --antrenare")))?;
    let training: Vec<&str> = a[i + 1..].iter().take_while(|x| !x.starts_with("--")).copied().collect();
    let date = opt(a, "--data-surse").unwrap_or(scurgeri::DATA_SURSE);
    let chars: i64 = match opt(a, "--caractere") {
        None => scurgeri::CARACTERE,
        Some(s) => s.trim().parse().map_err(|_| (2, format!("eroare: --caractere: astept un intreg, nu {}", s)))?,
    };
    let start = now_s();
    let itemi = read_all(&format!("{}/{}", dest, noteaza::ITEMI))?.ok_or((1, String::from("FileNotFoundError")))?;
    let itemi = json::citeste_jsonl(&itemi).map_err(python)?;
    let t = scurgeri::texte_examen(&itemi).map_err(python)?;
    let mut c = Cautare::nou(scurgeri::amprente_examen(&t).map_err(python)?);
    for path in &training {
        let (name, suffix) = scurgeri::nume_si_sufix(path);
        let suffix = suffix.to_lowercase();
        if suffix == ".parquet" {
            let size = cyber_user::stat(path);
            if size > PARQUET_MAX as i64 {
                return Err((4, format!("note-r4: {}: {} MiB; un .parquet se citeste intreg, cel mult {} MiB", path, size >> 20, PARQUET_MAX >> 20)));
            }
            let b = read_all(path)?.ok_or((1, String::from("FileNotFoundError")))?;
            scurgeri::bucati_parquet(&b, chars, &mut |x| c.bucata(&x)).map_err(python)?;
        } else if suffix == ".jsonl" {
            let mut tj = TaietorJsonl::nou(chars);
            let there = read_pieces(path, &mut |p| tj.adauga(p, &mut |x| c.bucata(x)))?;
            if !there {
                return Err((1, String::from("FileNotFoundError")));
            }
            tj.gata(&mut |x| c.bucata(x)).map_err(python)?;
        } else {
            let mut tt = TaietorTxt::nou(chars);
            let there = read_pieces(path, &mut |p| {
                tt.adauga(p, &mut |x| c.bucata(x));
                Ok(())
            })?;
            if !there {
                return Err((1, String::from("FileNotFoundError")));
            }
            tt.gata(&mut |x| c.bucata(x));
        }
        screen.push_str(&format!("  {}: {:.2} miliarde de caractere, {:.0} s\n", name, c.citite as f64 / 1e9, now_s() - start));
    }
    let when = data::din_iso(date).map_err(python)?;
    let mut rez = scurgeri::judeca(&itemi, &c.gasite, when).map_err(python)?;
    let find = |rez: &[(String, Js)], k: &str| rez.iter().find(|e| e.0 == k).map(|e| e.1.clone());
    let (per_part, years, left) = (find(&rez, "pe_parte"), find(&rez, "ani_scosi"), find(&rez, "potriviri_ramase_in_ce_se_noteaza"));
    rez.push((String::from("antrenare"), Js::Lista(training.iter().map(|a| Js::Text(scurgeri::cale_py(a))).collect())));
    rez.push((String::from("amprente_gasite"), Js::Lista(c.gasite.iter().map(|&h| Js::Int(h as i128)).collect())));
    let mut f = dumps(&Js::Obiect(rez), 1);
    f.push('\n');
    write_out(out, &f)?;
    if let Some(Js::Obiect(mut pp)) = per_part {
        pp.sort_by(|a, b| a.0.cmp(&b.0));
        for (part, s) in pp {
            let Js::Obiect(s) = s else { continue };
            let n = |k: &str| match s.iter().find(|e| e.0 == k) {
                Some((_, Js::Int(x))) => *x,
                _ => 0,
            };
            screen.push_str(&format!("{}: {} itemi, scoși {}, rămân {}\n", part, n("itemi"), n("scosi"), n("raman")));
        }
    }
    let years = match years {
        Some(Js::Lista(l)) if !l.is_empty() => {
            let v: Vec<String> = l.iter().map(|x| if let Js::Text(s) = x { note_r4::py::repr(s) } else { String::new() }).collect();
            format!("[{}]", v.join(", "))
        }
        _ => String::from("niciunul"),
    };
    let left = match left {
        Some(Js::Int(n)) => n,
        _ => 0,
    };
    screen.push_str(&format!("ani scoși: {}; potriviri rămase: {}\n", years, left));
    Ok(())
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let mut screen = String::new();
    let r = match args.first().copied() {
        Some("noteaza") => mark(&args).map(|s| screen = s),
        Some("scurgeri") => leaks(&args, &mut screen),
        _ => Err((2, String::from(USAGE))),
    };
    print!("{}", screen);
    match r {
        Ok(()) => 0,
        Err((code, why)) => {
            println!("{}", why);
            code
        }
    }
}
