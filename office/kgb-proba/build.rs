// 1. Links the program with user/user.ld, like every program in user/ (absolute path).
// 2. P6-TUF-86: turns the kgb-store tests (office/kgb/kgb-store/tests/*.rs, K.G.B.'s own, unchanged) into plain
//    functions the program runs in the OS: `#[test]` lines are dropped, the `//!` header becomes `//`, and a table of
//    (file, test name, function) is written next to them in OUT_DIR.
use std::fmt::Write as _;

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{dir}/../../user/user.ld");
    println!("cargo:rerun-if-changed=../../user/user.ld");

    let out = std::env::var("OUT_DIR").unwrap();
    let tests = format!("{dir}/../kgb/kgb-store/tests");
    println!("cargo:rerun-if-changed={tests}");
    let mut files: Vec<_> = std::fs::read_dir(&tests).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let (mut mods, mut table) = (String::new(), String::from("pub const TESTS: &[(&str, &str, fn())] = &[\n"));
    for f in files {
        if f.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", f.display());
        let stem = f.file_stem().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&f).unwrap();
        let (mut body, mut next_is_test) = (String::new(), false);
        for line in text.lines() {
            let t = line.trim();
            if t == "#[test]" {
                next_is_test = true;
                continue;
            }
            if next_is_test && let Some(rest) = t.strip_prefix("fn ") {
                let name = rest.split('(').next().unwrap().trim();
                writeln!(table, "    (\"{stem}\", \"{name}\", t_{stem}::{name}),").unwrap();
                next_is_test = false;
                body.push_str("pub ");
            }
            if let Some(doc) = line.strip_prefix("//!") {
                writeln!(body, "//{doc}").unwrap();
            } else {
                writeln!(body, "{line}").unwrap();
            }
        }
        std::fs::write(format!("{out}/{stem}.rs"), body).unwrap();
        writeln!(
            mods,
            "#[allow(unused, clippy::all)]\npub mod t_{stem} {{\n    use crate::tempfile;\n    include!(concat!(env!(\"OUT_DIR\"), \"/{stem}.rs\"));\n}}"
        )
        .unwrap();
    }
    table.push_str("];\n");
    std::fs::write(format!("{out}/teste.rs"), mods + &table).unwrap();
}
