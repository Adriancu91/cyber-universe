//! P6-519 step 1 (C-198 step 1.9): the windows of Kronos's **patch phase** for the #513 run, read from the same
//! `ferestre.bin` (KFE1) as the token phase. Specification: hub `integrare/kronos/FAZA_PE_BUCATI_OS.md` (S187) §2–§3, §6:
//! - window i = (step × adunare + micro) × lot + j, the step counted from the start of the run and **on past the change of
//!   phase**; a window starts at the same symbol in both phases, only its length differs: context + K in patches (the
//!   input patches 0…n−1 and the target patches 1…n, n = context / K), context + 1 in tokens;
//! - so after the change at step P, the first window read is `inceput[P × adunare × lot]`, whatever P is.
//!
//! [`Bucati513`] gives the patch windows as Cyber-GPU's patch plan takes them (`[lot, (n + 1)·K]`); the token side is
//! `antrenare_mini::windows_batches_513` with the list's K. `antrenare ferestre-bucati <dosar> [--trecere <pas>]` checks a
//! real package the way Kronos asks (§6 1–4) and `--proba` does it on a list made in memory (and once from `/tmp`, the road
//! of `--faza-bucati`, [`package_batches_513`]). Processor only: on the board the phase is refused without Adrian's "da".

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use gpu_compute::kfe1::Windows;
use gpu_compute::run_loop::KronosArgs;
use gpu_compute::train::PatchBatch;

use super::antrenare_mini as am;
use super::date_bucati::{self, Index, Mt19937};

const NAME: &str = "antrenare ferestre-bucati";
const USAGE: &str = "folosire: antrenare ferestre-bucati <dosarul pachetului Kronos> [--trecere <pas>] | antrenare ferestre-bucati --proba   (ferestrele fazei pe bucati si trecerea la simboluri; doar citire, pe procesor)";

/// The patch program's limit (`xent_k`: at most 4 targets per row).
const MAX_K: u32 = 4;

/// The patch-phase windows of a run: `numar` windows per micro-batch, `per_step` micro-batches per step.
pub struct Bucati513 {
    ix: Index,
    pos: Vec<u64>,
    numar: usize,
    per_step: usize,
    window: u64,
}

impl Bucati513 {
    /// The windows of steps 0…`steps` of the list `w` over the data `ix`. Refused: K outside 2…4 or not dividing the
    /// context, and all that `am::window_starts_513` refuses (another shape, too few steps, a window past the end).
    pub fn new(w: &Windows, ix: Index, numar: usize, context: usize, per_step: usize, steps: usize) -> Result<Self, String> {
        if !(2..=MAX_K).contains(&w.k) || !context.is_multiple_of(w.k as usize) {
            return Err(format!("ferestre.bin are K = {} la context {}: faza pe bucati cere K de la 2 la {}, care imparte contextul", w.k, context, MAX_K));
        }
        let window = context as u64 + w.k as u64;
        let (pos, _) = am::window_starts_513(w, ix.total, numar, context, per_step, steps, window)?;
        Ok(Bucati513 { ix, pos, numar, per_step, window })
    }

    /// How many micro-batches there are in all.
    pub fn micro_batches(&self) -> usize {
        self.pos.len() / self.numar.max(1)
    }

    /// The first window of micro-batch `k` of the run: (its index in the list, the symbol it starts at), the same in both
    /// phases.
    pub fn start_of(&self, k: usize) -> Option<(usize, u64)> {
        let i = k * self.numar;
        self.pos.get(i).map(|s| (i, *s))
    }

    /// The `k`-th micro-batch of the run (0-based), whatever the step.
    pub fn batch(&self, k: usize) -> Result<Vec<u32>, String> {
        self.micro(k / self.per_step.max(1), k % self.per_step.max(1))
    }

    /// The windows of micro-batch `i` of step `step` (both 0-based), one after another: `numar` × (context + K) symbols.
    pub fn micro(&self, step: usize, i: usize) -> Result<Vec<u32>, String> {
        let at = (step * self.per_step + i) * self.numar;
        let pos = self.pos.get(at..at + self.numar).filter(|_| i < self.per_step);
        let pos = pos.ok_or_else(|| format!("lotul {} al pasului {} nu exista", i + 1, step))?;
        let mut out = Vec::with_capacity(self.numar * self.window as usize);
        for &p in pos {
            out.extend(date_bucati::slice(&self.ix, p, p + self.window)?);
        }
        if out.len() != self.numar * self.window as usize {
            return Err(format!("pasul {}: o fereastra iese din sir", step));
        }
        if let Some(bad) = out.iter().find(|&&s| s as usize >= am::VOCAB) {
            return Err(format!("pasul {}: simbolul {} e in afara vocabularului ({})", step, bad, am::VOCAB));
        }
        Ok(out)
    }
}

/// How the board takes Kronos's micro-batch: lot 12 x 2 as lot 6 x 4 (P6-447), any other lot as it is.
fn split(w: &Windows) -> (usize, usize) {
    let (lot, acc) = (w.batch as usize, w.accumulation as usize);
    if lot == 12 { (6, 2 * acc) } else { (lot, acc) }
}

fn group(w: &Windows, i: usize) -> &str {
    w.group(i).and_then(|g| w.groups.get(g as usize)).map_or("fara grupa", String::as_str)
}

/// The whole reading, patches before step `at` and tokens from it on, compared with the list and the data themselves.
fn check(w: &Windows, ix: &Index, what: &str, at: usize) -> Result<Vec<String>, String> {
    let (context, k, steps) = (w.context as usize, w.k as usize, w.steps as usize);
    if at == 0 || at >= steps {
        return Err(format!("trecerea la pasul {}: lista are pasii 0…{}, trecerea poate fi de la 1 la {}", at, steps.saturating_sub(1), steps.saturating_sub(1)));
    }
    let (numar, per_step) = split(w);
    let a_step = numar * per_step;
    let patches = Bucati513::new(w, ix.clone(), numar, context, per_step, steps)?;
    let tokens = am::windows_batches_513(w, ix.clone(), numar, context, per_step, steps, what, w.k)?.with_micro(per_step)?;
    let start = |i: usize| w.start(i).map_or(0, |s| s as u64);
    let mut out = Vec::new();
    out.push(format!("{}: {} pasi x adunare {} x lot {} x context {}, K {}; citite ca {} loturi de {} pe pas", NAME, steps, w.accumulation, w.batch, context, k, per_step, numar));
    let some: Vec<String> = [0, 1, 2, a_step - 1].iter().filter(|i| **i < w.len()).map(|&i| format!("{} la {} ({})", i, start(i), group(w, i))).collect();
    out.push(format!("{}: pasul 0: ferestrele {}; pasul 1: fereastra {} la {} ({})", NAME, some.join(", "), a_step, start(a_step), group(w, a_step)));

    let w0 = patches.micro(0, 0)?;
    let show = |s: &[u32]| s.iter().map(|x| format!("{}", x)).collect::<Vec<_>>().join(" ");
    let heads: Vec<String> = w0.chunks(k).take(3).map(show).collect();
    out.push(format!("{}: fereastra 0 pe bucati: {} simboluri; primele bucati {}; ultimele {} simboluri {}", NAME, context + k, heads.join(" | "), k + 1, show(&w0[context - 1..context + k])));
    // The patch plan's own reading of the same windows: the first input patch, the last target patch.
    let pb = PatchBatch::new(&w0, numar, k).map_err(|e| format!("forma ferestrelor: {}", e))?;
    if pb.n != context / k || pb.patch(0, 0) != &w0[..k] || pb.targets().get((pb.n - 1) * k..pb.n * k) != Some(&w0[context..context + k]) {
        return Err(String::from("fereastra 0: bucatile nu sunt cele din descrierea lui Kronos"));
    }

    // Both phases, around the change and at the ends of the list: every window is the data at the list's start.
    let mut compared = 0;
    for step in [0, at - 1, at, steps - 1] {
        for m in 0..per_step {
            let p = patches.micro(step, m)?;
            let (x, y) = tokens.micro(step, m)?;
            for j in 0..numar {
                let s = start((step * per_step + m) * numar + j);
                let data = date_bucati::slice(ix, s, s + (context + k) as u64)?;
                if p[j * (context + k)..(j + 1) * (context + k)] != data[..]
                    || x[j * context..(j + 1) * context] != data[..context]
                    || y[j * context..(j + 1) * context] != data[1..context + 1]
                {
                    return Err(format!("pasul {}, fereastra {}: nu e cea de la {}", step, m * numar + j, s));
                }
                compared += 1;
            }
        }
    }
    let before = (at - 1) * a_step;
    out.push(format!(
        "{}: trecerea la pasul {}: ultimul pas pe bucati {} (ferestrele {}…{}, prima la {}, {}); primul pe simboluri {} (ferestrele {}…{}, prima la {}, {}) = inceput[{} x {}]",
        NAME, at, at - 1, before, before + a_step - 1, start(before), group(w, before), at, at * a_step, (at + 1) * a_step - 1, start(at * a_step), group(w, at * a_step), at, a_step
    ));
    out.push(format!("{}: aceleasi inceputuri in ambele faze: {} ferestre comparate cu datele, ACEIASI BITI", NAME, compared));
    Ok(out)
}

/// The package in `dir`: `reteta.json` and `ferestre.bin` = `SHA256SUMS`, the list = the recipe's, the recipe has a patch phase.
fn package(dir: &str) -> Result<(Windows, String), String> {
    use super::antrenare_pachet as pk;
    let read = |n: &str| crate::fs::read_all(&format!("{}/{}", dir, n)).map_err(|e| format!("nu pot citi {}/{}: {}", dir, n, e.message()));
    let sums_b = read("SHA256SUMS")?;
    let sums = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("SHA256SUMS nu e text"))?)?;
    let checked = |n: &str| -> Result<Vec<u8>, String> {
        let b = read(n)?;
        let want = sums.iter().find(|(_, x)| x == n).map(|(h, _)| h).ok_or_else(|| format!("{} lipseste din SHA256SUMS", n))?;
        if super::antrenare::sha256_hex(&b) != *want {
            return Err(format!("{}: SHA-256 nu e cel din SHA256SUMS", n));
        }
        Ok(b)
    };
    let r = checked("reteta.json")?;
    let json = core::str::from_utf8(&r).map_err(|_| String::from("reteta.json nu e text UTF-8"))?;
    let a = KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("reteta.json: {}", e))?;
    let patch_s = gpu_compute::run_loop::RunConfig::from_kronos(&a).patch_s;
    if a.k_bucata() <= 1 || patch_s <= 0.0 {
        return Err(format!("reteta {} nu are faza pe bucati (K = {}, {} s)", a.reteta, a.k_bucata(), patch_s));
    }
    let w = Windows::parse(&checked("ferestre.bin")?).map_err(|e| format!("ferestre.bin: {}", e))?;
    a.check_windows(&w).map_err(|e| format!("ferestre.bin nu e al retetei: {}", e))?;
    Ok((w, format!("{}: pachetul {}: reteta {}, faza pe bucati {} s (trecerea e dupa ceas; pasul de aici e doar pentru verificare)", NAME, dir, a.reteta, patch_s)))
}

/// P6-519 step 5: the batches of one phase of a `--faza-bucati` run from the package in `dir` (checked by [`package`]):
/// `tokens` = the phase after the change (same starts, context + 1 symbols), else the patches. `context` in symbols;
/// `w2` = the data must be W2 (the board). Returns the batches and the line of the report.
pub fn package_batches_513(dir: &str, w2: bool, numar: usize, context: usize, per_step: usize, steps: usize, tokens: bool) -> Result<(am::Loturi513, String), String> {
    let (w, line) = package(dir)?;
    // P6-581: the package's own sequence when its `SHA256SUMS` lists `index.json`, otherwise the data folder (W2 on the board).
    let (ix, what) = am::package_data_513(dir, w2)?;
    // P6-599 (K5): both phases read the same list, so they carry the same fingerprint (`ckpt_513_after_patches` keeps it).
    let fp = am::data_fingerprint_513(dir, &ix)?;
    let k = w.k;
    let mut l = if tokens {
        am::windows_batches_513(&w, ix, numar, context, per_step, steps, &what, k)?
    } else {
        am::Loturi513::bucati(format!("{}; ferestrele fazei pe bucati (P6-519), K = {}", what, k), Bucati513::new(&w, ix, numar, context, per_step, steps)?)
    };
    l.data_sha = Some(fp);
    // The first batch read now: a disk that cannot give it stops the row before anything is sent.
    l.batch(0).map_err(|e| format!("lotul pasului 1: {}", e))?;
    Ok((l, format!("{}; acum {}: {} pasi x {} loturi x {} ferestre de {} simboluri", line, if tokens { "pe simboluri" } else { "pe bucati" }, steps, per_step, numar, context + if tokens { 1 } else { k as usize })))
}

/// `--proba`, the drum of `--faza-bucati` (step 5): a package on the disk (`/tmp`: the recipe of the T433 fixture, the list
/// `w`, `SHA256SUMS`) read for both phases = the list's windows; a list changed after `SHA256SUMS` was written is refused.
fn proba_package(w: &Windows, list: &[u8], ix: &Index, context: usize, steps: usize) -> Result<String, String> {
    const DIR: &str = "/tmp/pachet-bucati";
    let recipe = super::antrenare_reteta::FIXTURE.as_bytes();
    let sha = super::antrenare::sha256_hex;
    let put = |n: &str, b: &[u8]| -> Result<(), String> {
        use crate::fs::{self, FsError, Kind};
        let path = format!("{}/{}", DIR, n);
        let made = match fs::create(&path, Kind::File) {
            Err(FsError::AlreadyExists) => fs::truncate(&path, 0),
            r => r,
        };
        made.and_then(|_| fs::write(&path, 0, b).map(|_| ())).map_err(|e| format!("{}: {}", path, e.message()))
    };
    let _ = crate::fs::create_dirs(DIR);
    put("reteta.json", recipe)?;
    put("ferestre.bin", list)?;
    put("SHA256SUMS", format!("{}  ferestre.bin\n{}  reteta.json\n", sha(list), sha(recipe)).as_bytes())?;
    let read = |tokens: bool, steps: usize| package_batches_513(DIR, false, 6, context, 4, steps, tokens).map(|(l, _)| l);
    let (patches, tokens) = (read(false, steps)?, read(true, steps)?);
    for k in 0..steps * 4 {
        let (p, t) = (patches.batch(k)?.0, tokens.batch(k)?);
        for j in 0..6 {
            let s = w.start(k * 6 + j).map_or(0, |s| s as u64);
            let data = date_bucati::slice(ix, s, s + context as u64 + 4)?;
            if p[j * (context + 4)..(j + 1) * (context + 4)] != data[..] || t.0[j * context..(j + 1) * context] != data[..context] || t.1[j * context..(j + 1) * context] != data[1..context + 1] {
                return Err(format!("pachetul de pe disc: lotul {}, fereastra {} nu e cea din lista", k, j));
            }
        }
    }
    let long = read(false, steps + 1).is_err() && read(true, steps + 1).is_err();
    let mut bad = list.to_vec();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    put("ferestre.bin", &bad)?;
    if !long || read(false, steps).is_ok() || read(true, steps).is_ok() {
        return Err(String::from("pachetul de pe disc: o lista schimbata sau prea scurta a fost primita"));
    }
    Ok(format!("{}: proba: pachetul cu K = 4 citit de pe disc pentru --faza-bucati: {} loturi pe bucati si {} pe simboluri = lista, ACEIASI BITI; refuzate: lista schimbata, prea putini pasi", NAME, steps * 4, steps * 4))
}

/// P6-581 (K-C1): a package that brings its own sequence (`index.json` in `SHA256SUMS`, as Kronos's `S218_kc1_t304`): the
/// data's chunks + one new chunk next to the package (`bucata_sir.bin`, the first 1 000 symbols backwards). Read: the
/// index of the package, the old chunks from the data folder, the new one from the package, the whole sequence checked;
/// the windows = the list's, ACEIASI BITI; refused: `index.json` changed after `SHA256SUMS`, the new chunk changed. The
/// data folder's own `index.json` is not touched (its SHA-256 before = after).
fn proba_stream(w: &Windows, list: &[u8], ix: &Index, context: usize, steps: usize) -> Result<String, String> {
    use cyber_crypto::{sha2::Sha256, Digest};
    const DIR: &str = "/tmp/pachet-sir";
    const NEW: &str = "bucata_sir.bin";
    let sha = super::antrenare::sha256_hex;
    let put = |n: &str, b: &[u8]| -> Result<(), String> {
        use crate::fs::{self, FsError, Kind};
        let path = format!("{}/{}", DIR, n);
        let made = match fs::create(&path, Kind::File) {
            Err(FsError::AlreadyExists) => fs::truncate(&path, 0),
            r => r,
        };
        made.and_then(|_| fs::write(&path, 0, b).map(|_| ())).map_err(|e| format!("{}: {}", path, e.message()))
    };
    let w2_index = |ix: &Index| crate::fs::read_all(&format!("{}/index.json", ix.dir)).map(|b| sha(&b)).map_err(|e| format!("index.json al datelor: {}", e.message()));
    let before = w2_index(ix)?;
    // The new chunk: symbols of the data, backwards, in the data's width.
    let n = 1000u64.min(ix.total);
    let mut syms = date_bucati::slice(ix, 0, n)?;
    syms.reverse();
    let mut chunk = Vec::with_capacity((n * ix.width) as usize);
    for v in &syms {
        if ix.width == 2 { chunk.extend_from_slice(&(*v as i16).to_le_bytes()) } else { chunk.extend_from_slice(&(*v as i32).to_le_bytes()) }
    }
    // The whole sequence's SHA-256: the data's chunks in order, then the new one.
    let mut all = Sha256::new();
    let mut rows = Vec::new();
    for c in &ix.chunks {
        date_bucati::sha256_file(&c.path, Some(&mut all))?;
        rows.push(format!("{{\"fisier\": \"{}\", \"inceput\": {}, \"simboluri\": {}, \"sha256\": \"{}\"}}", c.file, c.start, c.symbols, c.sha256));
    }
    all.update(&chunk);
    let mut tot = [0u8; 32];
    all.finish_into(&mut tot);
    let tot: String = tot.iter().map(|b| format!("{:02x}", b)).collect();
    rows.push(format!("{{\"fisier\": \"{}\", \"inceput\": {}, \"simboluri\": {}, \"sha256\": \"{}\"}}", NEW, ix.total, n, sha(&chunk)));
    let tok = ix.tokenizer_sha256.as_ref().map_or(String::new(), |t| format!(", \"tokenizer\": {{\"sha256\": \"{}\"}}", t));
    let index = format!(
        "{{\"versiune\": 1, \"tip\": \"{}\", \"ordine_octeti\": \"little\", \"simboluri_total\": {}, \"sha256_tot\": \"{}\"{}, \"bucati\": [{}]}}\n",
        ix.type_name, ix.total + n, tot, tok, rows.join(", ")
    );
    let recipe = super::antrenare_reteta::FIXTURE.as_bytes();
    let _ = crate::fs::create_dirs(DIR);
    put("reteta.json", recipe)?;
    put("ferestre.bin", list)?;
    put(NEW, &chunk)?;
    put("index.json", index.as_bytes())?;
    put("SHA256SUMS", format!("{}  ferestre.bin\n{}  index.json\n{}  reteta.json\n", sha(list), sha(index.as_bytes()), sha(recipe)).as_bytes())?;
    let (got, line) = am::package_data_513(DIR, false)?;
    if !line.contains("1 langa pachet") || got.total != ix.total + n {
        return Err(format!("sirul pachetului: nu e citit din pachet: {}", line));
    }
    if date_bucati::slice(&got, ix.total, ix.total + n)? != syms || date_bucati::slice(&got, 0, n)? != date_bucati::slice(ix, 0, n)? {
        return Err(String::from("sirul pachetului: simbolurile citite nu sunt ale bucatilor"));
    }
    let (patches, _) = package_batches_513(DIR, false, 6, context, 4, steps, false)?;
    let (tokens, _) = package_batches_513(DIR, false, 6, context, 4, steps, true)?;
    for k in 0..steps * 4 {
        let (p, t) = (patches.batch(k)?.0, tokens.batch(k)?);
        for j in 0..6 {
            let s = w.start(k * 6 + j).map_or(0, |s| s as u64);
            let data = date_bucati::slice(ix, s, s + context as u64 + 4)?;
            if p[j * (context + 4)..(j + 1) * (context + 4)] != data[..] || t.0[j * context..(j + 1) * context] != data[..context] || t.1[j * context..(j + 1) * context] != data[1..context + 1] {
                return Err(format!("sirul pachetului: lotul {}, fereastra {} nu e cea din lista", k, j));
            }
        }
    }
    // Refused: index.json changed after SHA256SUMS; the new chunk changed (the whole check).
    let mut bad = index.clone().into_bytes();
    let at = bad.len() - 1;
    bad[at] = b' ';
    put("index.json", &bad)?;
    let bad_index = am::package_data_513(DIR, false).is_err();
    put("index.json", index.as_bytes())?;
    let mut bad = chunk.clone();
    bad[0] ^= 1;
    put(NEW, &bad)?;
    let bad_chunk = am::package_data_513(DIR, false).is_err();
    put(NEW, &chunk)?;
    if !bad_index || !bad_chunk {
        return Err(format!("sirul pachetului: primit gresit (index schimbat refuzat: {}, bucata schimbata refuzata: {})", bad_index, bad_chunk));
    }
    if w2_index(ix)? != before {
        return Err(String::from("sirul pachetului: index.json al datelor s-a schimbat"));
    }
    Ok(format!(
        "{}: proba: sirul pachetului (P6-581): {} bucati din dosarul datelor + 1 langa pachet, {} simboluri, verificate; loturile = lista, ACEIASI BITI; refuzate: index.json schimbat, bucata schimbata; index.json al datelor neatins",
        NAME, ix.chunks.len(), ix.total + n
    ))
}

fn run(dir: &str, at: Option<usize>) -> Result<Vec<String>, String> {
    let (w, line) = package(dir)?;
    let (ix, what) = am::package_data_513(dir, true)?;
    let mut out = alloc::vec![line, format!("{}: {}", NAME, what)];
    out.extend(check(&w, &ix, &what, at.unwrap_or(w.steps as usize / 2))?);
    out.push(format!("{}: TRECE", NAME));
    Ok(out)
}

/// `--proba`: a list of Kronos's shape (lot 12 x 2, context 512, K 4) made in memory over the data on the disk.
fn proba() -> Result<Vec<String>, String> {
    const STEPS: usize = 4;
    const CONTEXT: usize = 512;
    let (ix, what) = am::windows_data_513(false)?;
    let n = STEPS * 24;
    let room = ix.total.checked_sub(CONTEXT as u64 + 4).filter(|r| *r > 0).ok_or("datele sunt mai scurte decat o fereastra")?;
    let mut g = Mt19937::new(1163);
    let starts: Vec<i64> = (0..n).map(|_| g.randint(room) as i64).collect();
    let groups: Vec<u8> = (0..n).map(|i| (i % 2) as u8).collect();
    let write = |k: u32, st: &[i64]| gpu_compute::kfe1::write(STEPS as u64, 2, 12, CONTEXT as u32, k, &["en", "ro"], st, &groups).map_err(|e| format!("{}", e));
    let make = |k: u32, st: &[i64]| -> Result<Windows, String> { Windows::parse(&write(k, st)?).map_err(|e| format!("{}", e)) };
    let w = make(4, &starts)?;
    let on_patches = |w: &Windows, numar: usize, steps: usize| Bucati513::new(w, ix.clone(), numar, CONTEXT, 4, steps).is_err();
    let on_tokens = |w: &Windows, k: u32| am::windows_batches_513(w, ix.clone(), 6, CONTEXT, 4, STEPS, &what, k).is_err();
    // A window 515 symbols before the end: whole in tokens (513), cut in patches (516).
    let mut edge = starts.clone();
    edge[n - 1] = ix.total as i64 - 515;
    let edge = make(4, &edge)?;
    let refused = [on_patches(&make(1, &starts)?, 6, STEPS), on_patches(&make(3, &starts)?, 6, STEPS), on_patches(&make(8, &starts)?, 6, STEPS), on_patches(&w, 5, STEPS), on_patches(&w, 6, STEPS + 1), on_patches(&edge, 6, STEPS), on_tokens(&w, 1)];
    if refused.iter().any(|r| !r) || on_tokens(&edge, 4) {
        return Err(format!("o lista gresita a fost primita (K 1 / K 3 / K 8 / alta forma / prea putini pasi / fereastra taiata / K 4 pe drumul fara bucati refuzate: {:?}) sau una buna refuzata", refused));
    }
    // Lot 6 x 4 = Kronos's lot 12 x 2, window after window.
    let (six, twelve) = (Bucati513::new(&w, ix.clone(), 6, CONTEXT, 4, STEPS)?, Bucati513::new(&w, ix.clone(), 12, CONTEXT, 2, STEPS)?);
    for step in 0..STEPS {
        for m in 0..2 {
            let mut two = six.micro(step, 2 * m)?;
            two.extend(six.micro(step, 2 * m + 1)?);
            if two != twelve.micro(step, m)? {
                return Err(format!("pasul {}: lot 6 x 4 nu are ferestrele lui lot 12 x 2", step));
            }
        }
    }
    let mut out = check(&w, &ix, &what, 2)?;
    out.push(format!("{}: proba: refuzate {} din {}; lot 6 x 4 = lot 12 x 2, {} pasi, ACEIASI BITI", NAME, refused.iter().filter(|r| **r).count(), refused.len(), STEPS));
    out.push(proba_package(&w, &write(4, &starts)?, &ix, CONTEXT, STEPS)?);
    out.push(proba_stream(&w, &write(4, &starts)?, &ix, CONTEXT, STEPS)?);
    out.push(format!("{}: proba: TRECE", NAME));
    Ok(out)
}

pub fn command(args: &[&str]) -> Vec<String> {
    let r = match args {
        ["--proba"] => proba(),
        [dir] if !dir.starts_with("--") => run(dir, None),
        [dir, "--trecere", at] if !dir.starts_with("--") => match at.parse::<usize>() {
            Ok(at) => run(dir, Some(at)),
            Err(_) => return alloc::vec![String::from(USAGE)],
        },
        _ => return alloc::vec![String::from(USAGE)],
    };
    r.unwrap_or_else(|e| alloc::vec![format!("{}: REFUZAT: {}", NAME, e)])
}
