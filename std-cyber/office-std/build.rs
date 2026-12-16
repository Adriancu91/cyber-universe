// 1. Links the program with user/user.ld, like every program in user/ (absolute path).
// 2. P6-TUF-95: turns the test files of the K.G.B. document modules (office/kgb/modules/<crate>/tests/*.rs, K.G.B.'s
//    own, unchanged) into plain functions the program runs in the OS, the same way as office/kgb-proba/build.rs:
//    `#[test]` lines are dropped, `#[ignore]`d tests are left out, the `//!` header becomes `//`, and a table of
//    (name, function) is written next to them in OUT_DIR.
//    One more change, only in the generated copy: `env!("CARGO_MANIFEST_DIR")` (the crate's folder on the computer
//    that builds) becomes the crate's folder on the test disk, `/disk/kgb/modules/<crate>`, where the scenario puts the
//    test files (`../../testdata/etapa3` -> `/disk/kgb/testdata/etapa3`, kgb-docs' `models/`).
//    No test is left out: all of them run in the OS.
use std::fmt::Write as _;

const CRATES: &[&str] = &["kgb-sheets", "kgb-pdf", "kgb-docs", "kgb-extract"];

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{dir}/../../user/user.ld");
    println!("cargo:rerun-if-changed=../../user/user.ld");
    println!("cargo:rerun-if-changed=build.rs");

    let out = std::env::var("OUT_DIR").unwrap();
    let (mut mods, mut table) = (String::new(), String::from("pub const TESTS: &[(&str, fn())] = &[\n"));
    for krate in CRATES {
        let short = krate.trim_start_matches("kgb-");
        let tests = format!("{dir}/../../office/kgb/modules/{krate}/tests");
        println!("cargo:rerun-if-changed={tests}");
        let gen_dir = format!("{out}/{short}");
        std::fs::create_dir_all(&gen_dir).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&tests).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for f in files {
            if f.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            println!("cargo:rerun-if-changed={}", f.display());
            let stem = f.file_stem().unwrap().to_str().unwrap().to_string();
            let text = std::fs::read_to_string(&f)
                .unwrap()
                .replace("env!(\"CARGO_MANIFEST_DIR\")", &format!("\"/disk/kgb/modules/{krate}\""));
            let (mut body, mut pending_test, mut ignored) = (String::new(), false, false);
            let mut attrs = String::new();
            for line in text.lines() {
                let t = line.trim();
                if t == "#[test]" {
                    pending_test = true;
                    continue;
                }
                if pending_test && t.starts_with("#[ignore") {
                    ignored = true;
                    continue;
                }
                if line.starts_with("fn ") || line.starts_with("pub fn ") {
                    let name = line.trim_start_matches("pub ").trim_start_matches("fn ").split(['(', '<']).next().unwrap().trim();
                    if pending_test && !ignored {
                        writeln!(table, "    (\"{krate}::{stem}::{name}\", t_{short}_{stem}::{name}),").unwrap();
                    }
                    body.push_str(&attrs);
                    attrs.clear();
                    if pending_test && !line.starts_with("pub ") {
                        body.push_str("pub ");
                    }
                    pending_test = false;
                    ignored = false;
                    writeln!(body, "{line}").unwrap();
                    continue;
                }
                // Attributes and doc comments right before a function wait for it.
                if line.starts_with("#[") || line.starts_with("///") {
                    writeln!(attrs, "{line}").unwrap();
                    continue;
                }
                body.push_str(&attrs);
                attrs.clear();
                if let Some(doc) = line.strip_prefix("//!") {
                    writeln!(body, "//{doc}").unwrap();
                } else {
                    writeln!(body, "{line}").unwrap();
                }
            }
            body.push_str(&attrs);
            std::fs::write(format!("{gen_dir}/{stem}.rs"), body).unwrap();
            writeln!(
                mods,
                "#[allow(unused, dead_code, unused_attributes, clippy::all)]\npub mod t_{short}_{stem} {{\n    use crate::tempfile;\n    include!(concat!(env!(\"OUT_DIR\"), \"/{short}/{stem}.rs\"));\n}}"
            )
            .unwrap();
        }
    }
    table.push_str("];\n");
    std::fs::write(format!("{out}/teste.rs"), mods + &table).unwrap();
}
