//! `note-examene`: the mark of Kronos's four new exams without Python — `examene/<exam>/program/noteaza.py` of the hub
//! (RAT-1 rationament, PLAN-1 planificare, context, COD-1 cod), with the same options:
//!
//!   note-examene rationament|planificare|cod --examen E --itemi D --raspunsuri biti.jsonl [--excluse s.json] --iesire nota.json
//!   note-examene context --examen E --itemi D --raspunsuri biti.jsonl [--excluse s.json] [--iesire nota.json] [--doar-c1]
//!
//! The marking rules are all in the crate `note_examene` (user/note_examene, from the hub's `echipa-25/e25-note/note_examene`);
//! the reading of the files as Python reads them (`json.loads`, `citeste_jsonl`, SHA-256) is the crate `note_r4`'s
//! (user/note_r4). This file reads the disk, does the steps of each `main()` in Python's order and turns the JSON rows into
//! the crate's `Item` / `Raspuns`.
//!
//! What it writes (`--iesire`) and prints is, byte for byte, what the Python programs write and print. A refusal is printed
//! as Python prints it (`REFUZ: ...`), with Python's exit code: 1 (rationament, planificare, cod: `SystemExit`), 2 (context);
//! a Python exception: its name, exit code 1. Beyond Python: 2 = asked wrongly (as argparse), 4 = the disk.
//!
//! Context: the crate is from 23 Dec; `noteaza.py` of context changed on 24 Dec 15:26 (hub 4c48bf63): no `itemi_c2.jsonl`
//! = a refusal unless `--doar-c1` is asked, and then the mark says under `nenotate` why C2 / C3 are missing. That part
//! (`incarca`, `main`) is done here, the marking itself stays the crate's.
//! Context's `--examen` has a default in Python (the hub's `EXAMEN/` beside the program); the OS has no such place, so here
//! it must be given.
//!
//! Stricter than Python on broken rows only (rows that `construieste.py` never writes): a field that the exam's Python reads
//! on every row (`id`, `grup`, `conditie`, `raspuns`; `examen` at rationament and context) must be there and be text, else
//! the run stops (`KeyError` / `TypeError`) before any marking, where Python might first have refused on another row;
//! `biti` must be a number (or a numeric text), `octeti` an integer (or an integer text). `corect`, `start`, `varianta`
//! missing = false / false / 0 (the crate's rule).
//!
//! The output file is written as `<iesire>.part`, read back, then renamed: a cut run leaves no half file under the name.
//! No exam text is ever printed: only the mark and, in a refusal, ids, sums and file names.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cyber_user::{error_text, print, println};
use note_examene::pyfmt::{dumps, Js};
use note_examene::{cod, context, indexeaza, planificare, rationament, Antet, Item, Raspuns};
use note_r4::json::{self, V};
use note_r4::scurgeri::{cale_py, nume_si_sufix};
use note_r4::sha256::sha256_hex;

cyber_user::entry!(main);
cyber_user::heap_mare!(4 * 1024 * 1024);

const USAGE: &str = "folosire: note-examene rationament|planificare|cod --examen E --itemi D --raspunsuri biti.jsonl [--excluse s.json] --iesire nota.json | note-examene context --examen E --itemi D --raspunsuri biti.jsonl [--excluse s.json] [--iesire nota.json] [--doar-c1]";
const MOTIV_DOAR_C1: &str = "nenotat: cerut anume doar C1 (--doar-c1); lipsa notei NU înseamnă „fără câștig”";

/// Why it stopped: the exit code and the line to print.
type R<T> = Result<T, (i64, String)>;

fn disk(path: &str, e: i64) -> (i64, String) {
    (4, format!("note-examene: {}: {}", path, error_text(e)))
}

/// A Python exception (uncaught): its name, exit code 1.
fn exc(name: &str) -> (i64, String) {
    (1, String::from(name))
}

fn from_r4(e: note_r4::Eroare) -> (i64, String) {
    (1, e.mesaj())
}

/// The crate's stop: a refusal (`REFUZ: ...`) with the exam's exit code, or a Python exception (code 1).
fn from_exam(e: note_examene::Eroare, refusal_code: i64) -> (i64, String) {
    match e {
        note_examene::Eroare::Refuz(m) => (refusal_code, m),
        note_examene::Eroare::Python(n) => exc(n),
    }
}

fn refusal(code: i64, m: String) -> (i64, String) {
    (code, format!("REFUZ: {}", m))
}

/// The whole file, or None when it is not there (Python's `FileNotFoundError` is the caller's).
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

/// The whole file; not there = `FileNotFoundError`.
fn read(path: &str) -> R<Vec<u8>> {
    read_opt(path)?.ok_or_else(|| exc("FileNotFoundError"))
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
        return Err(if n < 0 { disk(&part, n) } else { (4, format!("note-examene: {}: scriere incompleta (discul e plin?)", part)) });
    }
    let s = cyber_user::sync(&part);
    if s < 0 {
        cyber_user::remove(&part);
        return Err(disk(&part, s));
    }
    let back = read_opt(&part).inspect_err(|_| {
        cyber_user::remove(&part);
    })?;
    if back.as_deref() != Some(text.as_bytes()) {
        cyber_user::remove(&part);
        return Err((4, format!("note-examene: {}: recitit de pe disc, nu e la fel", part)));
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
            return Err((4, format!("note-examene: {}: {}; fisierul nou, intreg si recitit, a ramas ca {}", path, error_text(n), part)));
        }
        if cyber_user::rename(&old, path) < 0 {
            return Err((4, format!("note-examene: {}: {}; fisierul dinainte e intreg in {}, cel nou in {}", path, error_text(n), old, part)));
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

/// `Path(dir) / name` as Python prints it.
fn join(dir: &str, name: &str) -> String {
    cale_py(&format!("{}/{}", dir, name))
}

// ------------------------------------------------------------------ the rows

fn text_field(r: &V, k: &str) -> R<String> {
    r.cheie(k).and_then(|v| v.text()).map(String::from).map_err(from_r4)
}

/// An optional field: missing = its default (the crate's rule); present = as Python reads it.
fn flag(r: &V, k: &str) -> bool {
    match r.cheie(k) {
        Ok(v) => v.adevarat(),
        Err(_) => false,
    }
}

fn variant(r: &V) -> R<i64> {
    match r.cheie("varianta") {
        Ok(v) => v.intreg().map_err(from_r4),
        Err(_) => Ok(0),
    }
}

/// The rows of the unpacked file as the crate's `Item`. `need_exam`: the exam's Python reads `examen` on every row.
fn items(rows: &[V], need_exam: bool) -> R<Vec<Item>> {
    let mut v = Vec::with_capacity(rows.len());
    for r in rows {
        let raspuns = text_field(r, "raspuns")?;
        v.push(Item {
            id: text_field(r, "id")?,
            grup: text_field(r, "grup")?,
            examen: if need_exam { text_field(r, "examen")? } else { text_field(r, "examen").unwrap_or_default() },
            conditie: text_field(r, "conditie")?,
            corect: flag(r, "corect"),
            start: flag(r, "start"),
            varianta: variant(r)?,
            octeti: raspuns.len(),
        });
    }
    Ok(v)
}

/// `float(x)` for a JSON value.
fn float_py(v: &V) -> R<f64> {
    match v {
        V::Int(n) => Ok(*n as f64),
        V::Bool(b) => Ok(*b as i64 as f64),
        V::Real(x) => Ok(*x),
        V::Text(s) => {
            let t = note_r4::py::strip(s).to_ascii_lowercase();
            let t = t.as_str();
            match t {
                "inf" | "+inf" | "infinity" | "+infinity" => Ok(f64::INFINITY),
                "-inf" | "-infinity" => Ok(f64::NEG_INFINITY),
                "nan" | "+nan" | "-nan" => Ok(f64::NAN),
                _ => t.parse::<f64>().map_err(|_| exc("ValueError")),
            }
        }
        _ => Err(exc("TypeError")),
    }
}

/// `int(x)` for a JSON value (an integer, or an integer text; a float with a fraction is not taken: see the top).
fn int_py(v: &V) -> R<i64> {
    match v {
        V::Int(n) => Ok(*n),
        V::Bool(b) => Ok(*b as i64),
        V::Text(s) => note_r4::py::strip(s).parse::<i64>().map_err(|_| exc("ValueError")),
        _ => Err(exc("TypeError")),
    }
}

/// The lines of `biti.jsonl`, in the file's order (the crate's `indexeaza` refuses a repeated id, with Python's text).
fn answers(rows: &[V]) -> R<Vec<Raspuns>> {
    let mut v = Vec::with_capacity(rows.len());
    for r in rows {
        v.push(Raspuns {
            id: text_field(r, "id")?,
            biti: float_py(r.cheie("biti").map_err(from_r4)?)?,
            octeti: int_py(r.cheie("octeti").map_err(from_r4)?)?,
        });
    }
    Ok(v)
}

/// `set(json.loads(...)["excluse"])` (as a list; the crate makes the set).
fn excluded(path: Option<&str>) -> R<Vec<String>> {
    let Some(p) = path else { return Ok(Vec::new()) };
    let s = json::citeste(&read(p)?).map_err(from_r4)?;
    let l = s.cheie("excluse").map_err(from_r4)?;
    match l {
        V::Lista(l) => l.iter().map(|x| x.text().map(String::from).map_err(from_r4)).collect(),
        V::Obiect(o) => Ok(o.iter().map(|e| e.0.clone()).collect()),
        V::Text(t) => Ok(t.chars().map(|c| String::from(c.encode_utf8(&mut [0; 4]))).collect()),
        _ => Err(exc("TypeError")),
    }
}

// ------------------------------------------------------------------ the four `main()`

/// rationament / planificare / cod: `main()` of their `noteaza.py` (the same steps in the three).
fn mark_sorted(exam: &str, a: &[&str]) -> R<String> {
    let (examen, itemi, rasp, out) = (need(a, "--examen")?, need(a, "--itemi")?, need(a, "--raspunsuri")?, need(a, "--iesire")?);
    let exc_path = opt(a, "--excluse");
    let desfacut = match exam {
        "rationament" => "itemi_rat.jsonl",
        "planificare" => "itemi_plan.jsonl",
        _ => "itemi_cod.jsonl",
    };
    let man = json::citeste(&read(&join(examen, "MANIFEST.json"))?).map_err(from_r4)?;
    let bytes = read(&join(itemi, desfacut))?;
    let want = man.cheie("desfacute").and_then(|d| d.cheie(desfacut)).and_then(|d| d.cheie("sha256")).map_err(from_r4)?;
    if !json::egal(want, &V::Text(sha256_hex(&bytes))) {
        return Err((1, format!("REFUZ: {} nu are suma din MANIFEST.json (rulați întâi construieste.py)", desfacut)));
    }
    let rows = json::citeste_jsonl(&bytes).map_err(from_r4)?;
    let biti = indexeaza(answers(&json::citeste_jsonl(&read(rasp)?).map_err(from_r4)?)?).map_err(|e| from_exam(e, 1))?;
    let ex = excluded(exc_path)?;
    let list = items(&rows, exam == "rationament")?;
    let antet = Antet {
        examen: man.cheie("nume").and_then(|v| v.text()).map(String::from).map_err(from_r4)?,
        sha256_itemi: want.text().map(String::from).map_err(from_r4)?,
        excluse: 0,
        raspunsuri: nume_si_sufix(rasp).0,
    };
    let text = match exam {
        "rationament" => rationament::nota_json(&list, &biti, &ex, &antet),
        "planificare" => planificare::nota_json(&list, &biti, &ex, &antet),
        _ => cod::nota_json(&list, &biti, &ex, &antet),
    }
    .map_err(|e| from_exam(e, 1))?;
    write_out(out, &text)?;
    Ok(text)
}

/// `verifica_manifest` of context: every file of `fisiere` (in `--examen`), then every unpacked file that exists.
fn check_manifest(examen: &str, itemi: &str) -> R<()> {
    let m = json::citeste(&read(&join(examen, "MANIFEST.json"))?).map_err(from_r4)?;
    for (part, dir, tail) in [("fisiere", examen, ""), ("desfacute", itemi, " (desfacute)")] {
        let V::Obiect(files) = m.cheie(part).map_err(from_r4)? else { return Err(exc("AttributeError")) };
        for (name, info) in files {
            let path = join(dir, name);
            let bytes = if tail.is_empty() {
                read(&path)?
            } else {
                match read_opt(&path)? {
                    Some(b) => b,
                    None => continue,
                }
            };
            let want = info.cheie("sha256").map_err(from_r4)?;
            if !json::egal(want, &V::Text(sha256_hex(&bytes))) {
                return Err(refusal(2, format!("{}: altă sumă decât în MANIFEST{}", name, tail)));
            }
        }
    }
    Ok(())
}

/// context: `main()` + `incarca` of its `noteaza.py` (24 Dec), the marking by the crate.
fn mark_context(a: &[&str]) -> R<String> {
    let (examen, itemi, rasp) = (need(a, "--examen")?, need(a, "--itemi")?, need(a, "--raspunsuri")?);
    let out = opt(a, "--iesire");
    let only_c1 = a.contains(&"--doar-c1");
    let ex = excluded(opt(a, "--excluse"))?;
    check_manifest(examen, itemi)?;
    let c1 = join(itemi, "itemi_c1.jsonl");
    let Some(b1) = read_opt(&c1)? else {
        return Err(refusal(2, format!("lipsește {} (pasul 2 din README)", c1)));
    };
    let mut rows = json::citeste_jsonl(&b1).map_err(from_r4)?;
    if rows.is_empty() {
        return Err(refusal(2, String::from("itemi_c1.jsonl e gol")));
    }
    if !only_c1 {
        let c2 = join(itemi, "itemi_c2.jsonl");
        let Some(b2) = read_opt(&c2)? else {
            return Err(refusal(2, format!("lipsește {}: C2 și C3 nu se pot nota. Fă-l cu pasul 2 din README (FineWeb-2) sau cere anume doar C1 cu --doar-c1", c2)));
        };
        let de_c2 = json::citeste_jsonl(&b2).map_err(from_r4)?;
        let mut any = false;
        for i in &de_c2 {
            let V::Obiect(_) = i else { return Err(exc("AttributeError")) };
            if let Ok(V::Text(e)) = i.cheie("examen") {
                if e == "C2" || e == "C3" {
                    any = true;
                    break;
                }
            }
        }
        if !any {
            return Err(refusal(2, format!("{} nu are niciun item C2 / C3", c2)));
        }
        rows.extend(de_c2);
    }
    let biti = indexeaza(answers(&json::citeste_jsonl(&read(rasp)?).map_err(from_r4)?)?).map_err(|e| from_exam(e, 2))?;
    let list = items(&rows, true)?;
    context::verifica(&list, &biti).map_err(|e| from_exam(e, 2))?;
    let set = note_examene::comun::multime(&ex);
    let mut nota = context::noteaza(&list, &biti, &set).map_err(|e| from_exam(e, 2))?;
    if only_c1 {
        if let Js::Obiect(o) = &mut nota {
            o.push((
                String::from("nenotate"),
                Js::Obiect(alloc::vec![(String::from("C2"), Js::text(MOTIV_DOAR_C1)), (String::from("C3"), Js::text(MOTIV_DOAR_C1))]),
            ));
        }
    }
    let mut text = dumps(&nota, 1);
    text.push('\n');
    if let Some(o) = out {
        write_out(o, &text)?;
    }
    Ok(text)
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let r = match args.first().copied() {
        Some(e @ ("rationament" | "planificare" | "cod")) => mark_sorted(e, &args),
        Some("context") => mark_context(&args),
        _ => Err((2, String::from(USAGE))),
    };
    match r {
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
