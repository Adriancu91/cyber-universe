// 1. Links the program with user/user.ld, like every program in user/ (absolute path).
// 2. P6-TUF-86: turns the test files of the K.G.B. crates (office/kgb/<crate>/tests/*.rs, K.G.B.'s own, unchanged)
//    into plain functions the program runs in the OS: `#[test]` lines are dropped, the `//!` header becomes `//`, and a
//    table of (name, function) is written next to them in OUT_DIR. `tests/data/` is copied along (include_str!).
//    Left out, with the reason (the same list is in office/README.md):
use std::fmt::Write as _;

/// Whole test files that cannot run in the OS.
const SKIP_FILES: &[(&str, &str, &str)] = &[
    ("kgb-core", "log", "the log subscriber (tracing-subscriber) is desktop-only; the OS has its own log"),
    ("kgb-core", "panic_log", "the same: panics go to the OS crash report"),
    ("kgb-core", "module_panic", "a panic ends the program in the OS (panic = abort), nothing to catch"),
    ("kgb-core", "identity", "the device key is sealed with Windows DPAPI only (fails on Linux too)"),
    ("kgb-core", "invites", "needs the device key (DPAPI, Windows only; fails on Linux too)"),
    ("kgb-core", "org", "needs the device key (DPAPI, Windows only; fails on Linux too)"),
    ("kgb-core", "replication", "needs the device key (DPAPI, Windows only; fails on Linux too)"),
];
/// Single tests (functions removed from the copy) and the `use` lines only they need.
const SKIP_FNS: &[(&str, &str, &str, &str)] = &[
    ("kgb-core", "documents", "a_forced_kill_during_saves_never_leaves_half_a_version", "starts the test binary again as a child process"),
    ("kgb-core", "documents", "crash_child_saves_forever", "the child process of the test above"),
    ("kgb-core", "sources", "proposed_news_feeds_are_off_and_not_back_after_delete", "the RSS reader (news) is desktop-only"),
];
const SKIP_USES: &[(&str, &str, &str)] = &[("kgb-core", "documents", "use std::process::Command;")];

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{dir}/../../user/user.ld");
    println!("cargo:rerun-if-changed=../../user/user.ld");
    println!("cargo:rerun-if-changed=build.rs");

    let out = std::env::var("OUT_DIR").unwrap();
    let (mut mods, mut table) = (String::new(), String::from("pub const TESTS: &[(&str, fn())] = &[\n"));
    for krate in ["kgb-store", "kgb-core", "kgb-calc", "kgb-contracts", "kgb-notes", "kgb-write"] {
        let short = krate.trim_start_matches("kgb-");
        let at = if matches!(krate, "kgb-store" | "kgb-core") { krate.to_string() } else { format!("modules/{krate}") };
        // The same path from office/kgb-proba and std-cyber/kgb-std (P6-TUF-89 step 5 includes this file).
        let tests = format!("{dir}/../../office/kgb/{at}/tests");
        println!("cargo:rerun-if-changed={tests}");
        let gen_dir = format!("{out}/{short}");
        std::fs::create_dir_all(&gen_dir).unwrap();
        if std::path::Path::new(&format!("{tests}/data")).is_dir() {
            std::fs::create_dir_all(format!("{gen_dir}/data")).unwrap();
            for e in std::fs::read_dir(format!("{tests}/data")).unwrap() {
                let p = e.unwrap().path();
                std::fs::copy(&p, format!("{gen_dir}/data/{}", p.file_name().unwrap().to_str().unwrap())).unwrap();
            }
        }
        let mut files: Vec<_> = std::fs::read_dir(&tests).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for f in files {
            if f.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            println!("cargo:rerun-if-changed={}", f.display());
            let stem = f.file_stem().unwrap().to_str().unwrap().to_string();
            if SKIP_FILES.iter().any(|(k, s, _)| *k == krate && *s == stem) {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            let (mut body, mut pending_test, mut ignored, mut skipping) = (String::new(), false, false, false);
            let mut attrs = String::new();
            for line in text.lines() {
                let t = line.trim();
                if skipping {
                    if line == "}" {
                        skipping = false;
                    }
                    continue;
                }
                if SKIP_USES.iter().any(|(k, s, u)| *k == krate && *s == stem && t == *u) {
                    continue;
                }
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
                    if SKIP_FNS.iter().any(|(k, s, n, _)| *k == krate && *s == stem && *n == name) {
                        // A one-line function ends here; otherwise skip to its closing brace at column 0.
                        skipping = !line.trim_end().ends_with('}');
                        attrs.clear();
                        pending_test = false;
                        ignored = false;
                        continue;
                    }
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
                // Attributes and doc comments right before a function wait for it (dropped with a skipped one).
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
