//! P6-TUF-95 (row 7 of the lab queue, plan steps 5.1-5.3; scenario `office-std`): the tests of Adrian's K.G.B.
//! document modules run in the OS over Rust's real `std` (std-cyber/): kgb-sheets (.xlsx / .ods / .csv, formulas
//! with ironcalc), kgb-pdf (reading, annotations, forms), kgb-docs (.docx models, PDF with typst), kgb-extract.
//! The crates are the copy in office/kgb (office/kgb/PATCH.md); their test files are K.G.B.'s, unchanged (build.rs).
//!
//! `office-std [radacina] [filtru]`: runs the tests; `office-std pastreaza <dir>`: writes through the modules an
//! invoice workbook with formulas, a .docx and a PDF from the built-in models and a stamped PDF, left on the disk;
//! `office-std verifica <dir>` (another program) reads them back. tools/after-office-std.sh reads them on Linux.
use std::sync::atomic::{AtomicU32, Ordering};

include!(concat!(env!("OUT_DIR"), "/teste.rs"));

/// getrandom's "custom" backend (uuid v4, the device keys): random bytes from the kernel (SYS_RANDOM, at most 4096
/// per call), the same source as `std`'s own `HashMap` keys.
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(dest: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    let mut done = 0;
    while done < len {
        let part = (len - done).min(4096);
        let r: i64;
        // SAFETY: SYS_RANDOM (32) fills `part` bytes of the buffer getrandom owns for this call.
        unsafe {
            std::arch::asm!("syscall", inlateout("rax") 32i64 => r, in("rdi") dest.add(done), in("rsi") part as u64,
                            in("rdx") 0u64, lateout("rcx") _, lateout("r11") _, options(nostack));
        }
        if r < 0 {
            return Err(getrandom::Error::UNSUPPORTED);
        }
        done += part;
    }
    Ok(())
}

/// `cyber_user::sync` in kgb-proba: with `std`, opening the folder and `sync_all` writes what waits for the disk.
fn sync(dir: &str) {
    if let Ok(f) = std::fs::File::open(dir) {
        let _ = f.sync_all();
    }
}

static ROOT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// What the tests use from the `tempfile` crate: a fresh folder under the root, removed when dropped.
pub mod tempfile {
    use super::*;
    use std::path::{Path, PathBuf};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    pub struct TempDir {
        path: PathBuf,
    }
    impl TempDir {
        pub fn new() -> std::io::Result<TempDir> {
            tempdir()
        }
        pub fn path(&self) -> &Path {
            &self.path
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
    pub fn tempdir() -> std::io::Result<TempDir> {
        let root = ROOT.lock().unwrap().clone();
        let path = PathBuf::from(format!("{}/t{}", root, NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(TempDir { path })
    }
}

/// `main` runs on 2 MiB (std-cyber); typst's layout and the deep XML want more, so everything runs on a thread with
/// the stack pdf-std uses.
const STACK: usize = 32 * 1024 * 1024;

fn main() {
    let code = match std::thread::Builder::new().stack_size(STACK).spawn(run) {
        Ok(h) => h.join().unwrap_or(1),
        Err(e) => {
            println!("office-std: nu pot porni firul de lucru: {}", e);
            1
        }
    };
    std::process::exit(code as i32);
}

fn run() -> i64 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, default: &'static str| args.get(i).map(String::as_str).unwrap_or(default).to_string();
    let root = arg(0, "/disk/office-std-teste");
    match root.as_str() {
        "pastreaza" => return keep(&arg(1, "/disk/office")),
        "verifica" => return check_kept(&arg(1, "/disk/office")),
        "foi" => return sheets_round_trip(&arg(1, "/disk/foi"), &arg(2, "/disk/foi-salvate")),
        _ => {}
    }
    let filter = arg(1, "");
    let (root, filter) = (root.as_str(), filter.as_str());
    *ROOT.lock().unwrap() = String::from(root);
    if let Err(e) = std::fs::create_dir_all(root) {
        println!("office-std: nu pot crea {}: {}", root, e);
        return 1;
    }
    let mut n = 0;
    let start = std::time::Instant::now();
    for (name, f) in TESTS {
        if !name.contains(filter) {
            continue;
        }
        let t0 = std::time::Instant::now();
        f();
        println!("office-std: {} ok ({} ms)", name, t0.elapsed().as_millis());
        n += 1;
    }
    let _ = std::fs::remove_dir_all(root);
    sync("/disk");
    println!("office-std: {} teste K.G.B. de documente trecute in OS, cu std ({} s)", n, start.elapsed().as_secs());
    0
}


use base64::Engine as _;
use kgb_core::modules::ModuleManager;
use kgb_core::workspace::Workspace;
use serde_json::{Value, json};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
/// What the kept .docx must hold: a value with every Romanian letter, typed into the model's fields.
const DOCX_VALUE: &str = "Țesătoria Șerban din Câmpina, înființată";

fn call(ws: &mut Workspace, mm: &ModuleManager, module: &str, cmd: &str, a: Value) -> Value {
    mm.call(ws, None, module, cmd, a).unwrap_or_else(|e| panic!("office-std: {module} {cmd}: {e}"))
}

/// The workspace with the three document modules on, as the desktop app has them.
fn workspace(dir: &str) -> (Workspace, ModuleManager) {
    let _ = std::fs::remove_dir_all(dir);
    let mut ws = Workspace::create(std::path::Path::new(dir), "Proba OS").expect("office-std: spatiul de lucru");
    let mm = ModuleManager::new(
        vec![Box::new(kgb_sheets::Sheets::new()), Box::new(kgb_docs::Docs::new()), Box::new(kgb_pdf::Pdf::new())],
        kgb_core::CORE_VERSION,
    )
    .expect("office-std: modulele");
    // Each module gets exactly the permissions its manifest asks for (the core refuses more or fewer).
    for (id, perms) in [(kgb_sheets::ID, &["files.own"][..]), (kgb_docs::ID, &["storage.own", "files.own"][..]), (kgb_pdf::ID, &["files.own"][..])] {
        let perms: Vec<String> = perms.iter().map(|p| p.to_string()).collect();
        mm.enable(&mut ws, id, &perms).expect("office-std: pornirea modulului");
    }
    (ws, mm)
}

/// Writes four files through the modules (the same commands the desktop app sends) and leaves them in `dir`.
fn keep(dir: &str) -> i64 {
    std::fs::create_dir_all(dir).expect("office-std: dosarul");
    let (mut ws, mm) = workspace("/disk/office-ws");
    let out = |name: &str| format!("{dir}/{name}");

    // 5.2: the invoice template (formulas: amounts, VAT, totals), exported as .xlsx.
    let book = call(&mut ws, &mm, kgb_sheets::ID, "use_template", json!({"template": "factura"}))["document"]["id"].clone();
    call(&mut ws, &mm, kgb_sheets::ID, "export", json!({"id": book, "dest": out("factura.xlsx"), "overwrite": true}));
    println!("office-std: foaia cu formule scrisa in {}", out("factura.xlsx"));

    // 5.1: the company card, then a .docx model and a PDF model (typst, built-in fonts) filled in.
    call(&mut ws, &mm, kgb_docs::ID, "company_save", json!({"valori": {"nume": "Kronos Global Business SRL", "cui": "RO12345678",
        "reg_com": "J22/123/2020", "adresa": "Iași, Str. Lăpușneanu 1", "telefon": "0700 000 000", "email": "office@exemplu.ro",
        "reprezentant": "Adrian Popescu", "functie_reprezentant": "administrator", "iban": "RO49AAAA1B31007593840000",
        "banca": "Banca de test"}}));
    let models = call(&mut ws, &mm, kgb_docs::ID, "models", json!({}));
    let models = models.as_array().expect("office-std: lista modelelor");
    let docx = models.iter().find(|m| m["format"] == "docx").expect("office-std: niciun model .docx").clone();
    let mut vals = serde_json::Map::new();
    for f in docx["campuri"].as_array().unwrap() {
        let name = f["camp"].as_str().unwrap();
        if !name.starts_with("firma.") {
            vals.insert(name.to_string(), json!(DOCX_VALUE));
        }
    }
    let g = call(&mut ws, &mm, kgb_docs::ID, "generate", json!({"model": docx["id"], "valori": vals, "nume": "Proba docx"}));
    call(&mut ws, &mm, kgb_docs::ID, "export", json!({"id": g["id"], "dest": out("model.docx")}));
    println!("office-std: documentul .docx din modelul {} scris in {}", docx["nume"], out("model.docx"));
    let pdf = models.iter().find(|m| m["nume"] == "Ofertă comercială (PDF)").expect("office-std: modelul ofertei").clone();
    let vals = json!({"numar": "7", "data": "16.12.2026", "client": "Școala Gimnazială „Ion Creangă” Iași",
        "obiect": "mentenanță țiglă", "valoare": "1.673,14 lei", "termen_livrare": "10 zile",
        "conditii_plata": "ordin de plată", "valabil_pana_la": "30.12.2026"});
    let g = call(&mut ws, &mm, kgb_docs::ID, "generate", json!({"model": pdf["id"], "valori": vals, "nume": "Oferta 7"}));
    call(&mut ws, &mm, kgb_docs::ID, "export", json!({"id": g["id"], "dest": out("oferta.pdf")}));
    println!("office-std: PDF-ul ofertei scris in {}", out("oferta.pdf"));

    // 5.3: a PDF from the K.G.B. test files with a real stamp annotation on every page, as a new version.
    let data = std::fs::read("/disk/kgb/testdata/etapa3/files/pdf/rotite-si-formate.pdf").expect("office-std: PDF-ul de proba");
    let id = call(&mut ws, &mm, kgb_pdf::ID, "import", json!({"name": "rotite-si-formate.pdf", "data": B64.encode(data)}))["document"]["id"].clone();
    let r = call(&mut ws, &mm, kgb_pdf::ID, "stamp_annot", json!({"id": id, "based_on": 1, "text": "APROBAT", "sub": "Proba OS",
        "culoare": "#1a237e", "opacitate": 0.6, "pozitie": "sus-dreapta", "autor": "Cyber Universe", "apply": true}));
    call(&mut ws, &mm, kgb_pdf::ID, "export", json!({"id": id, "version": r["version"], "dest": out("stampilat.pdf"), "overwrite": true}));
    println!("office-std: PDF cu stampila (adnotare) scris in {}", out("stampilat.pdf"));
    drop(ws);
    let _ = std::fs::remove_dir_all("/disk/office-ws");
    sync(dir);
    sync("/disk");
    0
}

/// P6-TUF-122 (lab row L1, plan 5.2): every `.xlsx` in `dir` opened and saved through kgb-sheets' own save path
/// (`save::apply`, which keeps the rest of the package), written to `out`, then read back and compared: every sheet's
/// values and formulas, and the package's parts that are easy to lose (`save::features`). The save needs one edit:
/// an empty cell just right of the used range of the first sheet is "cleared", which changes no content. A file the
/// module refuses is reported as refused, and nothing is written for it.
/// 0 = every readable file the same after the save, 1 = a difference, 2 = nothing to check.
fn sheets_round_trip(dir: &str, out: &str) -> i64 {
    use kgb_sheets::book::{self, Format};
    use kgb_sheets::save::{self, Edit};
    use std::collections::BTreeMap;
    // Every cell of every sheet: (sheet, row, column) -> value / formula, as text.
    fn cells(b: &book::Book) -> (BTreeMap<(String, u32, u32), String>, BTreeMap<(String, u32, u32), String>) {
        let (mut v, mut f) = (BTreeMap::new(), BTreeMap::new());
        for sh in &b.sheets {
            let (r0, c0) = sh.values.start().unwrap_or((0, 0));
            for (r, c, d) in sh.values.cells() {
                let shown = format!("{d:?}");
                if shown != "Empty" {
                    v.insert((sh.name.clone(), r as u32 + r0, c as u32 + c0), shown);
                }
            }
            let (r0, c0) = sh.formulas.start().unwrap_or((0, 0));
            for (r, c, t) in sh.formulas.cells() {
                if !t.is_empty() {
                    f.insert((sh.name.clone(), r as u32 + r0, c as u32 + c0), t.clone());
                }
            }
        }
        (v, f)
    }
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.to_lowercase().ends_with(".xlsx")).collect(),
        Err(e) => {
            println!("office-std: foi: nu pot citi {}: {}", dir, e);
            return 2;
        }
    };
    names.sort();
    if names.is_empty() {
        println!("office-std: foi: niciun .xlsx in {}", dir);
        return 2;
    }
    let _ = std::fs::create_dir_all(out);
    let (mut same, mut differ, mut refused) = (0, 0, 0);
    for name in &names {
        let data = match std::fs::read(format!("{dir}/{name}")) {
            Ok(d) => d,
            Err(e) => {
                println!("office-std: foi: {}: nu se citeste: {}", name, e);
                differ += 1;
                continue;
            }
        };
        let before = match book::read(&data, Format::Xlsx) {
            Ok(b) => b,
            Err(e) => {
                println!("office-std: foi: {}: refuzat: {}", name, e);
                refused += 1;
                continue;
            }
        };
        let first = &before.sheets[0];
        let (_, cols) = first.size();
        let edit = Edit { sheet: first.name.clone(), cell: format!("{}1", save::col_name(cols + 1)), input: String::new() };
        let outcome = match save::apply(&data, &[edit]) {
            Ok(o) => o,
            Err(e) => {
                println!("office-std: foi: {}: nu se salveaza: {}", name, e);
                differ += 1;
                continue;
            }
        };
        let path = format!("{out}/{name}");
        if let Err(e) = std::fs::write(&path, &outcome.bytes) {
            println!("office-std: foi: {}: nu pot scrie {}: {}", name, path, e);
            differ += 1;
            continue;
        }
        let saved = std::fs::read(&path).unwrap_or_default();
        let after = match book::read(&saved, Format::Xlsx) {
            Ok(b) => b,
            Err(e) => {
                println!("office-std: foi: {}: salvat, dar nu se reciteste: {}", name, e);
                differ += 1;
                continue;
            }
        };
        let (v1, f1) = cells(&before);
        let (mut v2, f2) = cells(&after);
        // The cleared cell may come back as an empty text: that is the edit itself, not a loss.
        let edited = (first.name.clone(), 0u32, cols);
        if v2.get(&edited).is_some_and(|v| v == "String(\"\")") && !v1.contains_key(&edited) {
            v2.remove(&edited);
        }
        let (p1, p2) = (save::features(&data), save::features(&saved));
        let mut lost: Vec<String> = Vec::new();
        let names1: Vec<&String> = before.sheets.iter().map(|s| &s.name).collect();
        let names2: Vec<&String> = after.sheets.iter().map(|s| &s.name).collect();
        if names1 != names2 {
            lost.push(format!("foile {:?} -> {:?}", names1, names2));
        }
        let first_diff = |a: &BTreeMap<(String, u32, u32), String>, b: &BTreeMap<(String, u32, u32), String>| {
            a.iter().find(|(k, v)| b.get(*k) != Some(*v)).map(|(k, v)| format!("{}!{}{} {:?} -> {:?}", k.0,
                save::col_name(k.2 + 1), k.1 + 1, v, b.get(k)))
                .or_else(|| b.keys().find(|k| !a.contains_key(*k)).map(|k| format!("{}!{}{} nou", k.0, save::col_name(k.2 + 1), k.1 + 1)))
        };
        if let Some(d) = first_diff(&v1, &v2) {
            lost.push(format!("valori ({} -> {} celule; {})", v1.len(), v2.len(), d));
        }
        if let Some(d) = first_diff(&f1, &f2) {
            lost.push(format!("formule ({} -> {}; {})", f1.len(), f2.len(), d));
        }
        if p1 != p2 {
            lost.push(format!("parti {:?} -> {:?}", p1, p2));
        }
        lost.extend(outcome.lost.iter().map(|l| format!("pierdut la salvare: {l}")));
        if lost.is_empty() {
            same += 1;
            println!("office-std: foi: {}: la fel dupa salvare ({} foi, {} celule, {} formule)", name, before.sheets.len(), v1.len(), f1.len());
        } else {
            differ += 1;
            println!("office-std: foi: {}: DIFERIT: {}", name, lost.join("; "));
        }
    }
    println!("office-std: foi: {} la fel, {} diferite, {} refuzate", same, differ, refused);
    sync(out);
    sync("/disk");
    if differ > 0 { 1 } else if same == 0 { 2 } else { 0 }
}

/// Reads the four files back from the disk (another program) with the modules' own strict checks.
fn check_kept(dir: &str) -> i64 {
    use std::io::Read as _;
    let read = |name: &str| std::fs::read(format!("{dir}/{name}")).unwrap_or_else(|e| panic!("office-std: {name}: {e}"));
    let mut bad = 0;
    let mut ok = |what: &str, good: bool| {
        println!("office-std: {}: {}", what, if good { "ok" } else { "GRESIT" });
        if !good {
            bad += 1;
        }
    };
    let book = read("factura.xlsx");
    ok("factura.xlsx se deschide", kgb_sheets::check_book("factura.xlsx", &book).is_ok());
    let docx = read("model.docx");
    let mut xml = String::new();
    let opened = zip::ZipArchive::new(std::io::Cursor::new(&docx[..]))
        .and_then(|mut a| a.by_name("word/document.xml").map(|mut f| f.read_to_string(&mut xml).is_ok()))
        .unwrap_or(false);
    ok("model.docx are textul scris", opened && xml.contains(DOCX_VALUE));
    let offer = read("oferta.pdf");
    ok("oferta.pdf e un PDF intreg", offer.starts_with(b"%PDF-") && kgb_pdf::check::check(&offer).code() == "intact");
    let stamped = read("stampilat.pdf");
    let stamps = (1..=4).all(|p| kgb_pdf::stamp::stamps_on(&stamped, p) == vec!["APROBAT Proba OS".to_string()]);
    ok("stampilat.pdf are stampila pe 4 pagini", stamps);
    println!("office-std: fisierele recitite de alt program: {} gresite", bad);
    if bad == 0 { 0 } else { 1 }
}
