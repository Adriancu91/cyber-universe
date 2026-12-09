//! P6-384 (C-183 O1, pasul 3; cyber-gpu `docs/C-183_ANTRENARI_IN_OS.md` O1; hub `integrare/kronos/PACHET_OS.md`):
//! `antrenare kronos-date <pachet> <radacina> [--paznic-la <pas>] [--dosar <cale>]` — everything of a Kronos run
//! started from the OS tied together, in SIMULARE, on the processor:
//! 1. the start package is checked (`antrenare pachet`: the SHA-256 sums, the recipe, `ferestre.bin`, the start's keys);
//! 2. the W2 data is checked against the recipe's `date` block (`antrenare date-w2`: every chunk, the map, the
//!    tokenizer);
//! 3. the chunk index (`index.json` of the chunk folder, Kronos's format, `date_bucati::read_index`) is opened: not
//!    partial, made with the recipe's tokenizer; every window of `ferestre.bin` (context + K tokens) fits in the W2 token
//!    string, and the list has a window for every step of the run;
//! 4. the run of `antrenare kronos-sim` (P6-379: the long loop on the recipe's clock, patches then tokens with the same
//!    AdamW, the simulated board next to the CPU oracle, the KGR1 F32 model) is fed the **real windows**: step `s` takes
//!    the first rows of micro-batch 0 of step `s` of `ferestre.bin`, and each row is the beginning of its window read
//!    from the W2 chunks (`date_bucati::slice`), exactly where Kronos's Windows loop would read it. The model is the
//!    small one (E 64, 2 layers, context 32) with the start file's vocabulary; the real start (#513, 392 MB) is only
//!    checked, not loaded — that is for the board (pasul 4).
//! `--proba <dosar>` writes a small package + W2 data of the real form there (24 steps of windows, three int16 chunks
//! with a window across a chunk border, `index.json`, the map, the tokenizer) and checks that it runs and that a window
//! outside the token string and a symbol outside the vocabulary are refused. The good set stays on disk.
//! P6-418 (C191-10): `--punct-la N`, `--taie-la K`, `--reia` as at `kronos-sim` (P6-417), with the data's fingerprint
//! (SHA-256 of `reteta.json` + `ferestre.bin`) in the checkpoint, so a resume on changed data is refused.
//! `--proba-reluare <dosar>`: the whole run, the run cut at 13 with checkpoints every 5, its resume → the same
//! `model.kgr` bit for bit; then one window changed (a valid package) → the resume is refused.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const USAGE: &str = "folosire: antrenare kronos-date <pachet> <radacina> [--paznic-la <pas>] [--dosar <cale> [--punct-la N] [--taie-la K] [--reia] [--punct-bucati <KiB>]] | antrenare kronos-date --proba <dosar> | antrenare kronos-date --proba-reluare <dosar>   (pachetul + datele W2 + rularea Kronos in mic pe ferestrele reale; doar SIMULARE)";

#[cfg(not(feature = "test-gpu-sim"))]
pub fn command(_args: &[&str]) -> Vec<String> {
    alloc::vec![String::from(
        "antrenare kronos-date: exista doar in build-ul de simulare (test-gpu-sim); pe placa reala doar cu o comanda noua"
    )]
}

#[cfg(feature = "test-gpu-sim")]
pub fn command(args: &[&str]) -> Vec<String> {
    if let ["--proba", d] = args {
        if d.starts_with('/') {
            return proba(d);
        }
        return alloc::vec![String::from(USAGE)];
    }
    if let ["--proba-reluare", d] = args {
        if d.starts_with('/') {
            return proba_reluare(d);
        }
        return alloc::vec![String::from(USAGE)];
    }
    let (pack, root) = match args {
        [p, r, ..] if p.starts_with('/') && r.starts_with('/') => (*p, *r),
        _ => return alloc::vec![String::from(USAGE)],
    };
    let (mut guard_at, mut dir) = (0u64, None::<String>);
    let mut pts = super::antrenare_kronos::Points::default();
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--reia" {
            pts.resume = true;
            i += 1;
            continue;
        }
        match (args[i], args.get(i + 1)) {
            ("--paznic-la", Some(v)) => match v.parse::<u64>() {
                Ok(x) if x >= 1 => guard_at = x,
                _ => return alloc::vec![String::from(USAGE)],
            },
            ("--dosar", Some(v)) if v.starts_with('/') => dir = Some(String::from(*v)),
            ("--punct-la", Some(v)) => match v.parse::<u64>() {
                Ok(x) if x >= 1 => pts.every = x,
                _ => return alloc::vec![String::from(USAGE)],
            },
            ("--taie-la", Some(v)) => match v.parse::<u64>() {
                Ok(x) if x >= 1 => pts.cut_at = x,
                _ => return alloc::vec![String::from(USAGE)],
            },
            ("--punct-bucati", Some(v)) => match super::antrenare_kronos::parse_chunk_kib(v) {
                Some(x) => pts.chunk = x,
                None => return alloc::vec![String::from(USAGE)],
            },
            _ => return alloc::vec![String::from(USAGE)],
        }
        i += 2;
    }
    // P6-418: the checkpoint lives in the run's folder, so every checkpoint option needs `--dosar`.
    if dir.is_none() && (pts.every != 0 || pts.cut_at != 0 || pts.resume || pts.chunk != 0) {
        return alloc::vec![String::from(USAGE)];
    }
    let mut rows = Vec::new();
    match run(pack, root, guard_at, dir.as_deref(), pts, &mut rows) {
        Ok(true) => rows.push(String::from("antrenare kronos-date: TRECE")),
        Ok(false) => rows.push(String::from("antrenare kronos-date: ESUAT")),
        Err(e) => rows.push(format!("antrenare kronos-date: REFUZAT: {}", e)),
    }
    rows
}

/// P6-418: the first 8 bytes of SHA-256(SHA-256(reteta.json) ‖ SHA-256(ferestre.bin)), never 0.
#[cfg(feature = "test-gpu-sim")]
fn fingerprint(recipe: &[u8], windows: &[u8]) -> u64 {
    use super::antrenare::sha256_hex as h;
    let both = format!("{}{}", h(recipe), h(windows));
    let x = u64::from_str_radix(&h(both.as_bytes())[..16], 16).unwrap_or(1);
    x.max(1)
}

/// The start file's vocabulary (only the key area is read).
#[cfg(feature = "test-gpu-sim")]
fn vocabulary(pack: &str) -> Result<usize, String> {
    use gpu_compute::kgr1::{self, OwnedValue};
    let p = format!("{}/start_f32.kgr", pack);
    let size = crate::fs::size(&p).map_err(|e| format!("{}: {}", p, e.message()))?;
    let mut head = alloc::vec![0u8; size.min(super::antrenare_pachet::KEY_AREA) as usize];
    let got = crate::fs::read(&p, 0, &mut head).map_err(|e| format!("{}: {}", p, e.message()))?;
    head.truncate(got);
    let keys = kgr1::read_keys(&head).map_err(|e| format!("start_f32.kgr: {}", e))?;
    match keys.iter().find(|(n, _)| n == "vocabular").map(|(_, v)| v) {
        Some(OwnedValue::Int(v)) if *v >= 64 && *v as usize <= super::antrenare_mini::VOCAB => Ok(*v as usize),
        Some(OwnedValue::Int(v)) => Err(format!("start_f32.kgr: vocabularul {} nu incape in modelul mic (64 .. {})", v, super::antrenare_mini::VOCAB)),
        _ => Err(String::from("start_f32.kgr: lipseste vocabularul")),
    }
}

#[cfg(feature = "test-gpu-sim")]
fn run(
    pack: &str,
    root: &str,
    guard_at: u64,
    dir: Option<&str>,
    mut pts: super::antrenare_kronos::Points,
    rows: &mut Vec<String>,
) -> Result<bool, String> {
    use super::date_bucati;
    use gpu_compute::kfe1::Windows;
    use gpu_compute::run_loop::{KronosArgs, Phase, RunConfig};

    // 1. The package, 2. the data (both print their own rows).
    super::antrenare_pachet::check(pack, rows).map_err(|e| format!("pachetul: {}", e))?;
    let r = crate::fs::read_all(&format!("{}/reteta.json", pack)).map_err(|e| format!("reteta.json: {}", e.message()))?;
    let json = core::str::from_utf8(&r).map_err(|_| String::from("reteta.json nu e text UTF-8"))?;
    super::antrenare_date_w2::check(json, root, rows).map_err(|e| format!("datele: {}", e))?;
    rows.push(format!("antrenare kronos-date: D1 pachetul {} si D2 datele W2 din {}: BUNE", pack, root));

    // 3. The chunk index, the windows against it.
    let (chunk_dir, _, _, tok) = super::antrenare_date_w2::parse(json)?;
    let ix = date_bucati::read_index(&format!("{}/{}", root, chunk_dir))?;
    if ix.partial {
        return Err(format!("{}/index.json: indexul e partial", chunk_dir));
    }
    match &ix.tokenizer_sha256 {
        Some(t) if t.to_ascii_lowercase() == tok.sha256 => {}
        Some(_) => return Err(format!("{}/index.json: simbolurile sunt facute cu alt tokenizer decat {}", chunk_dir, tok.path)),
        None => return Err(format!("{}/index.json: nu spune tokenizerul", chunk_dir)),
    }
    let args = KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("reteta: {}", e))?;
    let cfg = RunConfig::from_kronos(&args);
    let fb = crate::fs::read_all(&format!("{}/ferestre.bin", pack)).map_err(|e| format!("ferestre.bin: {}", e.message()))?;
    let w = Windows::parse(&fb).map_err(|e| format!("ferestre.bin: {}", e))?;
    // P6-418: the data's fingerprint — the recipe holds the sums of every W2 chunk, the map and the tokenizer.
    pts.data = fingerprint(&r, &fb);
    let longest = w.window_len(Phase::Patches).max(w.window_len(Phase::Tokens));
    for i in 0..w.len() {
        let s = w.start(i).unwrap_or(-1);
        if s < 0 || s as u64 + longest > ix.total {
            let per = (w.accumulation as u64 * w.batch as u64).max(1);
            return Err(format!(
                "fereastra {} (pasul {}) iese din sirul W2: incepe la {}, {} simboluri, sirul are {}",
                i,
                i as u64 / per + 1,
                s,
                longest,
                ix.total
            ));
        }
    }
    let (steps, _) = super::antrenare_kronos::sim_steps(cfg.budget_s, cfg.patch_s);
    if w.steps < steps {
        return Err(format!("ferestre.bin are {} pasi, rularea simulata are nevoie de {}", w.steps, steps));
    }
    let vocab = vocabulary(pack)?;
    rows.push(format!(
        "antrenare kronos-date: D3 sirul W2: {} simboluri {} in {} bucati, tokenizerul retetei; ferestre.bin: {} ferestre de {} simboluri, toate in sir; vocabularul startului {}",
        ix.total,
        ix.type_name,
        ix.chunks.len(),
        w.len(),
        longest,
        vocab
    ));

    // 4. The run on the real windows.
    let (mut read_rows, mut read_syms, mut across) = (0u64, 0u64, 0u64);
    let mut first = String::new();
    let mut real = |step: u64, phase: Phase, row_len: usize, rows_n: usize| -> Result<Vec<u32>, String> {
        let starts = w.batch_starts(step, 0).ok_or_else(|| format!("ferestre.bin: nu are pasul {}", step + 1))?;
        if starts.len() < rows_n {
            return Err(format!("ferestre.bin: lotul {} e mai mic decat {}", starts.len(), rows_n));
        }
        let mut out = Vec::with_capacity(rows_n * row_len);
        for (j, &s) in starts[..rows_n].iter().enumerate() {
            let s = s as u64;
            let got = date_bucati::slice(&ix, s, s + row_len as u64)?;
            if got.len() != row_len {
                return Err(format!("pasul {}: fereastra de la {} a dat {} simboluri", step + 1, s, got.len()));
            }
            if let Some(bad) = got.iter().find(|&&t| t as usize >= vocab) {
                return Err(format!("pasul {}: simbolul {} (fereastra de la {}) e in afara vocabularului ({})", step + 1, bad, s, vocab));
            }
            if ix.chunks.iter().any(|c| c.start > s && c.start < s + row_len as u64) {
                across += 1;
            }
            if step == 0 && j == 0 {
                let g = w.index(0, 0, 0).and_then(|i| w.group(i)).and_then(|g| w.groups.get(g as usize)).cloned().unwrap_or_else(|| String::from("-"));
                first = format!(
                    "antrenare kronos-date: D4 primul rand al pasului 1 ({}): fereastra de la {} (grupa {}), primele simboluri {:?}",
                    if phase == Phase::Patches { "bucati" } else { "simboluri" },
                    s,
                    g,
                    &got[..got.len().min(6)]
                );
            }
            read_rows += 1;
            read_syms += row_len as u64;
            out.extend_from_slice(&got);
        }
        Ok(out)
    };
    let label = format!("{}/reteta.json", pack);
    let at = rows.len();
    let res = super::antrenare_kronos::run_with("kronos-date", json, &label, vocab, &mut real, guard_at, dir, pts, rows);
    for r in rows[at..].iter_mut() {
        if let Some(rest) = r.strip_prefix("antrenare kronos-sim:") {
            *r = format!("antrenare kronos-date:{}", rest);
        }
    }
    if !first.is_empty() {
        rows.insert(at, first);
    }
    let ok = res?;
    rows.push(format!(
        "antrenare kronos-date: D4 ferestrele reale citite din bucatile W2: {} randuri, {} simboluri, {} peste granita a doua bucati",
        read_rows, read_syms, across
    ));
    Ok(ok)
}

// --- the probe --------------------------------------------------------------------------------------------------------

#[cfg(feature = "test-gpu-sim")]
const DIR: &str = "lucru/bucati/w2_kd";
#[cfg(feature = "test-gpu-sim")]
const MAP: &str = "lucru/laborator/harta_kd.json";
#[cfg(feature = "test-gpu-sim")]
const TOK: &str = "date/ws/bpe_kd.json";
/// The probe's chunks (int16 symbols each); the first window starts 6 symbols before the first border.
#[cfg(feature = "test-gpu-sim")]
const CHUNKS: [u64; 3] = [4000, 3000, 2500];

/// Writes the probe's package (`<d>/pachet`) and W2 data (under `<d>`): `bad_window` puts one start past the end,
/// `bad_symbol` puts a symbol ≥ 256 in the first window.
#[cfg(feature = "test-gpu-sim")]
fn write_probe(d: &str, bad_window: bool, bad_symbol: bool, other_windows: bool) -> Result<String, String> {
    use super::antrenare::sha256_hex as h;
    use super::date_bucati::Mt19937;
    use gpu_compute::run_loop::KronosArgs;

    let fixture = super::antrenare_reteta::FIXTURE;
    let a = KronosArgs::from_command(super::antrenare_reteta::comanda_windows(fixture)?).map_err(|e| format!("fixtura: {}", e))?;
    let total: u64 = CHUNKS.iter().sum();
    let first_start = CHUNKS[0] - 6;
    let mut g = Mt19937::new(0x384);
    let mut syms: Vec<u16> = (0..total).map(|_| (g.next_u32() % 256) as u16).collect();
    if bad_symbol {
        syms[first_start as usize + 2] = 300;
    }
    // The chunks, index.json, the map, the tokenizer.
    let tok = b"{\"model\": {\"type\": \"BPE\", \"proba\": \"kronos-date\"}}\n".to_vec();
    let map = b"{\"surse\": [\"en\", \"wiki\", \"web\", \"carti\", \"ro_alt\", \"cod\", \"numere\"]}\n".to_vec();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let (mut at, mut all) = (0u64, Vec::new());
    let mut index_list = String::new();
    for (i, n) in CHUNKS.iter().enumerate() {
        let b: Vec<u8> = syms[at as usize..(at + n) as usize].iter().flat_map(|s| s.to_le_bytes()).collect();
        let name = format!("bucata_{:05}.bin", i);
        index_list.push_str(&format!(
            "{}{{\"fisier\": \"{}\", \"inceput\": {}, \"simboluri\": {}, \"sha256\": \"{}\"}}",
            if i == 0 { "" } else { ", " },
            name,
            at,
            n,
            h(&b)
        ));
        all.extend_from_slice(&b);
        files.push((name, b));
        at += n;
    }
    let index = format!(
        "{{\"versiune\": 1, \"tip\": \"int16\", \"ordine_octeti\": \"little\", \"simboluri_total\": {}, \"sha256_tot\": \"{}\", \"partial\": false, \"tokenizer\": {{\"sha256\": \"{}\"}}, \"bucati\": [{}]}}\n",
        total,
        h(&all),
        h(&tok),
        index_list
    );
    files.push((String::from("index.json"), index.into_bytes()));
    let put = |rel: &str, b: &[u8]| -> Result<(), String> {
        let p = format!("{}/{}", d, rel);
        if let Some(cut) = p.rfind('/') {
            crate::fs::create_dirs(&p[..cut]).map_err(|e| format!("{}: {}", &p[..cut], e.message()))?;
        }
        crate::fs::bucati::write_safe(&p, b).map_err(|e| format!("{}: {}", p, e.message()))
    };
    for (n, b) in &files {
        put(&format!("{}/{}", DIR, n), b)?;
    }
    put(MAP, &map)?;
    put(TOK, &tok)?;
    // The recipe = the T433 fixture + the `date` block, as `sume_date` writes it.
    let mut block = String::from("{\n  \"bucati\": {");
    for (i, (n, b)) in files.iter().enumerate() {
        block.push_str(&format!("{}\n   \"{}\": {{\"sha256\": \"{}\", \"octeti\": {}}}", if i == 0 { "" } else { "," }, n, h(b), b.len()));
    }
    block.push_str(&format!(
        "\n  }},\n  \"director_bucati\": \"{}\",\n  \"harta\": {{\"cale\": \"{}\", \"sha256\": \"{}\"}},\n  \"tokenizer\": {{\"cale\": \"{}\", \"sha256\": \"{}\"}}\n }}",
        DIR,
        MAP,
        h(&map),
        TOK,
        h(&tok)
    ));
    let body = fixture.trim_start().strip_prefix('{').ok_or("fixtura nu incepe cu {")?;
    let recipe = format!("{{\n \"date\": {},{}", block, body);
    // The windows: 24 steps × accumulation × batch, drawn like the uniform draw, the first one across the border.
    let steps = 24u64;
    let n = (steps * a.adunare * a.lot) as usize;
    let room = total - (a.context + a.k_bucata());
    let mut starts: Vec<i64> = (0..n).map(|_| g.randint(room) as i64).collect();
    starts[0] = first_start as i64;
    if bad_window {
        starts[n / 2] = (total - 10) as i64;
    }
    // P6-418: still a valid package, but other data than the checkpoint's (one late window moved by one symbol).
    if other_windows {
        let j = n - 1;
        starts[j] = if starts[j] > 0 { starts[j] - 1 } else { 1 };
    }
    let groups: Vec<u8> = (0..n).map(|i| (i % 7) as u8).collect();
    let names = ["en", "wiki", "web", "carti", "ro_alt", "cod", "numere"];
    let kfe = gpu_compute::kfe1::write(steps, a.adunare as u32, a.lot as u32, a.context as u32, a.k_bucata() as u32, &names, &starts, &groups)
        .map_err(|e| format!("ferestre.bin: {}", e))?;
    let pack = format!("{}/pachet", d);
    crate::fs::create_dirs(&pack).map_err(|e| format!("{}: {}", pack, e.message()))?;
    let pfiles = alloc::vec![
        ("FORMAT.md", Vec::from(&b"KFE1: vezi PACHET_OS.md (proba kronos-date)\n"[..])),
        ("ferestre.bin", kfe),
        ("reteta.json", recipe.into_bytes()),
        ("start_f32.kgr", super::antrenare_pachet::start_keys_only(a.straturi, a.capete, a.n_emb, a.context, 256)),
    ];
    super::antrenare_pachet::write_package(&pack, &pfiles, &super::antrenare_pachet::FILES)?;
    Ok(pack)
}

#[cfg(feature = "test-gpu-sim")]
fn proba(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    match crate::fs::create(d, crate::fs::Kind::Dir) {
        Ok(()) | Err(crate::fs::FsError::AlreadyExists) => {}
        Err(e) => return alloc::vec![format!("antrenare kronos-date: proba: PICA: {}: {}", d, e.message())],
    }
    let mut bad = 0usize;
    // The good set, the whole run.
    match write_probe(d, false, false, false) {
        Ok(pack) => {
            let mut rows = Vec::new();
            match run(&pack, d, 0, None, super::antrenare_kronos::Points::default(), &mut rows) {
                Ok(true) => {
                    out.extend(rows);
                    out.push(String::from("antrenare kronos-date: proba: pachetul si datele bune: rularea TRECE"));
                }
                Ok(false) => {
                    bad += 1;
                    out.extend(rows);
                    out.push(String::from("antrenare kronos-date: proba: pachetul si datele bune: rularea ESUATA"));
                }
                Err(e) => {
                    bad += 1;
                    out.extend(rows);
                    out.push(format!("antrenare kronos-date: proba: pachetul si datele bune REFUZATE: {}", e));
                }
            }
        }
        Err(e) => {
            bad += 1;
            out.push(format!("antrenare kronos-date: proba: nu s-a scris: {}", e));
        }
    }
    // Sets that must be refused.
    let cases: [(&str, &str, bool, bool); 2] =
        [("o fereastra dupa capatul sirului", "iese din sirul W2", true, false), ("un simbol in afara vocabularului", "in afara vocabularului", false, true)];
    let mut refused = 0usize;
    for (what, why, bw, bs) in cases {
        let res = write_probe(d, bw, bs, false).map(|pack| {
            let mut rows = Vec::new();
            run(&pack, d, 0, None, super::antrenare_kronos::Points::default(), &mut rows)
        });
        match res {
            Ok(Err(e)) if e.contains(why) => {
                refused += 1;
                out.push(format!("antrenare kronos-date: proba: {} -> REFUZAT ({})", what, e));
            }
            Ok(Err(e)) => out.push(format!("antrenare kronos-date: proba: {} -> refuzat din alt motiv: {}", what, e)),
            Ok(Ok(_)) => out.push(format!("antrenare kronos-date: proba: {} -> PRIMIT (gresit)", what)),
            Err(e) => out.push(format!("antrenare kronos-date: proba: {} -> nu s-a scris: {}", what, e)),
        }
    }
    if refused != cases.len() {
        bad += 1;
    }
    // Leave the good set on disk for the command by hand.
    if let Err(e) = write_probe(d, false, false, false) {
        bad += 1;
        out.push(format!("antrenare kronos-date: proba: nu s-a refacut: {}", e));
    }
    out.push(format!("antrenare kronos-date: proba: seturi stricate refuzate {} din {}", refused, cases.len()));
    out.push(String::from(if bad == 0 { "antrenare kronos-date: proba: TRECE" } else { "antrenare kronos-date: proba: PICA" }));
    out
}

/// P6-418: a run cut by a simulated power cut and resumed from its checkpoint ends with the same model as the whole run;
/// a resume on changed windows is refused.
#[cfg(feature = "test-gpu-sim")]
fn proba_reluare(d: &str) -> Vec<String> {
    use super::antrenare_kronos::Points;
    let p = |x: &str| format!("antrenare kronos-date: proba-reluare: {}", x);
    let mut out = Vec::new();
    match crate::fs::create(d, crate::fs::Kind::Dir) {
        Ok(()) | Err(crate::fs::FsError::AlreadyExists) => {}
        Err(e) => return alloc::vec![p(&format!("PICA: {}: {}", d, e.message()))],
    }
    let mut bad = 0usize;
    let model_sha = |dir: &str| -> Result<String, String> {
        let f = format!("{}/model.kgr", dir);
        crate::fs::read_all(&f).map(|b| super::antrenare::sha256_hex(&b)).map_err(|e| format!("{}: {}", f, e.message()))
    };
    // Steps: (what, folder, points, must be Ok(true)).
    let (whole, cut) = (format!("{}/r-intreg", d), format!("{}/r-taiat", d));
    let pack = match write_probe(d, false, false, false) {
        Ok(x) => x,
        Err(e) => return alloc::vec![p(&format!("nu s-a scris: {}", e)), p("PICA")],
    };
    let steps: [(&str, &str, Points); 3] = [
        ("rularea intreaga", &whole, Points::default()),
        ("rularea taiata la 13 (puncte la 5)", &cut, Points { every: 5, cut_at: 13, ..Points::default() }),
        ("reluarea de la ultimul punct", &cut, Points { every: 5, resume: true, ..Points::default() }),
    ];
    for (what, dir, pts) in steps {
        let mut rows = Vec::new();
        let res = run(&pack, d, 0, Some(dir), pts, &mut rows);
        out.extend(rows.into_iter().filter(|r| r.contains("O1-6") || r.contains("O1-4") || r.contains("O1-2")));
        match res {
            Ok(true) => out.push(p(&format!("{}: TRECE", what))),
            Ok(false) => {
                bad += 1;
                out.push(p(&format!("{}: ESUATA", what)));
            }
            Err(e) => {
                bad += 1;
                out.push(p(&format!("{}: REFUZATA: {}", what, e)));
            }
        }
    }
    match (model_sha(&whole), model_sha(&cut)) {
        (Ok(a), Ok(b)) if a == b => out.push(p(&format!("modelul reluat = modelul intreg, bit cu bit (SHA-256 {})", &a[..16]))),
        (Ok(a), Ok(b)) => {
            bad += 1;
            out.push(p(&format!("modelul reluat DIFERIT: {} fata de {}", &b[..16], &a[..16])));
        }
        (a, b) => {
            bad += 1;
            out.push(p(&format!("modelele nu se citesc: {:?} / {:?}", a.err(), b.err())));
        }
    }
    // Changed windows after the cut: the resume must refuse. The cut run is made again, so its checkpoint is at 10.
    let refused = write_probe(d, false, false, false).and_then(|pack| {
        let mut rows = Vec::new();
        run(&pack, d, 0, Some(&cut), Points { every: 5, cut_at: 13, ..Points::default() }, &mut rows)?;
        let other = write_probe(d, false, false, true)?;
        let mut rows = Vec::new();
        match run(&other, d, 0, Some(&cut), Points { every: 5, resume: true, ..Points::default() }, &mut rows) {
            Err(e) if e.contains("datele s-au schimbat") => Ok(e),
            Err(e) => Err(format!("refuzat din alt motiv: {}", e)),
            Ok(_) => Err(String::from("PRIMITA (gresit)")),
        }
    });
    match refused {
        Ok(e) => out.push(p(&format!("ferestre schimbate dupa pana -> reluarea REFUZATA ({})", e))),
        Err(e) => {
            bad += 1;
            out.push(p(&format!("ferestre schimbate dupa pana: {}", e)));
        }
    }
    if let Err(e) = write_probe(d, false, false, false) {
        bad += 1;
        out.push(p(&format!("setul bun nu s-a refacut: {}", e)));
    }
    out.push(p(if bad == 0 { "TRECE" } else { "PICA" }));
    out
}
