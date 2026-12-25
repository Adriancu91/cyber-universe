// Links every program with user.ld (absolute path, so it works whatever the linker's working directory).
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{dir}/user.ld");
    println!("cargo:rerun-if-changed=user.ld");
    // R20-1 (e25-revizie-os): a fingerprint of what the programs' results come from (our sources, the crate's own crates and the
    // pinned commits in Cargo.lock), so that a journal of `kronos --note-ec1` (EC1-3) is not resumed by another engine.
    let mut files = Vec::new();
    for sub in ["src", "note_ec1/src"] {
        walk(&std::path::Path::new(&dir).join(sub), &mut files);
        println!("cargo:rerun-if-changed={sub}");
    }
    files.push(std::path::Path::new(&dir).join("Cargo.lock"));
    println!("cargo:rerun-if-changed=Cargo.lock");
    files.sort();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for f in &files {
        let rel = f.strip_prefix(&dir).unwrap_or(f).to_string_lossy().into_owned();
        for b in rel.bytes().chain([0u8]).chain(std::fs::read(f).unwrap_or_default()).chain([0u8]) {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    println!("cargo:rustc-env=CYBER_USER_SRC_FNV={h:016x}");
}

fn walk(at: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(at) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
        }
    }
}
