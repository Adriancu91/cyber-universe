//! P6-476: the kernel's reports name the Cyber-GPU revision that is really linked. The only place it is written is
//! kernel/Cargo.toml (`rev = "..."`); a hand-kept constant stayed behind for three weeks (408c69c shown, 31c1349 run).
//! The build stops if the cyber-gpu dependencies are not all pinned to one revision.

use std::{env, fs, path::Path};

const REPO: &str = "github.com/Adriancu91/cyber-gpu\"";

fn main() {
    let dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let manifest = fs::read_to_string(Path::new(&dir).join("Cargo.toml")).expect("kernel/Cargo.toml");
    let mut rev: Option<&str> = None;
    for line in manifest.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(REPO)) {
        let found = line
            .split_once("rev = \"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(r, _)| r)
            .filter(|r| r.len() >= 7 && r.bytes().all(|b| b.is_ascii_hexdigit()))
            .unwrap_or_else(|| panic!("kernel/Cargo.toml: cyber-gpu dependency without rev: {line}"));
        match rev {
            Some(r) if r != found => panic!("kernel/Cargo.toml: cyber-gpu pinned to two revisions: {r} and {found}"),
            _ => rev = Some(found),
        }
    }
    let rev = rev.expect("kernel/Cargo.toml: no cyber-gpu dependency");
    println!("cargo:rustc-env=CYBER_GPU_REV={}", &rev[..7]);
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");
}
