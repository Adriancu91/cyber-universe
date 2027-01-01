//! Echipa 25, runda nouă (hub `echipa-25/e25-integrator/legari/verifica-pachet/`): `antrenare verifica-pachet` — is this
//! package folder good for a night? The same judgement as `verifica_noapte` of `e25-pachete` (hub
//! `echipa-25/e25-pachete/FORMAT.md` §34, `pachet_kronos::noapte`), here in the OS, before a night, without Python or Windows:
//!
//!   antrenare verifica-pachet                      /disk/antrenare/pachet (the package the night reads)
//!   antrenare verifica-pachet <nume>               /usb/antrenare/pachete/<nume> (as `copiaza-pachet <nume>`)
//!   antrenare verifica-pachet <dosar>              any folder
//!   ... [--minute M] [--forma LxE]                 what the night expects (e.g. --minute 304 --forma 12x768)
//!   ... [--start SHA] [--ferestre SHA] [--pasi N] [--vocabular V]
//!                                                  the decided pair, the row's steps, the board's vocabulary (default
//!                                                  16384, as `verifica_noapte`; 0 = not asked)
//!   ... [--reteta 0|1]                             P6-739: the recipe the night row needs (default 1, with `--faza-bucati`;
//!                                                  0 = the row without patches, with `--adunare-fara-acc`: recipe 0, K 1)
//!
//! Read only, on the processor. This file only READS the folder: every file's SHA-256 is computed here block by block (the
//! start, ~392 MB, is never held whole in memory), and so is the count of non-finite F32 numbers in the start's data; the
//! small files (`SHA256SUMS`, `ferestre.bin`, `reteta.json`, `index.json`) and the start's head are read whole. All the
//! rules live in `pachet_kronos::noapte::verifica`, unchanged:
//! 1. `SHA256SUMS` covers every file of the folder and nothing more, each sum = the computed one, no sub-folders;
//! 2. `index.json` <-> `ferestre.bin` (no window outside the sequence);
//! 3. `reteta.json` (the command the OS reads = the one made from `argumente`, the phases, KFE1's head, `pe_grupe`, sums);
//! 4. the start: KGR1 `kronos_gpt` F32, the OS's keys, the shape = the recipe's, the size = head + 4 x parameters, 0 NaN.
//! One line per good check, one per warning (`ATENTIE`, still good), one per refusal, then `BUN` or `REFUZAT: <n> motive`.
//! The reading and the judgement are shared with `antrenare aduna-pachet` (`read_folder`, `judge`, `option`). The library's words are printed
//! without the Romanian diacritics (the console's font), nothing else changed.

use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};
use pachet_kronos::kgr::Kgr;
use pachet_kronos::noapte::{self, Asteptari, Fisier, Intrare, Raport};

const P: &str = "antrenare verifica-pachet";
const BLOCK: usize = 1 << 20;
/// The start's head is read in growing parts up to this (the same bound as `verifica_noapte`).
const HEAD_MAX: u64 = 64 << 20;
/// Small files read whole: a package's `ferestre.bin` is ~3.5 MB, its recipe and index a few KB.
const SMALL_MAX: u64 = 256 << 20;
const USAGE: &str = "folosire: antrenare verifica-pachet [nume | dosar] [--minute M] [--forma LxE] [--start SHA] [--ferestre SHA] [--pasi N] [--vocabular V] [--reteta 0|1]   (e bun pachetul pentru o noapte? sumele, index.json <-> ferestre.bin, reteta, startul; implicit /disk/antrenare/pachet, un nume = /usb/antrenare/pachete/<nume>; doar citire, pe procesor)";

/// P6-703 (C-216, the centre's note of 30 Dec 17:35 (3), RO72-1 of `e25-revizie-os`): the night-1 list starts with
/// `antrenare verifica-pachet --forma 16x768`. Set by the automatic list (`auto.rs`) when such a row of the list did not end
/// in `BUN`; cleared at each list's start. While set, the rows of the same list that read the package (`--start-pachet`,
/// `--ferestre-pachet`) do not run (`NU A RULAT`, nothing sent to the board) and `antrenare punct-nou` writes no agreement,
/// so a package of another shape (e.g. 12 layers instead of 16) never becomes a night on its own.
pub static LIST_REFUSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-703: the verdict line `command` prints for a good package (what the list looks for).
pub const GOOD: &str = ": BUN: pachetul se poate folosi pentru noapte";

/// P6-703: a list row that reads the night's package (`/disk/antrenare/pachet`): the start or the windows of the package.
pub fn reads_package(cmd: &str) -> bool {
    let mut w = cmd.split_whitespace();
    w.next().is_some_and(|f| f.starts_with("test-placa")) && w.any(|a| a == "--start-pachet" || a == "--ferestre-pachet")
}

/// `antrenare verifica-pachet ...`.
pub fn command(args: &[&str]) -> Vec<String> {
    let mut folder: Option<String> = None;
    let mut expect = default_expect();
    let mut i = 0;
    while i < args.len() {
        if let Some(r) = option(args[i], args.get(i + 1).copied(), &mut expect) {
            if let Err(e) = r {
                return vec![format!("{}: REFUZAT: {}", P, e)];
            }
            i += 2;
            continue;
        }
        match folder_arg(args[i]) {
            Some(f) if folder.is_none() => folder = Some(f),
            _ => return vec![String::from(USAGE)],
        }
        i += 1;
    }
    let folder = folder.unwrap_or_else(|| String::from(super::antrenare_copiaza_pachet::DEST));
    let mut out = Vec::new();
    match check(&folder, expect, &mut out) {
        Ok(true) => out.push(format!("{}: {}{}", P, folder, GOOD)),
        Ok(false) => {}
        Err(e) => out.push(format!("{}: {}: REFUZAT: {}", P, folder, e)),
    }
    out
}

/// The night's expectations before any option: the board's vocabulary, as `verifica_noapte` (`noapte::VOCABULAR_PLACA`).
pub(super) fn default_expect() -> Asteptari {
    Asteptari { vocabular: Some(noapte::VOCABULAR_PLACA), ..Asteptari::default() }
}

/// A package folder named on the command line: `/...` = that folder, a plain name = `/usb/antrenare/pachete/<nume>`
/// (as `copiaza-pachet <nume>`, `/usb2` when started from the own disk); anything else (an option) = None.
pub(super) fn folder_arg(a: &str) -> Option<String> {
    if a.starts_with("--") {
        None
    } else if a.starts_with('/') {
        let d = a.trim_end_matches('/');
        Some(String::from(if d.is_empty() { "/" } else { d }))
    } else if super::antrenare_copiaza_pachet::is_name(a) {
        Some(fs::on_stick(&format!("{}/{}", super::antrenare_copiaza_pachet::NAMED, a)))
    } else {
        None
    }
}

/// One option of the night's expectations (the same words as `verifica_noapte` / `aduna_pachet`): None = not one of
/// them; Some(Err) = one of them with a bad or missing value.
pub(super) fn option(name: &str, value: Option<&str>, expect: &mut Asteptari) -> Option<Result<(), String>> {
    if !matches!(name, "--minute" | "--forma" | "--vocabular" | "--start" | "--ferestre" | "--pasi" | "--reteta") {
        return None;
    }
    let v = match value {
        Some(v) => v,
        None => return Some(Err(format!("{}: lipseste valoarea", name))),
    };
    Some(match name {
        "--minute" => match v.parse::<f64>() {
            Ok(x) if x.is_finite() && x > 0.0 => {
                expect.minute = Some(x);
                Ok(())
            }
            _ => Err(format!("--minute: astept un numar de minute, nu {}", v)),
        },
        "--forma" => match shape(v) {
            Some(s) => {
                expect.forma = Some(s);
                Ok(())
            }
            None => Err(format!("--forma: astept straturi x latime, de ex. 12x768, nu {}", v)),
        },
        "--vocabular" => match v.parse::<u64>() {
            Ok(0) => {
                expect.vocabular = None;
                Ok(())
            }
            Ok(n) => {
                expect.vocabular = Some(n);
                Ok(())
            }
            Err(_) => Err(format!("--vocabular: astept un numar intreg (0 = nu se cere), nu {}", v)),
        },
        // P6-739: the recipe the night row needs: 1 = with the patch phase (`--faza-bucati`, the default), 0 = the row
        // without patches (with `--adunare-fara-acc`): recipe 0, K 1 in the recipe and in `ferestre.bin`'s head.
        "--reteta" => match v {
            "0" | "1" => {
                expect.reteta = Some(if v == "0" { 0 } else { 1 });
                Ok(())
            }
            _ => Err(format!("--reteta: astept 0 (randul fara --faza-bucati, cu --adunare-fara-acc) sau 1 (cu --faza-bucati), nu {}", v)),
        },
        "--pasi" => match v.parse::<u64>() {
            Ok(n) => {
                expect.pasi = Some(n);
                Ok(())
            }
            Err(_) => Err(format!("--pasi: astept un numar intreg, nu {}", v)),
        },
        _ => {
            // --start / --ferestre: the decided sum, at least 8 hex digits (a shortened one may end in "...")
            let c = v.trim().trim_end_matches('…').trim_end_matches("...");
            if c.len() < 8 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
                Err(format!("{}: astept suma hotarata, cel putin 8 cifre hex (de ex. 98c154eb)", name))
            } else {
                if name == "--start" {
                    expect.start = Some(String::from(c));
                } else {
                    expect.ferestre = Some(String::from(c));
                }
                Ok(())
            }
        }
    })
}

/// `12x768` -> (12, 768).
fn shape(s: &str) -> Option<(u64, u64)> {
    let (l, e) = s.split_once(['x', 'X'])?;
    let (l, e) = (l.trim().parse::<u64>().ok()?, e.trim().parse::<u64>().ok()?);
    (l > 0 && e > 0).then_some((l, e))
}

pub(super) fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

pub(super) fn now_ms() -> u64 {
    crate::time::since_boot_us().unwrap_or(0) / 1000
}

/// The library's sentence for the console: the Romanian letters without their marks, the quotes and signs as ASCII.
pub(super) fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'ă' | 'â' => o.push('a'),
            'Ă' | 'Â' => o.push('A'),
            'î' => o.push('i'),
            'Î' => o.push('I'),
            'ș' | 'ş' => o.push('s'),
            'Ș' | 'Ş' => o.push('S'),
            'ț' | 'ţ' => o.push('t'),
            'Ț' | 'Ţ' => o.push('T'),
            '„' | '”' | '“' => o.push('"'),
            '×' => o.push('x'),
            '…' => o.push_str("..."),
            '–' | '—' => o.push('-'),
            '↔' => o.push_str("<->"),
            '≥' => o.push_str(">="),
            '≤' => o.push_str("<="),
            '→' => o.push_str("->"),
            c if c.is_ascii() => o.push(c),
            _ => o.push('?'),
        }
    }
    o
}

/// SHA-256 of a file read block by block; for the start, also the non-finite F32 numbers from `data_from` on.
pub(super) fn sum(path: &str, len: u64, data_from: Option<u64>) -> Result<(String, u64), String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let (mut at, mut bad, mut rest) = (0u64, 0u64, Vec::<u8>::new());
    while at < len {
        let want = (len - at).min(BLOCK as u64) as usize;
        let n = fs::read(path, at, &mut buf[..want]).map_err(|e| format!("nu pot citi {}: {}", path, e.message()))?;
        if n == 0 {
            return Err(format!("{}: s-a terminat la {} din {} octeti", path, at, len));
        }
        h.update(&buf[..n]);
        if let Some(d) = data_from {
            let a = if at + n as u64 <= d { n } else if at >= d { 0 } else { (d - at) as usize };
            if a < n {
                rest.extend_from_slice(&buf[a..n]);
                let m = rest.len() / 4 * 4;
                bad += rest[..m].chunks_exact(4).filter(|x| !f32::from_le_bytes([x[0], x[1], x[2], x[3]]).is_finite()).count() as u64;
                rest.drain(..m);
            }
        }
        at += n as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok((hex(&d), bad))
}

/// A small file of the package, whole.
fn small(f: &FileOnDisk) -> Result<Vec<u8>, String> {
    if f.f.marime > SMALL_MAX {
        return Err(format!("{} are {} octeti: prea mare pentru un pachet", f.f.nume, f.f.marime));
    }
    fs::read_all(&f.path).map_err(|e| format!("nu pot citi {}: {}", f.path, e.message()))
}

/// The start's head (keys and tensor table), read in growing parts until KGR1 parses or the bound is reached.
fn start_head(path: &str, len: u64) -> Option<(Vec<u8>, u64)> {
    let mut take = (1u64 << 20).min(len);
    loop {
        let mut b = vec![0u8; take as usize];
        let mut got = 0usize;
        while got < b.len() {
            match fs::read(path, got as u64, &mut b[got..]) {
                Ok(0) | Err(_) => return None,
                Ok(n) => got += n,
            }
        }
        if Kgr::citeste_antet(&b, len).is_ok() || take >= len.min(HEAD_MAX) {
            return Some((b, len));
        }
        take = (take * 4).min(len.min(HEAD_MAX));
    }
}

/// One file of a package as read from a disk: its name, size and SHA-256 (computed here), where it is, and for the
/// start the count of non-finite F32 numbers in its data.
#[derive(Clone)]
pub(super) struct FileOnDisk {
    pub f: Fisier,
    pub path: String,
    pub non_finite: Option<u64>,
}

/// Every plain file of the folder (in name order) with its SHA-256, and the sub-folders; Err = the folder cannot be read.
pub(super) fn read_folder(folder: &str) -> Result<(Vec<FileOnDisk>, Vec<String>, u64), String> {
    match fs::kind(folder) {
        Ok(Kind::Dir) => {}
        Ok(Kind::File) => return Err(String::from("e un fisier, nu un dosar")),
        Err(e) => return Err(format!("nu pot citi dosarul: {}", e.message())),
    }
    let mut entries = fs::list(folder).map_err(|e| format!("nu pot citi dosarul: {}", e.message()))?;
    entries.retain(|(n, _)| n != "." && n != "..");
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut files, mut subdirs, mut bytes) = (Vec::new(), Vec::new(), 0u64);
    for (n, k) in entries {
        if k == Kind::Dir {
            subdirs.push(n);
            continue;
        }
        let path = format!("{}/{}", folder, n);
        let len = fs::size(&path).map_err(|e| format!("{}: {}", n, e.message()))?;
        let data_from = if n == "start_f32.kgr" {
            start_head(&path, len).and_then(|(b, l)| Kgr::citeste_antet(&b, l).ok()).map(|k| k.inceput_date as u64)
        } else {
            None
        };
        let (s, bad) = sum(&path, len, data_from)?;
        bytes += len;
        files.push(FileOnDisk { f: Fisier { nume: n, marime: len, sha256: s }, path, non_finite: data_from.map(|_| bad) });
    }
    Ok((files, subdirs, bytes))
}

/// The judgement of the package made of these files (they may come from different folders): `noapte::verifica`, unchanged.
pub(super) fn judge(files: &[FileOnDisk], subdirs: Vec<String>, expect: Asteptari) -> Result<Raport, String> {
    let find = |n: &str| files.iter().find(|f| f.f.nume == n);
    let whole = |n: &str| find(n).map(small).transpose();
    let (sums, windows, recipe, index) = (whole("SHA256SUMS")?, whole("ferestre.bin")?, whole("reteta.json")?, whole("index.json")?);
    let start = find("start_f32.kgr");
    let head = start.and_then(|f| start_head(&f.path, f.f.marime));
    let input = Intrare {
        fisiere: files.iter().map(|f| f.f.clone()).collect(),
        subdosare: subdirs,
        sume: sums.as_deref(),
        ferestre: windows.as_deref(),
        reteta: recipe.as_deref(),
        index: index.as_deref(),
        start_antet: head.as_ref().map(|(b, _)| &b[..]),
        start_nefinite: start.and_then(|f| f.non_finite),
        asteptari: expect,
    };
    let mut r = noapte::verifica(&input);
    if let Some(b) = recipe.as_deref() {
        add_missing(&mut r, b, windows.is_some());
    }
    Ok(r)
}

/// P6-719 (C-216, the centre's note of 31 Dec 09:54 (2)): every field of `reteta.json` that the OS's checks read
/// (`noapte::verifica`, `antrenare pachet` / `copiaza-pachet`, `pachet-refa`, the run's `--start-pachet`). The library
/// stops at the first missing one (`?`), so a recipe without its fields cost one probe on the board per field; these are
/// all listed at once. `(path, only on recipe 1, only with ferestre.bin)`.
pub const RECIPE_FIELDS: [(&str, bool, bool); 37] = [
    ("argumente", false, false),
    ("argumente.reteta", false, false),
    ("argumente.minute", false, false),
    ("argumente.k", true, false),
    ("argumente.minute_bucati", true, false),
    ("argumente.samanta", false, false),
    ("argumente.straturi", false, false),
    ("argumente.capete", false, false),
    ("argumente.n_emb", false, false),
    ("argumente.context", false, false),
    ("argumente.lot", false, false),
    ("argumente.adunare", false, false),
    ("argumente.rata", false, false),
    ("argumente.incalzire_minute", false, false),
    ("argumente.racire_minute", false, false),
    ("comanda_windows", false, false),
    ("setari_model", false, false),
    ("setari_model.n_straturi", false, false),
    ("setari_model.n_capete", false, false),
    ("setari_model.n_emb", false, false),
    ("setari_model.context", false, false),
    ("setari_model.lot", false, false),
    ("setari_model.rata_invatare", false, false),
    ("setari_model.dropout", false, false),
    ("setari_model.tokenizer", false, false),
    ("setari_model.samanta", false, false),
    ("setari_model.adunare_loturi", false, false),
    ("setari_model.abatere_incorporari", false, false),
    ("setari_model.incalzire_secunde", false, false),
    ("setari_model.racire_secunde", false, false),
    ("setari_model.k_bucata", false, false),
    ("setari_model.minute_bucati", false, false),
    ("faze", false, false),
    ("faze.buget_secunde", false, false),
    ("faze.k_bucata", false, false),
    ("faze.bucati_secunde", true, false),
    ("ferestre", false, true),
];

/// The other fields of the window list's entry (with `ferestre.bin` in the folder).
const WINDOW_FIELDS: [&str; 3] = ["ferestre.fisier", "ferestre.pasi", "ferestre.ferestre"];

/// P6-719: the fields asked of this recipe (recipe 1 is assumed when `argumente.reteta` is missing or not a number).
fn asked(recipe: &pachet_kronos::json::Json, windows: bool) -> Vec<&'static str> {
    let rt = recipe.cheie("argumente").and_then(|a| a.cheie("reteta")).and_then(|v| v.ca_f64());
    let r1 = rt.is_none_or(|x| x == 1.0);
    RECIPE_FIELDS
        .iter()
        .filter(|(_, a, b)| (r1 || !*a) && (windows || !*b))
        .map(|(p, _, _)| *p)
        .chain(WINDOW_FIELDS.iter().copied().filter(|_| windows))
        .collect()
}

/// `child` is a key inside `parent` (`faze.k_bucata` in `faze`).
fn inside(child: &str, parent: &str) -> bool {
    child.len() > parent.len() && child.starts_with(parent) && child.as_bytes()[parent.len()] == b'.'
}

/// P6-719: the asked fields missing from this recipe, in the order of [`RECIPE_FIELDS`]; a missing object is named once
/// (its keys are not repeated one by one).
pub fn missing_fields(recipe: &pachet_kronos::json::Json, windows: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in asked(recipe, windows) {
        if p.split('.').try_fold(recipe, |v, k| v.cheie(k)).is_some() || out.iter().any(|m| inside(p, m)) {
            continue;
        }
        out.push(String::from(p));
    }
    out
}

/// P6-719: one refusal per missing field (a missing object with the keys it must hold; the library's own line for the
/// first one is replaced, not repeated), then one line with them all.
fn add_missing(r: &mut Raport, recipe: &[u8], windows: bool) {
    let Some(j) = core::str::from_utf8(recipe).ok().and_then(|t| pachet_kronos::json::citeste(t).ok()) else { return };
    if !matches!(j, pachet_kronos::json::Json::Obiect(_)) {
        return;
    }
    let missing = missing_fields(&j, windows);
    if missing.is_empty() {
        return;
    }
    let all = asked(&j, windows);
    for m in &missing {
        let lib = format!("reteta.json: lipsește {}", m);
        let keys: Vec<&str> = all.iter().filter(|p| inside(p, m)).map(|p| &p[m.len() + 1..]).collect();
        let text = if keys.is_empty() { format!("{} (P6-719)", lib) } else { format!("{} (P6-719; cu cheile {})", lib, keys.join(", ")) };
        // RO78-1: inside `argumente` the library names the key alone (`int(a, "straturi")` -> "lipsește straturi").
        let short = m.strip_prefix("argumente.").map(|k| format!("reteta.json: lipsește {}", k));
        match r.refuzuri.iter().position(|x| *x == lib || short.as_deref() == Some(x.as_str())) {
            Some(i) => r.refuzuri[i] = text,
            None => r.refuzuri.push(text),
        }
    }
    r.refuzuri.push(format!("reteta.json: lipsesc {} campuri cerute de OS (P6-719, toate deodata): {}", missing.len(), missing.join(", ")));
}

/// The report's lines, as `verifica_noapte` prints them (without the diacritics).
pub(super) fn lines(p: &str, r: &Raport, out: &mut Vec<String>) {
    for b in &r.bune {
        out.push(format!("{}:   bun    {}", p, plain(b)));
    }
    for b in &r.atentie {
        out.push(format!("{}:   ATENTIE {}", p, plain(b)));
    }
    for b in &r.refuzuri {
        out.push(format!("{}:   REFUZ  {}", p, plain(b)));
    }
}

/// Ok(true) = good; Ok(false) = refused (the lines are in `out`); Err = the folder cannot be read at all.
fn check(folder: &str, expect: Asteptari, out: &mut Vec<String>) -> Result<bool, String> {
    let t0 = now_ms();
    let (files, subdirs, bytes) = read_folder(folder)?;
    let read_ms = now_ms().saturating_sub(t0);
    let r = judge(&files, subdirs, expect)?;
    out.push(format!("{}: {}: {} fisiere, {} octeti cititi in {} ms (sumele SHA-256 socotite aici, pe bucati de 1 MiB)", P, folder, files.len(), bytes, read_ms));
    lines(P, &r, out);
    if !r.bun() {
        out.push(format!("{}: {}: REFUZAT: {} motive (mai sus); nu-l folosi pentru noapte asa", P, folder, r.refuzuri.len()));
    } else if !r.atentie.is_empty() {
        out.push(format!("{}: {}: {} ATENTIE (mai sus): pachetul e bun, dar citeste-le", P, folder, r.atentie.len()));
    }
    Ok(r.bun())
}
