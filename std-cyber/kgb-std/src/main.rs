//! P6-TUF-89 step 5 (scenario `kgb-std`): the K.G.B. tests of office/kgb-proba again, but built with Rust's real
//! `std` for the OS (std-cyber/) instead of `cyber_std`, and with `zip` / `flate2` from crates.io instead of the
//! copies adapted in office/vendor. The K.G.B. crates are the same copy (office/kgb): on `target_os = "cyber"` they
//! take the branch they take on Linux, with plain `std`.
//!
//! `kgb-std [radacina] [filtru]`, `kgb-std pastreaza <dir>`, `kgb-std verifica <dir>`: as kgb-proba.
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

/// `main` runs on 2 MiB (std-cyber); deflate and the deep tests want more, so everything runs on a thread with a
/// desktop-sized stack, as in kgb-proba.
const STACK: usize = 8 * 1024 * 1024;

fn main() {
    let code = match std::thread::Builder::new().stack_size(STACK).spawn(run) {
        Ok(h) => h.join().unwrap_or(1),
        Err(e) => {
            println!("kgb-std: nu pot porni firul de lucru: {}", e);
            1
        }
    };
    std::process::exit(code as i32);
}

fn run() -> i64 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, default: &'static str| args.get(i).map(String::as_str).unwrap_or(default).to_string();
    let root = arg(0, "/disk/kgb-std-teste");
    match root.as_str() {
        "pastreaza" => return keep(&arg(1, "/disk/kgb2")),
        "verifica" => return check_kept(&arg(1, "/disk/kgb2")),
        _ => {}
    }
    let filter = arg(1, "");
    let (root, filter) = (root.as_str(), filter.as_str());
    *ROOT.lock().unwrap() = String::from(root);
    if let Err(e) = std::fs::create_dir_all(root) {
        println!("kgb-std: nu pot crea {}: {}", root, e);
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
        println!("kgb-std: {} ok ({} ms)", name, t0.elapsed().as_millis());
        n += 1;
    }
    let _ = std::fs::remove_dir_all(root);
    sync("/disk");
    println!("kgb-std: {} teste K.G.B. trecute in OS, cu std ({} s)", n, start.elapsed().as_secs());
    0
}

use kgb_store::{Cond, Options, Query, Store, Write};
use serde_json::json;

fn id(i: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(i)
}

/// Writes a small store that stays on the disk: 50 notes in batches of 10, an index, a deleted one, a compaction.
fn keep(dir: &str) -> i64 {
    let _ = std::fs::remove_dir_all(dir);
    let mut s = Store::open(dir, Options::default()).expect("kgb-std: deschiderea");
    for chunk in (0..50u128).collect::<Vec<_>>().chunks(10) {
        let batch = chunk
            .iter()
            .map(|&i| {
                let f = json!({"titlu": format!("Notița {i}"), "nr": i as u64, "par": i % 2 == 0});
                Write::put("notite", id(i), f.as_object().unwrap().clone())
            })
            .collect();
        s.write(batch).expect("kgb-std: scrierea");
    }
    s.create_index("notite", "par").unwrap();
    s.write(vec![Write::delete("notite", id(7))]).unwrap();
    let r = s.compact().expect("kgb-std: compactarea");
    println!("kgb-std: depozit pastrat in {} (50 notite, compactat {:?})", dir, r);
    drop(s);
    sync(dir);
    write_docx()
}

/// P6-TUF-87: a .docx written in the OS (zip + deflate through office/vendor), checked by kgb-write's own
/// `check_doc`, left on the disk for `unzip -t` from Linux (tools/after-kgb.sh).
const DOCX: &str = "/disk/kgb-std.docx";
const DOCX_TEXT: &str = "Contract de închiriere — Ștefan și Țuțu, 1 234,50 lei";

fn write_docx() -> i64 {
    use std::io::Write as _;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("[Content_Types].xml", o).unwrap();
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
    z.start_file("word/document.xml", o).unwrap();
    let mut body = String::new();
    for _ in 0..40 {
        body.push_str(&format!("<w:p><w:r><w:t>{DOCX_TEXT}</w:t></w:r></w:p>"));
    }
    write!(z, r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).unwrap();
    let data = z.finish().unwrap().into_inner();
    if let Err(e) = kgb_write::check_doc("proba.docx", &data) {
        println!("kgb-std: kgb-write refuza documentul scris: {}", e);
        return 1;
    }
    std::fs::write(DOCX, &data).expect("kgb-std: scrierea .docx");
    sync("/disk");
    println!("kgb-std: document .docx scris in {} ({} octeti, comprimat)", DOCX, data.len());
    0
}

/// Reads the .docx back from the disk (another program): the archive opens, the text is there, kgb-write accepts it.
fn check_docx() -> bool {
    use std::io::Read as _;
    let data = std::fs::read(DOCX).expect("kgb-std: citirea .docx");
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(&data[..])).expect("kgb-std: arhiva .docx");
    let mut xml = String::new();
    a.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml.matches(DOCX_TEXT).count() == 40 && kgb_write::check_doc("proba.docx", &data).is_ok()
}

/// Reads the store `keep` wrote (another program, so everything comes from the disk): every note, the index, the deleted one, a query.
fn check_kept(dir: &str) -> i64 {
    let s = Store::open(dir, Options::default()).expect("kgb-std: redeschiderea");
    assert_eq!(s.count("notite"), 49, "notite vii");
    assert!(s.get("notite", id(7)).unwrap().is_none(), "notita stearsa");
    assert_eq!(s.get("notite", id(12)).unwrap().unwrap().fields["titlu"], json!("Notița 12"));
    assert_eq!(s.find_by("notite", "par", &json!(true)).unwrap().len(), 25);
    let q = Query { filter: Some(Cond::Ge { field: "nr".into(), value: json!(40) }), ..Query::default() };
    assert_eq!(s.query("notite", &q).unwrap().total, 10);
    assert!(s.recovery_report().torn_tail.is_none());
    println!("kgb-std: depozitul recitit de alt program: 49 notite, indexul, cea stearsa, interogarea");
    if !check_docx() {
        println!("kgb-std: documentul .docx recitit e GRESIT");
        return 1;
    }
    println!("kgb-std: documentul .docx recitit de alt program");
    0
}
