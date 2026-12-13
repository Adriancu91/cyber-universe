//! P6-381 (C-183 O1, pasul 2a; cyber-gpu `9b09997`, note `C-183_A0_pachetul-kronos`; hub `integrare/kronos/PACHET_OS.md`):
//! `antrenare pachet <dosar>` — checks a Kronos start package (`S160_A_t38_s1163_start\` and the like, copied by Adrian
//! onto the OS's data partition, C-184) before any run uses it. Read only, on the processor; nothing touches the board.
//! 1. `SHA256SUMS`: every file it lists is read in blocks and hashed (SHA-256); the four package files
//!    (`FORMAT.md`, `ferestre.bin`, `reteta.json`, `start_f32.kgr`) must all be listed and match;
//! 2. `reteta.json` → `comanda_windows` → `KronosArgs::from_command` → `RunConfig::from_kronos` (as `antrenare reteta`);
//! 3. `ferestre.bin` (KFE1) parses and belongs to this recipe (`check_windows`);
//! 4. `start_f32.kgr`: only its key area is read; `arhitectura` = `kronos_gpt`, `fel` = `f32`, the `kronos.*` keys the
//!    examination tool needs, `sursa`, and the shape keys (`n_straturi`, `n_capete`, `n_emb`, `context`) = the recipe's.
//! The verdict is `PACHET BUN` or `REFUZAT: <why>`. `antrenare pachet --proba <dosar>` writes a small package of the same
//! form there (the T433 recipe fixture, a one-step window list, a start file with keys only) and checks that it is
//! accepted and that a changed byte, a missing sum, another recipe's window list and a start of another shape are refused;
//! at the end the good package is written back (P6-445: the folder is left holding a package that passes).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use gpu_compute::card::KeyValue;
use gpu_compute::kfe1::Windows;
use gpu_compute::kgr1::{self, OwnedValue};
use gpu_compute::run_loop::{KronosArgs, RunConfig};

const USAGE: &str = "folosire: antrenare pachet <dosar> | antrenare pachet --proba <dosar>   (verifica pachetul de pornire Kronos: sumele SHA-256, reteta, ferestrele, cheile startului; doar citire, pe procesor)";

/// The files every start package has (hub `integrare/kronos/PACHET_OS.md`).
pub(super) const FILES: [&str; 4] = ["FORMAT.md", "ferestre.bin", "reteta.json", "start_f32.kgr"];
/// How much of `start_f32.kgr` is read for its keys (the key area of the real file is at most a few MB: settings,
/// vocabulary, tensor order).
pub(super) const KEY_AREA: u64 = 64 << 20;

pub fn command(args: &[&str]) -> Vec<String> {
    match args {
        ["--proba", d] if d.starts_with('/') => proba(d),
        [d] if d.starts_with('/') => {
            let mut out = Vec::new();
            match check(d, &mut out) {
                Ok(()) => out.push(format!("antrenare pachet: {}: PACHET BUN", d)),
                Err(e) => out.push(format!("antrenare pachet: {}: REFUZAT: {}", d, e)),
            }
            out
        }
        _ => alloc::vec![String::from(USAGE)],
    }
}

/// `SHA256SUMS` lines: `<64 hex>  <name>` (two spaces, or space + `*` for binary mode, as `sha256sum` writes).
pub(super) fn sums(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for l in text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()) {
        let (h, rest) = l.split_at(l.find(' ').ok_or_else(|| format!("SHA256SUMS: rand fara nume: {}", l))?);
        let name = rest.strip_prefix(" *").or_else(|| rest.strip_prefix("  ")).ok_or_else(|| format!("SHA256SUMS: rand stricat: {}", l))?;
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("SHA256SUMS: suma stricata la {}", name));
        }
        // Only plain names inside the package folder.
        if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err(format!("SHA256SUMS: nume nepermis: {}", name));
        }
        out.push((h.to_ascii_lowercase(), String::from(name)));
    }
    Ok(out)
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    crate::fs::read_all(path).map_err(|e| format!("nu pot citi {}: {}", path, e.message()))
}

pub(super) fn check(d: &str, out: &mut Vec<String>) -> Result<(), String> {
    // 1. The sums.
    let list = sums(core::str::from_utf8(&read(&format!("{}/SHA256SUMS", d))?).map_err(|_| String::from("SHA256SUMS nu e text"))?)?;
    for f in FILES {
        if !list.iter().any(|(_, n)| n == f) {
            return Err(format!("{} lipseste din SHA256SUMS", f));
        }
    }
    let mut bytes = 0u64;
    for (want, name) in &list {
        let p = format!("{}/{}", d, name);
        let got = super::date_bucati::sha256_file(&p, None)?;
        if &got != want {
            return Err(format!("{}: suma SHA-256 diferita (asteptat {}…, gasit {}…)", name, &want[..12], &got[..12]));
        }
        bytes += crate::fs::size(&p).unwrap_or(0);
    }
    out.push(format!("antrenare pachet: sumele SHA-256: {} fisiere la fel ca in SHA256SUMS ({} octeti)", list.len(), bytes));
    // 2. The recipe.
    let r = read(&format!("{}/reteta.json", d))?;
    let json = core::str::from_utf8(&r).map_err(|_| String::from("reteta.json nu e text UTF-8"))?;
    let a = KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("reteta.json: {}", e))?;
    let c = RunConfig::from_kronos(&a);
    out.push(format!(
        "antrenare pachet: reteta {}: buget {} s, bucati {} s (K = {}), adunare {}, lot {}, context {}; modelul {} straturi, {} capete, E {}",
        a.reteta,
        c.budget_s,
        c.patch_s,
        a.k_bucata(),
        c.micro,
        c.batch,
        c.ctx,
        a.straturi,
        a.capete,
        a.n_emb
    ));
    // 3. The window list.
    let w = Windows::parse(&read(&format!("{}/ferestre.bin", d))?).map_err(|e| format!("ferestre.bin: {}", e))?;
    a.check_windows(&w).map_err(|e| format!("ferestre.bin: {}", e))?;
    out.push(format!("antrenare pachet: ferestre.bin: {} pasi, {} ferestre, {} grupe = ale retetei", w.steps, w.len(), w.groups.len()));
    // 4. The start's keys.
    let p = format!("{}/start_f32.kgr", d);
    let size = crate::fs::size(&p).map_err(|e| format!("{}: {}", p, e.message()))?;
    let mut head = alloc::vec![0u8; size.min(KEY_AREA) as usize];
    let got = crate::fs::read(&p, 0, &mut head).map_err(|e| format!("{}: {}", p, e.message()))?;
    head.truncate(got);
    let keys = kgr1::read_keys(&head).map_err(|e| format!("start_f32.kgr: {}", e))?;
    let get = |k: &str| keys.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let text_is = |k: &str, want: &str| matches!(get(k), Some(OwnedValue::Text(t)) if t == want);
    if !text_is("arhitectura", "kronos_gpt") || !text_is("fel", "f32") {
        return Err(String::from("start_f32.kgr: nu e un model kronos_gpt F32"));
    }
    for k in kgr1::KRONOS_BACK_KEYS.iter().chain(["sursa"].iter()) {
        if !matches!(get(k), Some(OwnedValue::Text(_))) {
            return Err(format!("start_f32.kgr: lipseste cheia {}", k));
        }
    }
    for (k, want) in [("n_straturi", a.straturi), ("n_capete", a.capete), ("n_emb", a.n_emb), ("context", a.context)] {
        if get(k) != Some(&OwnedValue::Int(want as i64)) {
            return Err(format!("start_f32.kgr: {} diferit de reteta ({})", k, want));
        }
    }
    let vocab = match get("vocabular") {
        Some(OwnedValue::Int(v)) if *v > 0 => *v,
        _ => return Err(String::from("start_f32.kgr: lipseste vocabularul")),
    };
    out.push(format!(
        "antrenare pachet: start_f32.kgr: {} chei, kronos_gpt F32, forma retetei, vocabular {}, {} octeti",
        keys.len(),
        vocab,
        size
    ));
    Ok(())
}

/// A start file with the keys of a model of this shape and no tensors (the check reads only the key area).
pub(super) fn start_keys_only(layers: u64, heads: u64, n_emb: u64, ctx: u64, vocab: i64) -> Vec<u8> {
    let kv: Vec<(&str, KeyValue)> = alloc::vec![
        ("arhitectura", KeyValue::Text("kronos_gpt")),
        ("fel", KeyValue::Text("f32")),
        ("sursa", KeyValue::Text("proba pachet (OS)")),
        ("n_straturi", KeyValue::Int(layers as i64)),
        ("n_capete", KeyValue::Int(heads as i64)),
        ("n_emb", KeyValue::Int(n_emb as i64)),
        ("context", KeyValue::Int(ctx as i64)),
        ("vocabular", KeyValue::Int(vocab)),
        ("kronos.setari", KeyValue::Text("{}")),
        ("kronos.vocabular", KeyValue::Text("[]")),
        ("kronos.ordine", KeyValue::Text("[]")),
    ];
    kgr1::header_f32(&kv, &[])
}

fn write(d: &str, name: &str, b: &[u8]) -> Result<(), String> {
    let p = format!("{}/{}", d, name);
    crate::fs::bucati::write_safe(&p, b).map_err(|e| format!("{}: {}", p, e.message()))
}

pub(super) fn write_package(d: &str, files: &[(&str, Vec<u8>)], sums_of: &[&str]) -> Result<(), String> {
    let mut s = String::new();
    for (n, b) in files {
        write(d, n, b)?;
        if sums_of.contains(n) {
            s.push_str(&format!("{}  {}\n", super::antrenare::sha256_hex(b), n));
        }
    }
    write(d, "SHA256SUMS", s.as_bytes())
}

fn proba(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    match crate::fs::create(d, crate::fs::Kind::Dir) {
        Ok(()) | Err(crate::fs::FsError::AlreadyExists) => {}
        Err(e) => return alloc::vec![format!("antrenare pachet: proba: PICA: {}: {}", d, e.message())],
    }
    let a = match super::antrenare_reteta::comanda_windows(super::antrenare_reteta::FIXTURE)
        .and_then(|c| KronosArgs::from_command(c).map_err(|e| format!("{}", e)))
    {
        Ok(a) => a,
        Err(e) => return alloc::vec![format!("antrenare pachet: proba: PICA: fixtura: {}", e)],
    };
    let good = || -> Vec<(&'static str, Vec<u8>)> {
        alloc::vec![
            ("FORMAT.md", Vec::from(&b"KFE1: vezi PACHET_OS.md\n"[..])),
            ("ferestre.bin", super::antrenare_reteta::kfe1(a.adunare as u32, a.lot as u32, a.context as u32, a.k_bucata() as u32)),
            ("reteta.json", Vec::from(super::antrenare_reteta::FIXTURE.as_bytes())),
            ("start_f32.kgr", start_keys_only(a.straturi, a.capete, a.n_emb, a.context, 32000)),
        ]
    };
    let mut bad = 0usize;
    // The good package.
    let r = write_package(d, &good(), &FILES).map(|_| {
        let mut rows = Vec::new();
        (check(d, &mut rows), rows)
    });
    match r {
        Ok((Ok(()), rows)) => {
            out.extend(rows);
            out.push(String::from("antrenare pachet: proba: pachetul bun PRIMIT"));
        }
        Ok((Err(e), _)) | Err(e) => {
            bad += 1;
            out.push(format!("antrenare pachet: proba: pachetul bun REFUZAT: {}", e));
        }
    }
    // Packages that must be refused: the expected word in the reason.
    let mut refused = 0usize;
    let cases: [(&str, &str); 4] = [("un octet schimbat", "suma SHA-256 diferita"), ("o suma lipsa", "lipseste din SHA256SUMS"), ("ferestrele altei retete", "ferestre.bin"), ("startul altei forme", "diferit de reteta")];
    for (i, (what, why)) in cases.iter().enumerate() {
        let mut files = good();
        let mut listed: Vec<&str> = FILES.to_vec();
        match i {
            0 => {}
            1 => listed.retain(|n| *n != "start_f32.kgr"),
            2 => files[1].1 = super::antrenare_reteta::kfe1(a.adunare as u32, a.lot as u32 / 2, a.context as u32, a.k_bucata() as u32),
            _ => files[3].1 = start_keys_only(a.straturi + 1, a.capete, a.n_emb, a.context, 32000),
        }
        let res = write_package(d, &files, &listed).and_then(|_| {
            if i == 0 {
                // One byte of the window list changed after the sums were written.
                let mut f = files[1].1.clone();
                let at = f.len() - 1;
                f[at] ^= 1;
                write(d, "ferestre.bin", &f)?;
            }
            let mut rows = Vec::new();
            Ok(check(d, &mut rows))
        });
        match res {
            Ok(Err(e)) if e.contains(why) => {
                refused += 1;
                out.push(format!("antrenare pachet: proba: {} -> REFUZAT ({})", what, e));
            }
            Ok(Err(e)) => out.push(format!("antrenare pachet: proba: {} -> refuzat din alt motiv: {}", what, e)),
            Ok(Ok(())) => out.push(format!("antrenare pachet: proba: {} -> PRIMIT (gresit)", what)),
            Err(e) => out.push(format!("antrenare pachet: proba: {} -> nu s-a scris: {}", what, e)),
        }
    }
    if refused != cases.len() {
        bad += 1;
    }
    out.push(format!("antrenare pachet: proba: pachete stricate refuzate {} din {}", refused, cases.len()));
    // P6-445: the folder is left holding the good package again (the source of the `copiaza-pachet` test).
    match write_package(d, &good(), &FILES) {
        Ok(()) => out.push(String::from("antrenare pachet: proba: pachetul bun scris la loc")),
        Err(e) => {
            bad += 1;
            out.push(format!("antrenare pachet: proba: pachetul bun nu s-a scris la loc: {}", e));
        }
    }
    out.push(String::from(if bad == 0 { "antrenare pachet: proba: TRECE" } else { "antrenare pachet: proba: PICA" }));
    out
}
