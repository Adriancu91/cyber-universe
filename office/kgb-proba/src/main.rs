//! P6-TUF-86 (scenario `kgb`): K.G.B.'s store (`kgb-store`, copied unchanged apart from office/kgb/PATCH.md) running in
//! Cyber Universe OS on top of `cyber_std`, then `kgb-core` (workspace, modules, permissions, documents...). It runs
//! their own test files (office/kgb/<crate>/tests/*.rs, the ones `cargo test` runs on a desktop; build.rs lists the
//! few left out and why) one by one, on the FAT32 disk, then writes a store that another program reads again
//! (`kgb-proba pastreaza` / `kgb-proba verifica`).
//!
//! `kgb-proba [radacina] [filtru]`: the tests' folders go under `radacina` (default /disk/kgb-teste); `filtru` runs
//! only the tests whose `file::name` contains it. A failed check stops the program with a panic (exit code 101).
#![no_std]
#![no_main]
#![feature(prelude_import)]
#![allow(internal_features)]

#[macro_use]
extern crate cyber_std as std;
#[prelude_import]
#[allow(unused_imports)]
use std::prelude::rust_2024::*;

use cyber_user::println;
use std::sync::atomic::{AtomicU32, Ordering};

cyber_user::entry!(main);
// Small blocks in a 32 MiB heap, big ones (a test builds a 64 MiB file) from the kernel. A big block freed while
// other threads run (the concurrency test) stays mapped until the program ends: harmless here.
cyber_user::heap_mare!(32 * 1024 * 1024);

include!(concat!(env!("OUT_DIR"), "/teste.rs"));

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

fn main() -> i64 {
    let mut args = cyber_user::args().skip(1);
    let root = args.next().unwrap_or("/disk/kgb-teste");
    match root {
        "pastreaza" => return keep(args.next().unwrap_or("/disk/kgb")),
        "verifica" => return check_kept(args.next().unwrap_or("/disk/kgb")),
        _ => {}
    }
    let filter = args.next().unwrap_or("");
    *ROOT.lock().unwrap() = String::from(root);
    if let Err(e) = std::fs::create_dir_all(root) {
        println!("kgb-proba: nu pot crea {}: {}", root, e);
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
        println!("kgb-proba: {} ok ({} ms)", name, t0.elapsed().as_millis());
        n += 1;
    }
    let _ = std::fs::remove_dir_all(root);
    cyber_user::sync("/disk");
    println!("kgb-proba: {} teste K.G.B. trecute in OS ({} s)", n, start.elapsed().as_secs());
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
    let mut s = Store::open(dir, Options::default()).expect("kgb-proba: deschiderea");
    for chunk in (0..50u128).collect::<Vec<_>>().chunks(10) {
        let batch = chunk
            .iter()
            .map(|&i| {
                let f = json!({"titlu": format!("Notița {i}"), "nr": i as u64, "par": i % 2 == 0});
                Write::put("notite", id(i), f.as_object().unwrap().clone())
            })
            .collect();
        s.write(batch).expect("kgb-proba: scrierea");
    }
    s.create_index("notite", "par").unwrap();
    s.write(vec![Write::delete("notite", id(7))]).unwrap();
    let r = s.compact().expect("kgb-proba: compactarea");
    println!("kgb-proba: depozit pastrat in {} (50 notite, compactat {:?})", dir, r);
    drop(s);
    cyber_user::sync(dir);
    0
}

/// Reads the store `keep` wrote (another program, so everything comes from the disk): every note, the index, the deleted one, a query.
fn check_kept(dir: &str) -> i64 {
    let s = Store::open(dir, Options::default()).expect("kgb-proba: redeschiderea");
    assert_eq!(s.count("notite"), 49, "notite vii");
    assert!(s.get("notite", id(7)).unwrap().is_none(), "notita stearsa");
    assert_eq!(s.get("notite", id(12)).unwrap().unwrap().fields["titlu"], json!("Notița 12"));
    assert_eq!(s.find_by("notite", "par", &json!(true)).unwrap().len(), 25);
    let q = Query { filter: Some(Cond::Ge { field: "nr".into(), value: json!(40) }), ..Query::default() };
    assert_eq!(s.query("notite", &q).unwrap().total, 10);
    assert!(s.recovery_report().torn_tail.is_none());
    println!("kgb-proba: depozitul recitit de alt program: 49 notite, indexul, cea stearsa, interogarea");
    0
}
