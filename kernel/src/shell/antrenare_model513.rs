//! P6-432 a (C-197, the centre's notes of 10 Dec 19:40 point b and 22:10): the model of a long #513 run as a KGR1 F32
//! file, so that the OS's own processor engine (`run kronos --model <file> --examen <text>`, P6-148: Kronos's bpb exam,
//! AVX2 + FMA on every processor) grades it on a text the run never saw — the centre's choice (B) "on the processor,
//! nothing new on the board" with set (2) "Kronos's Romanian validation text, tokenized in the OS". The tokenizer is
//! the #513 one already in the OS (`tokenizer.bpe` inside `kronos_513_q8_0.kgr`, `user/src/bpe.rs`, P6-27b).
//!
//!   antrenare model-513                  the last #513 checkpoint (`/disk/antrenare/punct-513/punct.ck`, else the
//!                                        SIMULARE one in /tmp) -> `model_513_pas_<N>.kgr` next to it
//!   antrenare model-513 <punct.ck>       the same from that checkpoint
//!   ... --referinta                      also `model_513_pas_<N>.ref` (KREF v1, as `tools/kgr-mini.py`): logits and a
//!                                        greedy continuation of two fixed sequences from Cyber-GPU's F32 oracle
//!                                        (`train::logits`), for `run kronos --verifica <model> <ref>`. Only for small
//!                                        models: the kernel is soft-float, #513 itself would take hours.
//!
//! Why not the loss on the processor inside the kernel (the first plan of P6-432): the kernel is built soft-float
//! (`x86_64-unknown-none`), so #513's forward pass (~0.6 TFLOP per batch of 6 x 512) would take hours per batch; the
//! user programs have the vector registers and the threads. The same file is also what Kronos's way back needs
//! (`integrare/kronos/PACHET_OS.md`: "KGR1 F32 ... the model from the OS graded in Windows"). P6-554: the model of a run
//! from a Kronos package also carries every key of its `start_f32.kgr` (`kronos.setari`, `kronos.vocabular`,
//! `kronos.ordine`, `kronos.metadata`), so Windows grades it as it is; a golden-step start has none to carry.
//!
//! Reads only the checkpoint and the start of one `.kgr` (its keys). Writes only `<dir>/model_513_pas_<N>.kgr` (and
//! `.ref`) next to the checkpoint, through `<name>.part` renamed at the end (a cut leaves no half model under the real
//! name); an older file of the same name is replaced only when it holds the same weights (the same checkpoint written
//! again). P6-556: the same row run twice may stop at the same step with other weights; the second model then goes to
//! `model_513_pas_<N>-2.kgr`, and that one is "the model of the last run". Nothing else is deleted or changed. Nothing
//! is sent to the board.

use super::antrenare_mini::{StartKeys, PACHET_513_DIR};
use super::punct_control as pc;
use crate::drivers::gpu_i14::{CKPT_513_KIND, CKPT_513_PATH, CKPT_513_PATH_SIM, CKPT_513_PROBE_PATH, CKPT_513_PROBE_PATH_SIM};
use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};
use gpu_compute::kgr1::{self, OwnedValue};
use gpu_compute::train::{self, Arch, Batch};

const P: &str = "antrenare model-513";
const USAGE: &str = "folosire: antrenare model-513 [<punct.ck>] [--referinta] (modelul ultimului punct de control #513 ca KGR1 F32, langa punct; examenul: run kronos --model <fisier> --examen <text>)";

/// Where the tokenizer is looked for: a `.kgr` with the same vocabulary and a `tokenizer.bpe` key (the #513 one first).
const TOKENIZER_DIRS: [&str; 2] = ["/usb/kronos", "/disk/kronos"];
const TOKENIZER_FIRST: &str = "kronos_513_q8_0.kgr";
/// The most bytes read from the start of a `.kgr` to find its keys (the w2 tokenizer is ~215 KB).
const KEYS_MAX: usize = 16 << 20;
/// `--referinta` only below this many weights (the soft-float kernel: the small SIMULARE model has ~1.1 M).
const REF_MAX_PARAMS: usize = 4 << 20;
/// Bytes written at a time.
const BLOCK: usize = 4 << 20;

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

fn now_ms() -> u64 {
    crate::time::since_boot_us().unwrap_or(0) / 1000
}

/// `antrenare model-513 [<punct.ck>] [--referinta]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let reference = args.contains(&"--referinta");
    let rest: Vec<&str> = args.iter().copied().filter(|a| *a != "--referinta").collect();
    let path = match rest.as_slice() {
        [] => {
            if pc::head(CKPT_513_PATH).is_ok() {
                String::from(CKPT_513_PATH)
            } else {
                String::from(CKPT_513_PATH_SIM)
            }
        }
        [p] if !p.starts_with("--") => String::from(*p),
        _ => return vec![String::from(USAGE)],
    };
    let mut rows = Vec::new();
    if reference {
        rows.push(format!("{}: semnatura punctului si scriitorul KREF, verificate fara punct: {}", P, if self_test() { "MERGE" } else { "GRESIT" }));
    }
    if let Err(e) = run(&path, reference, &mut rows) {
        rows.push(format!("{}: REFUZAT: {}", P, e));
    }
    rows
}

/// The arch of a #513 checkpoint's signature (`vocabular V E e capete h straturi l context c; ...`, P6-426).
pub fn arch_of_signature(sig: &str) -> Option<Arch> {
    let head = sig.split(';').next()?;
    let w: Vec<&str> = head.split_whitespace().collect();
    let num = |key: &str| -> Option<usize> {
        let i = w.iter().position(|x| *x == key)?;
        w.get(i + 1)?.parse().ok()
    };
    let a = Arch { vocab: num("vocabular")?, n_emb: num("E")?, heads: num("capete")?, layers: num("straturi")?, ctx: num("context")? };
    (a.vocab > 0 && a.ctx > 0 && a.layers > 0 && a.heads > 0 && a.n_emb.is_multiple_of(a.heads)).then_some(a)
}

/// The keys of the first `.kgr` (in `dirs`, the #513 file first) whose `vocabular` is `vocab` and which has a
/// `tokenizer.bpe`: (the file, the tokenizer text). Only the start of every file is read.
fn find_tokenizer(dirs: &[&str], vocab: usize) -> Result<(String, String), String> {
    let mut tried = Vec::new();
    for d in dirs {
        let Ok(list) = fs::list(d) else { continue };
        let mut names: Vec<String> = list.into_iter().filter(|(n, k)| *k == Kind::File && n.ends_with(".kgr")).map(|(n, _)| n).collect();
        names.sort_by_key(|n| (n != TOKENIZER_FIRST, n.clone()));
        for n in names {
            let p = format!("{}/{}", d, n);
            match tokenizer_of(&p, vocab) {
                Ok(t) => return Ok((p, t)),
                Err(e) => tried.push(format!("{} ({})", p, e)),
            }
        }
    }
    Err(if tried.is_empty() {
        format!("niciun fisier .kgr in {} (tokenizerul #513 sta in kronos_513_q8_0.kgr)", dirs.join(", "))
    } else {
        format!("niciun .kgr cu vocabularul {} si tokenizer: {}", vocab, tried.join("; "))
    })
}

/// The tokenizer text of one `.kgr` when its vocabulary is `vocab` (its start read in growing pieces).
fn tokenizer_of(path: &str, vocab: usize) -> Result<String, String> {
    let size = fs::size(path).map_err(|e| e.message())? as usize;
    let mut want = (1usize << 20).min(size);
    loop {
        let mut buf = vec![0u8; want];
        let got = fs::read(path, 0, &mut buf).map_err(|e| e.message())?;
        buf.truncate(got);
        match kgr1::read_keys(&buf) {
            Ok(keys) => {
                let v = keys.iter().find(|(k, _)| k == "vocabular").map(|(_, v)| v.clone());
                if v != Some(OwnedValue::Int(vocab as i64)) {
                    return Err(format!("vocabularul {:?}", v));
                }
                return match keys.into_iter().find(|(k, _)| k == "tokenizer.bpe") {
                    Some((_, OwnedValue::Text(t))) => Ok(t),
                    _ => Err(String::from("fara tokenizer.bpe")),
                };
            }
            Err(_) if want < size.min(KEYS_MAX) => want = (want * 4).min(size).min(KEYS_MAX),
            Err(e) => return Err(format!("cheile nu se pot citi: {:?}", e)),
        }
    }
}

/// Writes `parts` (produced one at a time) to `<path>.part`, renames it to `path`; returns (bytes, SHA-256).
fn write_atomic(path: &str, parts: &mut dyn FnMut(&mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String>) -> Result<(u64, String), String> {
    let tmp = format!("{}.part", path);
    if fs::size(&tmp).is_ok() {
        fs::remove(&tmp).map_err(|e| format!("{}: {}", tmp, e.message()))?;
    }
    fs::create(&tmp, Kind::File).map_err(|e| format!("{}: {}", tmp, e.message()))?;
    let mut h = Sha256::new();
    let mut at = 0u64;
    let mut put = |b: &[u8]| -> Result<(), String> {
        for piece in b.chunks(BLOCK) {
            let n = fs::write(&tmp, at, piece).map_err(|e| format!("scrierea in {}: {}", tmp, e.message()))?;
            if n != piece.len() {
                return Err(format!("scrierea in {}: {} octeti din {} (disc plin?)", tmp, n, piece.len()));
            }
            h.update(piece);
            at += n as u64;
            let _ = crate::shell::auto::push_safety_clock(120_000);
        }
        Ok(())
    };
    if let Err(e) = parts(&mut put) {
        let _ = fs::remove(&tmp);
        return Err(e);
    }
    let _ = fs::flush(&tmp);
    if fs::size(path).is_ok() {
        fs::remove(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("{} -> {}: {}", tmp, path, e.message()))?;
    let _ = fs::flush(path);
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok((at, hex(&d)))
}

/// The SHA-256 of a file read back from the disk.
fn sha_of_file(path: &str) -> Result<(u64, String), String> {
    let size = fs::size(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut at = 0u64;
    while at < size {
        let n = fs::read(path, at, &mut buf).map_err(|e| format!("{}: {}", path, e.message()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        at += n as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok((at, hex(&d)))
}

/// The two fixed sequences of `--referinta` (deterministic, every id in the vocabulary, inside the context).
fn ref_sequences(a: &Arch) -> Vec<Vec<u32>> {
    let v = a.vocab as u64;
    let len1 = a.ctx.min(12);
    let len2 = a.ctx.min(5);
    vec![
        (0..len1 as u64).map(|i| ((i * 7919 + 13) % v) as u32).collect(),
        (0..len2 as u64).map(|i| ((i * 104_729 + 1_000) % v) as u32).collect(),
    ]
}

/// The logits of `ids` (one sequence) from Cyber-GPU's F32 oracle.
fn oracle_logits(a: &Arch, params: &[Vec<f32>], ids: &[u32]) -> Result<Vec<f32>, String> {
    let targets = vec![0u32; ids.len()];
    let b = Batch { inputs: ids, targets: &targets, batch: 1, len: ids.len() };
    train::logits(a, params, &b).map_err(|e| format!("oracolul: {:?}", e))
}

fn argmax(row: &[f32]) -> u32 {
    let mut best = 0usize;
    for (i, &x) in row.iter().enumerate() {
        if x > row[best] {
            best = i;
        }
    }
    best as u32
}

/// KREF v1 (`tools/kgr-mini.py`, read by `kronos --verifica`): "KREF", 1, vocab, n; per sequence: len, ngen, ids,
/// len x vocab logits, ngen greedy ids (recomputed from the whole prefix every time).
pub fn kref(a: &Arch, params: &[Vec<f32>], seqs: &[Vec<u32>], ngen: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let u = |o: &mut Vec<u8>, x: u32| o.extend_from_slice(&x.to_le_bytes());
    out.extend_from_slice(b"KREF");
    u(&mut out, 1);
    u(&mut out, a.vocab as u32);
    u(&mut out, seqs.len() as u32);
    for ids in seqs {
        let ngen = ngen.min(a.ctx + 1 - ids.len());
        let l = oracle_logits(a, params, ids)?;
        u(&mut out, ids.len() as u32);
        u(&mut out, ngen as u32);
        ids.iter().for_each(|&x| u(&mut out, x));
        l.iter().for_each(|&x| u(&mut out, x.to_bits()));
        let mut seq = ids.clone();
        let mut next = argmax(&l[(ids.len() - 1) * a.vocab..]);
        for k in 0..ngen {
            u(&mut out, next);
            if k + 1 == ngen {
                break;
            }
            seq.push(next);
            let l = oracle_logits(a, params, &seq)?;
            next = argmax(&l[(seq.len() - 1) * a.vocab..]);
        }
    }
    Ok(out)
}

fn run(path: &str, reference: bool, rows: &mut Vec<String>) -> Result<(), String> {
    let t0 = now_ms();
    let h = pc::head(path).map_err(|e| format!("punctul de control {}: {}", path, e))?;
    if h.get("fel") != Some(CKPT_513_KIND) {
        return Err(format!("{} nu e un punct de control #513 (fel {:?}, astept {})", path, h.get("fel"), CKPT_513_KIND));
    }
    let sig = String::from(h.get("semnatura").unwrap_or(""));
    let a = arch_of_signature(&sig).ok_or_else(|| format!("semnatura punctului nu spune modelul: {:?}", sig))?;
    let done: usize = h.get("pas").and_then(|x| x.parse().ok()).filter(|&d| d > 0).ok_or("punctul nu spune pasul")?;
    let specs = a.tensors();
    let n_params: usize = specs.iter().map(|s| s.elements()).sum();
    if reference && n_params > REF_MAX_PARAMS {
        return Err(format!(
            "--referinta doar pentru modele mici (cel mult {} greutati; acesta are {}): nucleul calculeaza fara registre vectoriale, #513 ar dura ore",
            REF_MAX_PARAMS, n_params
        ));
    }
    // P6-554: the keys of the run's start, from the package on the disk when it is still that one.
    let start_sha = h.get("start").map(String::from);
    let start = match start_sha.as_deref().map(|want| start_of_package(PACHET_513_DIR, want)) {
        None => None,
        Some(Ok(k)) => Some(k),
        Some(Err(why)) => {
            let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
            if let Some(model) = exported_model(dir, done, &sig, start_sha.as_deref()) {
                // Written by the run itself, with its start's keys: never replaced by a poorer one.
                rows.push(format!("{}: GATA: modelul pasului {} e deja scris: {}; ramane asa (startul rularii nu mai e pe disc: {})", P, done, model, why));
                return Ok(());
            }
            rows.push(format!("{}: cheile kronos.* ale startului NU se pot pune: {}; modelul se scrie fara ele", P, why));
            None
        }
    };
    // The tokenizer before the GiB of the checkpoint: a missing one stops early.
    let (tok_file, tok) = find_tokenizer(&TOKENIZER_DIRS, a.vocab)?;
    let mut c = pc::load(path)?;
    let i = c.tensors.iter().position(|(k, _)| k == "greutati").ok_or("punctul nu are greutati")?;
    let w = core::mem::take(&mut c.tensors[i].1);
    let losses = c.tensors.iter().find(|(k, _)| k == "pierderi").map(|(_, v)| v.clone()).unwrap_or_default();
    drop(c);
    if w.len() != n_params {
        return Err(format!("punctul are {} greutati, modelul din semnatura {}", w.len(), n_params));
    }
    let bad = w.iter().filter(|x| !x.is_finite()).count();
    if bad != 0 {
        return Err(format!("{} greutati nu sunt numere: modelul nu se scrie", bad));
    }
    rows.push(format!(
        "{}: punctul {} (dupa pasul {}; pierderea ultimului pas {}): {} greutati in {} tensori; modelul: vocabular {}, E {}, {} capete, {} straturi, context {}; tokenizerul din {} ({} octeti)",
        P,
        path,
        done,
        losses.last().map_or(String::from("-"), |l| format!("{:.4}", l)),
        n_params,
        specs.len(),
        a.vocab,
        a.n_emb,
        a.heads,
        a.layers,
        a.ctx,
        tok_file,
        tok.len()
    ));
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let out = write_model_with(P, dir, done, &sig, start_sha.as_deref(), start.as_ref(), &a, &w, &tok, rows)?;
    if reference {
        let mut params = Vec::with_capacity(specs.len());
        let mut o = 0usize;
        for s in &specs {
            params.push(w[o..o + s.elements()].to_vec());
            o += s.elements();
        }
        let r0 = now_ms();
        let seqs = ref_sequences(&a);
        let kr = kref(&a, &params, &seqs, 3)?;
        let ref_path = format!("{}.ref", out.strip_suffix(".kgr").unwrap_or(&out));
        let (rb, rsha) = write_atomic(&ref_path, &mut |put| put(&kr))?;
        rows.push(format!(
            "{}: referinta KREF (oracolul F32 al Cyber-GPU, {} secvente de {} simboluri, 3 simboluri greedy): {} ({} octeti, SHA-256 {}..., {} ms); verificarea: run kronos --verifica {} {}",
            P,
            seqs.len(),
            seqs.iter().map(|s| format!("{}", s.len())).collect::<Vec<_>>().join(" si "),
            ref_path,
            rb,
            &rsha[..16],
            now_ms().saturating_sub(r0),
            out,
            ref_path
        ));
    }
    rows.push(format!(
        "{}: GATA in {} ms. Examenul pe procesor (biti pe octet, ca Kronos): run kronos --model {} --examen <text>",
        P,
        now_ms().saturating_sub(t0),
        out
    ));
    Ok(())
}

/// P6-471 (C-201 p.1): the `sursa` key of the model of a #513 checkpoint after `done` steps of the run `sig` (the same
/// text for `antrenare model-513` and for the model a long run writes at its end, so either proves the export).
/// P6-554: `start` = the SHA-256 of the package start the run began from (the checkpoint's `start`), so two seeds of the
/// same row never pass for one another; without it (a golden-step start, an older checkpoint) the text is the old one.
pub fn model_sursa(done: usize, sig: &str, start: Option<&str>) -> String {
    let from = start.map_or(String::new(), |s| format!("; startul {}", s.get(..16).unwrap_or(s)));
    format!("antrenat in OS: #513 pe placa, {} pasi ({}{}); P6-432", done, sig, from)
}

/// P6-554: the keys of the `start_f32.kgr` in the package folder `dir`, only when the file's SHA-256, computed again, is
/// `want` (the start the run began from).
fn start_of_package(dir: &str, want: &str) -> Result<StartKeys, String> {
    let p = format!("{}/start_f32.kgr", dir);
    fs::size(&p).map_err(|e| format!("{}: {}", p, e.message()))?;
    let (_, sha) = sha_of_file(&p)?;
    if sha != want {
        return Err(format!("pachetul din {} are alt start ({}..., rularea {}...)", dir, &sha[..16], want.get(..16).unwrap_or(want)));
    }
    Ok(StartKeys { sha, keys: keys_of(&p)? })
}

/// P6-554: the keys of the model `sursa` trained from `start`: all the start's, in its order, only `sursa` replaced
/// (`kgr1::carry_keys` checks the shape and the `kronos.*` keys); `tokenizer.bpe` = `tok` when the start has none.
fn carried_keys(start: &StartKeys, a: &Arch, sursa: &str, tok: &str) -> Result<Vec<(String, OwnedValue)>, String> {
    let mut keys = kgr1::carry_keys(&start.keys, a, sursa).map_err(|e| format!("{}", e))?;
    match keys.iter_mut().find(|(k, _)| k == "tokenizer.bpe") {
        Some((_, OwnedValue::Text(t))) if !t.is_empty() => {}
        Some((_, v)) => *v = OwnedValue::Text(String::from(tok)),
        None => keys.push((String::from("tokenizer.bpe"), OwnedValue::Text(String::from(tok)))),
    }
    Ok(keys)
}

/// P6-471: the keys of a `.kgr` (its start read in growing pieces, at most `KEYS_MAX`).
fn keys_of(path: &str) -> Result<Vec<(String, OwnedValue)>, String> {
    let size = fs::size(path).map_err(|e| e.message())? as usize;
    let mut want = (1usize << 20).min(size);
    loop {
        let mut buf = vec![0u8; want];
        let got = fs::read(path, 0, &mut buf).map_err(|e| e.message())?;
        buf.truncate(got);
        match kgr1::read_keys(&buf) {
            Ok(keys) => return Ok(keys),
            Err(_) if want < size.min(KEYS_MAX) => want = (want * 4).min(size).min(KEYS_MAX),
            Err(e) => return Err(format!("cheile nu se pot citi: {:?}", e)),
        }
    }
}

/// P6-471: whether the `.kgr` at `path` is the model of `sursa` (its `sursa` key, exactly).
fn is_model_of(path: &str, sursa: &str) -> bool {
    keys_of(path).is_ok_and(|keys| keys.iter().any(|(k, v)| k == "sursa" && *v == OwnedValue::Text(String::from(sursa))))
}

/// The file of the `k`-th model of the step `done` (k from 1): `model_513_pas_<done>.kgr`, then `-2`, `-3`, ...
fn model_name(done: usize, k: usize) -> String {
    if k == 1 { format!("model_513_pas_{}.kgr", done) } else { format!("model_513_pas_{}-{}.kgr", done, k) }
}

/// P6-471 (C-201 p.1 a): the model file in `dir` already written from the checkpoint of `sig` after `done` steps
/// (`model_513_pas_<done>.kgr` or one of its `-<k>` siblings, whose `sursa` key is that checkpoint's), if any. P6-556:
/// the newest one (the largest k): the same row run twice writes the same `sursa` when both runs stop at the same step.
pub fn exported_model(dir: &str, done: usize, sig: &str, start: Option<&str>) -> Option<String> {
    newest_of(dir, done, &model_sursa(done, sig, start))
}

fn newest_of(dir: &str, done: usize, sursa: &str) -> Option<String> {
    (1..MODELS_MAX).rev().map(|k| format!("{}/{}", dir, model_name(done, k))).find(|p| fs::size(p).is_ok() && is_model_of(p, sursa))
}

/// P6-556: whether the last bytes of the model at `path` are the weights `w` (a KGR1 F32 file ends with them), so the keys
/// in front may differ.
fn same_weights(path: &str, specs: &[train::TensorSpec], w: &[f32]) -> Result<bool, String> {
    let bad = |e: fs::FsError| format!("{}: {}", path, e.message());
    let Some(mut at) = fs::size(path).map_err(bad)?.checked_sub(kgr1::data_bytes(specs)) else { return Ok(false) };
    let mut o = 0usize;
    let mut buf = vec![0u8; BLOCK];
    for s in specs {
        let n = s.elements();
        for want in kgr1::tensor_bytes(&w[o..o + n]).chunks(BLOCK) {
            let mut have = 0usize;
            while have < want.len() {
                let got = fs::read(path, at, &mut buf[have..want.len()]).map_err(bad)?;
                if got == 0 {
                    return Ok(false);
                }
                have += got;
                at += got as u64;
            }
            if &buf[..want.len()] != want {
                return Ok(false);
            }
            let _ = crate::shell::auto::push_safety_clock(120_000);
        }
        o += n;
    }
    Ok(true)
}

/// P6-549: the model written from the last #513 checkpoint on the own disk, when that run is over: found by the
/// checkpoint's signature, so a model of the same step from another run is never taken.
pub fn last_model() -> Result<String, String> {
    let h = pc::head(CKPT_513_PATH)?;
    if h.get("fel") != Some(CKPT_513_KIND) {
        return Err(format!("{} nu e un punct #513", CKPT_513_PATH));
    }
    let sig = h.get("semnatura").unwrap_or("-");
    let done: usize = h.get("pas").and_then(|v| v.parse().ok()).ok_or_else(|| format!("{}: pasul nu se citeste", CKPT_513_PATH))?;
    // RO87-1 (hub e25-revizie-os, trecerea 87): the same test as `punct-nou` (`run_end`): the end of a patch phase is not
    // its run's end (T47-3), so `ultimul` / `ultimul-513` say "not finished" there instead of asking for a model.
    if run_end(&h) != Some(true) {
        return Err(format!("antrenarea din {} nu e terminata (pasul {}; oprit: {})", CKPT_513_PATH, done, h.get("oprit").unwrap_or("nu")));
    }
    exported_model(crate::drivers::gpu_i14::CKPT_513_DIR, done, sig, h.get("start"))
        .ok_or_else(|| format!("langa {} nu e modelul pasului {} (`antrenare model-513` il scrie)", CKPT_513_PATH, done))
}

/// One more than the most models of one step.
const MODELS_MAX: usize = 100;

/// P6-471 (C-201 p.1): where the model of `sursa` after `done` steps goes: `model_513_pas_<done>.kgr` when no model of
/// that step is there, else the first free `model_513_pas_<done>-<k>.kgr` — another run's model is never written over.
/// P6-556: the newest model of the same `sursa` is replaced only when it has these very weights (the same checkpoint
/// written again, perhaps with other keys); the same row run a second time to the same step gets its own file.
fn model_path(dir: &str, done: usize, sursa: &str, specs: &[train::TensorSpec], w: &[f32]) -> Result<String, String> {
    if let Some(p) = newest_of(dir, done, sursa) {
        // A model that cannot be read back is left alone: the new one gets a name of its own.
        if same_weights(&p, specs, w).unwrap_or(false) {
            return Ok(p);
        }
    }
    // After the last one taken, not in a gap: the largest k stays the newest.
    let last = (1..MODELS_MAX).rev().find(|k| fs::size(&format!("{}/{}", dir, model_name(done, *k))).is_ok()).unwrap_or(0);
    if last + 1 < MODELS_MAX {
        return Ok(format!("{}/{}", dir, model_name(done, last + 1)));
    }
    Err(format!("{}: {} de modele cu pasul {}; nu scriu peste niciunul", dir, MODELS_MAX - 1, done))
}

/// P6-471 (C-201 p.1 c): the KGR1 F32 model of the weights `w` of the run `sig` after `done` steps, in `dir` (the
/// tokenizer found as `antrenare model-513` finds it). P6-554: with the keys of `start`, the package start the run began
/// from. Returns the file written; the rows say what was done.
pub fn write_model(p: &str, dir: &str, done: usize, sig: &str, start: Option<&StartKeys>, w: &[f32], rows: &mut Vec<String>) -> Result<String, String> {
    let a = arch_of_signature(sig).ok_or_else(|| format!("semnatura punctului nu spune modelul: {:?}", sig))?;
    let n_params: usize = a.tensors().iter().map(|s| s.elements()).sum();
    if w.len() != n_params {
        return Err(format!("{} greutati, modelul din semnatura are {}", w.len(), n_params));
    }
    let bad = w.iter().filter(|x| !x.is_finite()).count();
    if bad != 0 {
        return Err(format!("{} greutati nu sunt numere: modelul nu se scrie", bad));
    }
    let (_, tok) = find_tokenizer(&TOKENIZER_DIRS, a.vocab)?;
    write_model_with(p, dir, done, sig, start.map(|s| s.sha.as_str()), start, &a, w, &tok, rows)
}

#[allow(clippy::too_many_arguments)]
fn write_model_with(p: &str, dir: &str, done: usize, sig: &str, start_sha: Option<&str>, start: Option<&StartKeys>, a: &Arch, w: &[f32], tok: &str, rows: &mut Vec<String>) -> Result<String, String> {
    let specs = a.tensors();
    let n_params: usize = specs.iter().map(|s| s.elements()).sum();
    let sursa = model_sursa(done, sig, start_sha);
    let out = model_path(dir, done, &sursa, &specs, w)?;
    // P6-554: a start whose keys cannot be carried never costs the model: it is written with the plain keys, and said.
    let carried = match start.map(|s| carried_keys(s, a, &sursa, tok)) {
        Some(Ok(k)) => Some(k),
        Some(Err(e)) => {
            rows.push(format!("{}: cheile kronos.* ale startului NU s-au putut pune: {}; modelul se scrie fara ele", p, e));
            None
        }
        None => None,
    };
    let keys = carried.as_ref().map_or_else(|| kgr1::kronos_f32_keys(a, &sursa, Some(tok)), |k| kgr1::key_values(k));
    let header = kgr1::header_f32(&keys, &specs);
    let want_bytes = header.len() as u64 + kgr1::data_bytes(&specs);
    let (bytes, sha) = write_atomic(&out, &mut |put| {
        put(&header)?;
        let mut o = 0usize;
        for s in &specs {
            let n = s.elements();
            put(&kgr1::tensor_bytes(&w[o..o + n]))?;
            o += n;
        }
        Ok(())
    })?;
    let (back_bytes, back_sha) = sha_of_file(&out)?;
    let same = back_bytes == bytes && back_sha == sha && bytes == want_bytes;
    rows.push(format!(
        "{}: modelul KGR1 F32 scris: {} ({} octeti, {} MiB; SHA-256 {}), recitit de pe disc: {}",
        p,
        out,
        bytes,
        bytes >> 20,
        sha,
        if same { "ACEIASI OCTETI" } else { "DIFERIT" }
    ));
    if !same {
        return Err(format!("fisierul recitit are {} octeti / SHA-256 {} (astept {} / {})", back_bytes, &back_sha[..16], want_bytes, &sha[..16]));
    }
    if let (Some(want), Some(s)) = (&carried, start) {
        if keys_of(&out)? != *want {
            return Err(String::from("cheile recitite de pe disc nu sunt cele scrise"));
        }
        let back: Vec<&str> = want.iter().map(|(k, _)| k.as_str()).filter(|k| k.starts_with("kronos.")).collect();
        rows.push(format!(
            "{}: cheile startului (SHA-256 {}...) puse in model, recitite de pe disc: {} chei, intre ele {}; se noteaza in Windows asa cum e (P6-554)",
            p,
            &s.sha[..16],
            want.len(),
            back.join(", ")
        ));
    }
    // The file read back as the engines read it: every tensor bit for bit, the keys as written.
    if n_params <= REF_MAX_PARAMS {
        let file = fs::read_all(&out).map_err(|e| format!("{}: {}", out, e.message()))?;
        let back = kgr1::params_for(a, kgr1::read_f32(&file).map_err(|e| format!("recitirea: {:?}", e))?).map_err(|e| format!("recitirea: {:?}", e))?;
        let flat_same = back.iter().flatten().zip(w.iter()).all(|(x, y)| x.to_bits() == y.to_bits()) && back.iter().map(|t| t.len()).sum::<usize>() == n_params;
        rows.push(format!("{}: recitit cu cititorul KGR1 al Cyber-GPU: greutatile {}", p, if flat_same { "ACELEASI BITI" } else { "DIFERITE" }));
        if !flat_same {
            return Err(String::from("greutatile recitite difera"));
        }
    }
    Ok(out)
}

/// P6-471 (C-201 p.1 a): the list's word of agreement that the last #513 checkpoint may be written over by a run of
/// another row: `<dir>/acord-punct-nou.txt` names that checkpoint (its step and signature), so it agrees to exactly that
/// one; the run that uses it renames it to `acord-punct-nou-folosit.txt`.
pub const AGREE_FILE: &str = "acord-punct-nou.txt";
pub const AGREE_USED: &str = "acord-punct-nou-folosit.txt";

/// P6-471: the text of the agreement for the checkpoint `sig` after `done` steps.
pub fn agree_text(done: usize, sig: &str) -> String {
    format!("pas {}; semnatura {}\n", done, sig)
}

/// P6-564: whether the agreement in `dir` names the checkpoint `h` itself. One given for an older checkpoint whose model was
/// already out stays on the disk unused; taken for the new one, it sent a `--faza-bucati` row back to its first phase.
pub fn agreed(dir: &str, h: &pc::Head) -> bool {
    let done = h.get("pas").and_then(|v| v.parse().ok()).unwrap_or(0);
    fs::read_all(&format!("{}/{}", dir, AGREE_FILE)).is_ok_and(|t| t == agree_text(done, h.get("semnatura").unwrap_or("-")).as_bytes())
}

/// P6-623 (R31-1 of e25-revizie-os, §4 of e25-revizie-motor `CITIRE-L3-ca7f5cf.md`): whether the checkpoint is its run's
/// end: `Some(true)` stopped or at the run's last step, `Some(false)` a run of the same row resumes it, `None` unknown.
pub fn run_end(h: &pc::Head) -> Option<bool> {
    let done: Option<usize> = h.get("pas").and_then(|v| v.parse().ok());
    let total: Option<usize> = h.get("semnatura").unwrap_or("-").split(';').find_map(|part| part.trim().strip_prefix("pasi ")).and_then(|v| v.trim().parse().ok());
    match (done, total, h.get("oprit")) {
        // T47-3 (e25-revizie-os, trecerea 47): the end of a patch phase is not its run's end: the same `--faza-bucati` row
        // goes on from it with the tokens (`reluare::row_phase`).
        (_, _, Some(o)) if o == crate::drivers::gpu_i14::CKPT_513_AT_PHASE_END => Some(false),
        (_, _, Some(_)) => Some(true),
        (Some(d), Some(t), None) => Some(d >= t),
        _ => None,
    }
}

/// P6-623 (C-210, the centre's note of 26 Dec 01:04 p. 1): what `acord-punct-nou.txt` next to the checkpoint says, in one
/// row, so a list shows before its long row whether the next run of another row would write over the checkpoint.
pub fn agree_state(dir: &str, h: &pc::Head) -> String {
    let agree = format!("{}/{}", dir, AGREE_FILE);
    let Ok(text) = fs::read_all(&agree) else { return format!("acordul: niciun {} pe disc (o rulare a altui rand NU poate scrie peste punct)", AGREE_FILE) };
    if agreed(dir, h) {
        return format!("acordul: {} PENTRU ACEST PUNCT (pasul {}): urmatoarea rulare a altui rand scrie peste el", agree, h.get("pas").unwrap_or("?"));
    }
    let named = core::str::from_utf8(&text).ok().and_then(|t| t.strip_prefix("pas ")).and_then(|t| t.split(';').next()).map_or(String::from("?"), String::from);
    format!("acordul: {} numeste alt punct (pasul {}): nu se potriveste cu acesta, nu face nimic", agree, named)
}

/// P6-471: `antrenare punct-nou` — the agreement (in the list, before a run of another row) that the checkpoint on the
/// own disk may be written over without its model. Writes only `acord-punct-nou.txt` next to it; nothing is deleted.
/// P6-623 (R31-1): a checkpoint that is not its run's end and whose model is not out (the night A2's 88 000) is agreed
/// only when the list names its step (`antrenare punct-nou 88000`); else refused, nothing written.
pub fn punct_nou(step: Option<usize>) -> Vec<String> {
    // T54-1 (e25-revizie-os): after a copy aside that did not come out, no agreement (the list's checkpoint stays whole).
    if ASIDE_REFUSED.load(core::sync::atomic::Ordering::SeqCst) {
        return vec![String::from("antrenare punct-nou: REFUZAT (T54-1): `antrenare punct-deoparte` de mai sus a spus NU, deci copia intreaga nu e deoparte; fara ea acordul nu se scrie (punctul ramane neatins, randul care ar scrie peste el e refuzat); o lista fara copie = fara `antrenare punct-deoparte`")];
    }
    // P6-703 (RO72-1): after a package refused by `antrenare verifica-pachet` in the same list, no agreement either
    // (P6-718, RO77-1: nor after a package copy of the list that did not end whole).
    if super::antrenare_verifica_pachet::LIST_REFUSED.load(core::sync::atomic::Ordering::SeqCst) {
        return vec![String::from("antrenare punct-nou: REFUZAT (RO72-1): `antrenare verifica-pachet` de mai sus nu a spus BUN sau `antrenare copiaza-pachet` nu s-a incheiat (RO77-1), deci noaptea nu ruleaza pe acest pachet; acordul nu se scrie (punctul ramane neatins)")];
    }
    let path = if fs::kind(CKPT_513_PATH).is_ok() || !cfg!(feature = "test-gpu-sim") { CKPT_513_PATH } else { CKPT_513_PATH_SIM };
    punct_nou_at(path, step)
}

/// P6-623: `antrenare punct-nou` for the checkpoint at `path` (the boot test gives its own).
pub fn punct_nou_at(path: &str, step: Option<usize>) -> Vec<String> {
    const Q: &str = "antrenare punct-nou";
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let h = match pc::head(path) {
        Ok(h) => h,
        Err(e) => return vec![format!("{}: {}: niciun punct de control ({}); nimic de acordat", Q, path, e)],
    };
    let sig = h.get("semnatura").unwrap_or("-");
    let done: usize = h.get("pas").and_then(|v| v.parse().ok()).unwrap_or(0);
    let model = exported_model(dir, done, sig, h.get("start"));
    let end = run_end(&h);
    let end_text = match end {
        Some(true) => "DA",
        Some(false) => "NU (neterminat, se poate relua)",
        None => "necunoscut",
    };
    if let Some(s) = step {
        if s != done {
            return vec![
                format!("{}: REFUZAT: pasul numit {} nu e al punctului din {} (pasul {}; {}); nimic scris", Q, s, path, done, sig),
                format!("{}: {}", Q, agree_state(dir, &h)),
            ];
        }
    }
    // T47-3 (e25-revizie-os, trecerea 47): also when its model is out (a cut by `ore-max` writes it): on a second start of
    // the same list a bare agreement names the night's own checkpoint, and the `--faza-bucati` row (`row_phase`: agreed =
    // a new run) starts again from step 1, writing over it at its first checkpoint.
    if end != Some(true) && step.is_none() {
        return vec![
            format!(
                "{}: REFUZAT (P6-623, R31-1): punctul din {} (pasul {}; {}) e neterminat (capatul rularii: {}) si modelul lui {}: un acord fara pas l-ar pierde la primul punct al altui rand si, la a doua pornire a aceleiasi liste, ar porni de la pasul 1 chiar rularea care il continua (T47-3). Ca acord ca TOCMAI acest punct sa se piarda, lista ii spune pasul: `antrenare punct-nou {}`. Nimic scris",
                Q, path, done, sig, end_text, model.as_deref().map_or(String::from("NU e scos"), |m| format!("e scos ({})", m)), done
            ),
            format!("{}: {}", Q, agree_state(dir, &h)),
        ];
    }
    let agree = format!("{}/{}", dir, AGREE_FILE);
    let text = agree_text(done, sig);
    let wrote = (|| -> Result<(), String> {
        if fs::size(&agree).is_ok() {
            fs::truncate(&agree, 0).map_err(|e| e.message())?;
        } else {
            fs::create(&agree, Kind::File).map_err(|e| e.message())?;
        }
        let n = fs::write(&agree, 0, text.as_bytes()).map_err(|e| e.message())?;
        if n != text.len() {
            return Err(String::from("scriere scurta (disc plin?)"));
        }
        let _ = fs::flush(&agree);
        Ok(())
    })();
    match wrote {
        Ok(()) => vec![format!(
            "{}: ACORD scris in {}: urmatoarea rulare a altui rand poate scrie peste punctul de la pasul {} ({}); capatul rularii: {}; modelul lui: {}",
            Q,
            agree,
            done,
            sig,
            end_text,
            model.unwrap_or_else(|| String::from("NESCOS (punctul se pierde la rescriere)"))
        )],
        Err(e) => vec![format!("{}: {}: acordul nu s-a scris: {}", Q, agree, e)],
    }
}

/// P6-623, boot test (R31-1): an unfinished checkpoint without its model is not agreed without its step; with it, it is;
/// a finished one is agreed as before; another step named is refused; the row of `agree_state` says which.
#[cfg(feature = "qemu-test")]
pub fn punct_nou_self_test(path: &str, save: &dyn Fn(&str, usize, Option<&str>)) {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let agree = format!("{}/{}", dir, AGREE_FILE);
    let _ = fs::remove(&agree);
    let state = || agree_state(dir, &pc::head(path).expect("P6-623: antetul"));
    // The night A2's shape: a token phase after patches, 88 of 170 steps, no model.
    save("vocabular 9; pasi 170; lot 6 x 8; dupa bucati 4", 88, None);
    let h = pc::head(path).expect("P6-623: antetul");
    assert_eq!(run_end(&h), Some(false), "P6-623: punctul neterminat");
    assert!(state().contains("niciun"), "P6-623: acordul inainte: {}", state());
    let r = punct_nou_at(path, None);
    assert!(r[0].contains("REFUZAT (P6-623") && r[0].contains("punct-nou 88") && fs::size(&agree).is_err(), "P6-623: punct neterminat acordat: {:?}", r);
    assert!(!agreed(dir, &h), "P6-623: acord dupa refuz");
    let r = punct_nou_at(path, Some(87));
    assert!(r[0].contains("REFUZAT: pasul numit 87") && fs::size(&agree).is_err(), "P6-623: alt pas acordat: {:?}", r);
    let r = punct_nou_at(path, Some(88));
    assert!(r[0].contains("ACORD scris") && r[0].contains("NU (neterminat") && agreed(dir, &h), "P6-623: pasul numit: {:?}", r);
    assert!(state().contains("PENTRU ACEST PUNCT"), "P6-623: acordul dupa: {}", state());
    // A finished run (its last step, or stopped): as before, without a step.
    save("vocabular 9; pasi 170; lot 6 x 8; dupa bucati 4", 170, None);
    assert!(state().contains("numeste alt punct (pasul 88)"), "P6-623: acordul vechi: {}", state());
    let r = punct_nou_at(path, None);
    assert!(r[0].contains("ACORD scris") && r[0].contains("capatul rularii: DA"), "P6-623: punct terminat: {:?}", r);
    save("vocabular 9; pasi 170; lot 6 x 8", 40, Some("oprita"));
    assert!(punct_nou_at(path, None)[0].contains("ACORD scris"), "P6-623: punct oprit");
    // T47-3: the end of a patch phase is not a run's end: without its step, refused; with it, agreed.
    let _ = fs::remove(&agree);
    save("vocabular 9; pasi 170; lot 6 x 8; bucati 4", 60, Some(crate::drivers::gpu_i14::CKPT_513_AT_PHASE_END));
    let h = pc::head(path).expect("T47-3: antetul");
    assert_eq!(run_end(&h), Some(false), "T47-3: capatul fazei pe bucati");
    let r = punct_nou_at(path, None);
    assert!(r[0].contains("REFUZAT (P6-623, R31-1)") && r[0].contains("T47-3") && fs::size(&agree).is_err(), "T47-3: capatul fazei acordat fara pas: {:?}", r);
    assert!(punct_nou_at(path, Some(60))[0].contains("ACORD scris") && agreed(dir, &h), "T47-3: cu pasul");
    let _ = fs::remove(&agree);
    // T54-1 (e25-revizie-os): a copy aside that says NU is seen by the words `punct_deoparte` looks for, and after it the
    // list's `antrenare punct-nou` is refused, even with the right step, with nothing written.
    use core::sync::atomic::Ordering::SeqCst;
    let no = punct_deoparte_at(&format!("{}/nu-exista/punct.ck", dir));
    assert!(no.first().is_some_and(|l| l.contains(": NU:")), "T54-1: NU-ul copiei: {:?}", no);
    ASIDE_REFUSED.store(true, SeqCst);
    let r = punct_nou(Some(60));
    ASIDE_REFUSED.store(false, SeqCst);
    assert!(r[0].contains("REFUZAT (T54-1)") && fs::size(&agree).is_err(), "T54-1: acord dupa NU-ul copiei: {:?}", r);
    assert!(punct_nou_at(path, Some(60))[0].contains("ACORD scris"), "T54-1: fara NU, ca inainte");
    let _ = fs::remove(&agree);
}

/// P6-432: the signature parser and the KREF writer checked without a checkpoint (runs in the self-tests).
pub fn self_test() -> bool {
    let a = Arch { vocab: 50, ctx: 16, n_emb: 16, heads: 2, layers: 1 };
    let sig = "vocabular 50 E 16 capete 2 straturi 1 context 16; pasi 4; lot 2 x 16; date sintetice; mixt 0; F7 0";
    let parsed = arch_of_signature(sig) == Some(a)
        && arch_of_signature("vocabular 16384 E 768 capete 12 straturi 12 context 512; pasi 4000") == Some(train::M513)
        && arch_of_signature("vocabular 50 E 15 capete 2 straturi 1 context 16").is_none()
        && arch_of_signature("pasi 4").is_none();
    let mut g = 1u64;
    let params: Vec<Vec<f32>> = a
        .tensors()
        .iter()
        .map(|s| {
            (0..s.elements())
                .map(|_| {
                    g = g.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    ((g >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.2
                })
                .collect()
        })
        .collect();
    let seqs = ref_sequences(&a);
    let kr = match kref(&a, &params, &seqs, 3) {
        Ok(k) => k,
        Err(_) => return false,
    };
    // P6-554: the start's keys in the model; the start found again in a package folder, another one refused.
    let mut sk = kgr1::kronos_f32_keys(&a, "start", None);
    for k in ["kronos.setari", "kronos.vocabular", "kronos.ordine", "kronos.metadata"] {
        sk.push((k, gpu_compute::card::KeyValue::Text("{\"x\": 1}")));
    }
    let file = kgr1::header_f32(&sk, &[]);
    let sha = super::antrenare::sha256_hex(&file);
    let s = StartKeys { sha: sha.clone(), keys: kgr1::read_keys(&file).unwrap_or_default() };
    let carried = carried_keys(&s, &a, "model", "tok").is_ok_and(|k| {
        let get = |n: &str| k.iter().find(|(x, _)| x == n).map(|(_, v)| v.clone());
        let text = |t: &str| Some(OwnedValue::Text(String::from(t)));
        k.len() == s.keys.len() + 1 && get("sursa") == text("model") && get("tokenizer.bpe") == text("tok") && get("kronos.metadata") == text("{\"x\": 1}")
    }) && carried_keys(&s, &Arch { layers: 2, ..a }, "model", "tok").is_err();
    let dir = "/tmp/start-proba";
    let found = fs::create_dirs(dir).is_ok()
        && fs::bucati::write_safe(&format!("{}/start_f32.kgr", dir), &file).is_ok()
        && start_of_package(dir, &sha).is_ok_and(|f| f.keys == s.keys)
        && start_of_package(dir, &"0".repeat(64)).is_err_and(|e| e.contains("alt start"))
        && start_of_package("/tmp/nu-exista", &sha).is_err();
    let _ = fs::remove(&format!("{}/start_f32.kgr", dir));
    let _ = fs::remove(dir);
    let named = model_sursa(4, "s", None) == "antrenat in OS: #513 pe placa, 4 pasi (s); P6-432" && model_sursa(4, "s", Some(&sha)) != model_sursa(4, "s", Some(&"0".repeat(64)));
    // P6-556: the same row twice to the same step: two files, the second is the last run's; written again = the same file.
    let dir = "/tmp/model-proba";
    let mut rows = Vec::new();
    let w1: Vec<f32> = params.iter().flatten().copied().collect();
    let mut w2 = w1.clone();
    if let Some(x) = w2.last_mut() {
        *x += 1.0;
    }
    let mut put = |w: &[f32], sig: &str| write_model_with("proba", dir, 4, sig, None, None, &a, w, "tok", &mut rows);
    let file = |k: usize| format!("{}/{}", dir, model_name(4, k));
    let twice = fs::create_dirs(dir).is_ok()
        && put(&w1, sig) == Ok(file(1))
        && put(&w1, sig) == Ok(file(1))
        && exported_model(dir, 4, sig, None) == Some(file(1))
        && put(&w2, sig) == Ok(file(2))
        && put(&w2, sig) == Ok(file(2))
        && exported_model(dir, 4, sig, None) == Some(file(2))
        && put(&w1, "alt rand") == Ok(file(3))
        && exported_model(dir, 4, sig, None) == Some(file(2))
        && same_weights(&file(1), &a.tensors(), &w1) == Ok(true)
        && same_weights(&file(1), &a.tensors(), &w2) == Ok(false);
    for k in 1..=3 {
        let _ = fs::remove(&file(k));
    }
    let _ = fs::remove(dir);
    let want = 16 + seqs.iter().map(|s| 8 + 4 * s.len() + 4 * s.len() * a.vocab + 4 * 3).sum::<usize>();
    parsed && carried && found && named && twice && kr.len() == want && &kr[..4] == b"KREF" && seqs[0].len() == 12 && seqs[1].len() == 5 && seqs.iter().flatten().all(|&x| (x as usize) < a.vocab)
}

/// P6-444 (C-197, the centre's note of 13 Dec 04:15, point 1): `antrenare punct-513` — what the last #513 checkpoint
/// on the own disk says, for the automatic list (reads its head, then the file once for the SHA-256, ~15 s for 1.1 GB;
/// nothing is written): the step, the run's steps (from the signature), whether it is the run's end, the last loss, the
/// SHA-256 (= `sha256` in the report's checkpoint rows), the size and the run's clock.
pub fn punct_513() -> Vec<String> {
    const Q: &str = "antrenare punct-513";
    let path = if fs::kind(CKPT_513_PATH).is_ok() || !cfg!(feature = "test-gpu-sim") { CKPT_513_PATH } else { CKPT_513_PATH_SIM };
    let h = match pc::head(path) {
        Ok(h) => h,
        Err(e) => return vec![format!("{}: {}: niciun punct de citit ({})", Q, path, e)],
    };
    let mut rows = Vec::new();
    if h.get("fel") != Some(CKPT_513_KIND) {
        rows.push(format!("{}: ATENTIE: {} nu e un punct #513 (fel {})", Q, path, h.get("fel").unwrap_or("-")));
    }
    let sig = h.get("semnatura").unwrap_or("-");
    let done: Option<usize> = h.get("pas").and_then(|v| v.parse().ok());
    let total: Option<usize> = sig.split(';').find_map(|part| part.trim().strip_prefix("pasi ")).and_then(|v| v.trim().parse().ok());
    let end = match (done, total, h.get("oprit")) {
        (_, _, Some(o)) => format!("DA (oprita: {})", o),
        (Some(d), Some(t), None) if d >= t => String::from("DA (ultimul pas al rularii)"),
        (Some(_), Some(_), None) => String::from("NU (o rulare a aceluiasi rand o reia de aici)"),
        _ => String::from("necunoscut"),
    };
    let t0 = now_ms();
    let sha = if !h.sha.is_empty() { Ok(h.sha.clone()) } else { pc::file_sha(path) };
    let sha_ms = now_ms().saturating_sub(t0);
    // RO71-3 (hub e25-revizie-os T71): the head and the SHA-256 are read at different moments; if the checkpoint was
    // replaced in between (a run writing at the same time), say so instead of showing one file's step with another's sum.
    if pc::head(path).ok().is_none_or(|h2| h2.get("pas") != h.get("pas") || h2.bytes != h.bytes || h2.get("semnatura") != h.get("semnatura")) {
        rows.push(format!("{}: ATENTIE: {} s-a schimbat cat il citeam (pasul si suma pot fi ale unor fisiere diferite); citeste din nou", Q, path));
    }
    let secs = h.get("secunde").and_then(|x| u64::from_str_radix(x, 16).ok()).map(f64::from_bits);
    rows.push(format!(
        "{}: {}: pasul {} din {}; capatul rularii: {}; pierderea la pas {}; sha256 {} (citit in {} ms); {} MiB {}; ceasul rularii {}",
        Q,
        path,
        done.map_or(String::from("?"), |d| format!("{}", d)),
        total.map_or(String::from("?"), |t| format!("{}", t)),
        end,
        h.get("pierdere_ultima").unwrap_or("-"),
        sha.unwrap_or_else(|e| format!("NECITIT ({})", e)),
        sha_ms,
        h.bytes >> 20,
        if h.chunks == 0 { String::from("intr-un fisier") } else { format!("in {} bucati", h.chunks) },
        secs.map_or(String::from("-"), |s| format!("{:.0} s", s))
    ));
    rows.push(format!("{}: semnatura: {}", Q, sig));
    // P6-626 (C-210 note 26 Dec 05:06): the guard's keys (GR-3) the checkpoint carries.
    rows.push(format!("{}: {}", Q, guard_keys_row(&h)));
    // P6-629 (C-210 note 26 Dec 12:49 (i)): a checkpoint from before K5 (no data fingerprint) says whether its whole copy
    // is aside, i.e. whether a run that writes may resume it (P6-628 / R35-5). Reads both files (~30 s on the workstation).
    if h.get("fel") == Some(CKPT_513_KIND) && sig != "-" && nvidia_ga104::ckpt_guard::data_of(sig).is_none() {
        rows.push(match kept_aside(path) {
            Ok((copy, s)) => format!("{}: deoparte: {} e intreaga (aceeasi marime, sha256 {} la amandoua): un rand care scrie poate relua acest punct fara amprenta (P6-628 / R35-5)", Q, copy, s),
            Err(e) => format!("{}: deoparte: NU ({}): un rand care scrie nu reia acest punct fara amprenta (P6-628 / R35-5)", Q, e),
        });
    }
    // P6-623 (C-210 note 26 Dec 01:04 p. 1): whether an agreement on the disk names this checkpoint.
    rows.push(format!("{}: {}", Q, agree_state(path.rsplit_once('/').map_or("", |(d, _)| d), &h)));
    // P6-626: a probe's checkpoint (`punct-proba.ck`, P6-471) next to it: its step, end, SHA-256 and guard keys, so the
    // list's last `antrenare punct-513` shows both files (the probe's never counts and never touches `punct.ck`).
    let probe = if path == CKPT_513_PATH { CKPT_513_PROBE_PATH } else { CKPT_513_PROBE_PATH_SIM };
    match pc::head(probe) {
        Ok(ph) => {
            let psha = if !ph.sha.is_empty() { Ok(ph.sha.clone()) } else { pc::file_sha(probe) };
            rows.push(format!(
                "{}: proba: {}: pasul {}; oprita: {}; pierderea la pas {}; sha256 {}; {}",
                Q,
                probe,
                ph.get("pas").unwrap_or("?"),
                ph.get("oprit").unwrap_or("nu"),
                ph.get("pierdere_ultima").unwrap_or("-"),
                psha.unwrap_or_else(|e| format!("NECITIT ({})", e)),
                guard_keys_row(&ph)
            ));
        }
        Err(_) => rows.push(format!("{}: proba: niciun {} pe disc", Q, probe)),
    }
    rows
}

/// P6-626: the guard's keys of a checkpoint head (`scara`, `garda_buni`, `garda_refaceri`; GR-3), or that it has none
/// (written without `--garda-scara`: a guarded run resumes it at 16384 / 0 / 0).
fn guard_keys_row(h: &pc::Head) -> String {
    // P6-636 (C-210, the G key): and `garda_creste` (G of the run that wrote it); `lipsa` = written before P6-636 (or a
    // SIMULARE plant's G): a guarded run resumes it at the ceiling with any G, under the ceiling only with G = 2 000.
    match (h.get("scara"), h.get("garda_buni"), h.get("garda_refaceri")) {
        (None, None, None) => String::from("cheile pazei: niciuna (punct scris fara --garda-scara)"),
        (s, g, r) => format!(
            "cheile pazei: scara {}, garda_buni {}, garda_refaceri {}, garda_creste {}",
            s.unwrap_or("-"),
            g.unwrap_or("-"),
            r.unwrap_or("-"),
            h.get("garda_creste").unwrap_or("lipsa")
        ),
    }
}

/// P6-627 (C-210 note 26 Dec 09:31, Adrian's "da" for night 2: "punctul 88.000 copiat deoparte inainte, daca se poate
/// fara stergeri"): `antrenare punct-deoparte` copies the last #513 checkpoint (`punct.ck`, one file) to
/// `…/antrenare/deoparte/punct-513-pas<N>.ck` before a resumed night writes its own checkpoints over `punct.ck`.
/// Nothing is removed or overwritten: the source is only read; an existing copy with the same SHA-256 = nothing to do;
/// one with another SHA-256, or a leftover `.nou` of a cut copy, = refused (the person decides). The copy goes to
/// `<copy>.nou`, is flushed, read back whole for its SHA-256, and only then renamed to its name.
pub fn punct_deoparte() -> Vec<String> {
    let path = if fs::kind(CKPT_513_PATH).is_ok() || !cfg!(feature = "test-gpu-sim") { CKPT_513_PATH } else { CKPT_513_PATH_SIM };
    let out = punct_deoparte_at(path);
    // T54-1 (e25-revizie-os): a copy that did not come out (`NU`) is remembered, so the `antrenare punct-nou` after it in
    // the same list does not agree to writing over the checkpoint that was meant to be kept whole (variant A).
    ASIDE_REFUSED.store(out.first().is_some_and(|l| l.contains(": NU:")), core::sync::atomic::Ordering::SeqCst);
    out
}

/// T54-1 (e25-revizie-os): the last `antrenare punct-deoparte` of this list said `NU`; cleared at each list's start.
pub static ASIDE_REFUSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-756 (RO55-1, e25-revizie-os trecerea 55): the copy aside of the list's checkpoint, looked for on the disk (not in
/// memory, which a restart clears): `Ok` = it is there whole (`kept_aside`) or there is no checkpoint to keep; `Err` = why
/// not. Reads only.
pub fn aside_on_disk() -> Result<(), String> {
    let path = if fs::kind(CKPT_513_PATH).is_ok() || !cfg!(feature = "test-gpu-sim") { CKPT_513_PATH } else { CKPT_513_PATH_SIM };
    if fs::kind(path).is_err() {
        return Ok(());
    }
    kept_aside(path).map(|_| ())
}

/// P6-627: where `antrenare punct-deoparte` puts the copy of the checkpoint at `path` written after step `step`
/// (`<parent of its folder>/deoparte/punct-513-pas<step>.ck`).
pub fn aside_path(path: &str, step: usize) -> String {
    let top = path.rsplit_once('/').map_or("", |(d, _)| d).rsplit_once('/').map_or("", |(d, _)| d);
    format!("{}/deoparte/punct-513-pas{}.ck", top, step)
}

/// P6-628 (R35-5 of e25-revizie-os): the copy of the checkpoint at `path` that `antrenare punct-deoparte` put aside,
/// whole: the same size and the same SHA-256, both files read now. `Ok((copy, sha))`; `Err` = why not. Reads only
/// (~15 s per GiB file on the workstation's disk).
pub fn kept_aside(path: &str) -> Result<(String, String), String> {
    let h = pc::head(path)?;
    let step = h.get("pas").and_then(|v| v.parse::<usize>().ok()).filter(|n| *n > 0).ok_or_else(|| String::from("antetul punctului nu spune pasul"))?;
    let copy = aside_path(path, step);
    let a = fs::size(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    let b = fs::size(&copy).map_err(|e| format!("nicio copie deoparte {} ({})", copy, e.message()))?;
    if a != b {
        return Err(format!("copia {} are {} octeti, punctul {}", copy, b, a));
    }
    let (sa, sb) = (pc::file_sha(path)?, pc::file_sha(&copy)?);
    if sa != sb {
        return Err(format!("copia {} are alt sha256 ({}...) decat punctul ({}...)", copy, sb.get(..16).unwrap_or(&sb), sa.get(..16).unwrap_or(&sa)));
    }
    Ok((copy, sa))
}

/// `punct_deoparte` for the checkpoint at `path` (the copy goes to `deoparte/` next to its directory).
pub fn punct_deoparte_at(path: &str) -> Vec<String> {
    const Q: &str = "antrenare punct-deoparte";
    let h = match pc::head(path) {
        Ok(h) => h,
        Err(e) => return vec![format!("{}: NU: niciun punct de copiat ({}); nimic scris", Q, e)],
    };
    if h.chunks != 0 {
        return vec![format!("{}: NU: {} e in {} bucati (copia stie doar punctul intr-un fisier); nimic scris", Q, path, h.chunks)];
    }
    let done = match h.get("pas").and_then(|v| v.parse::<usize>().ok()) {
        Some(d) => d,
        None => return vec![format!("{}: NU: {} nu spune pasul; nimic scris", Q, path)],
    };
    let dest = aside_path(path, done);
    let top = path.rsplit_once('/').map_or("", |(d, _)| d).rsplit_once('/').map_or("", |(d, _)| d);
    let dir = format!("{}/deoparte", top);
    let new = fs::bucati::new_name(&dest);
    let size = match fs::size(path) {
        Ok(s) => s,
        Err(e) => return vec![format!("{}: NU: nu pot citi {}: {}; nimic scris", Q, path, e.message())],
    };
    if fs::kind(&dest).is_ok() {
        // Already there: the same bytes = nothing to do; others = refused (never overwritten).
        let (a, b) = (pc::file_sha(path), pc::file_sha(&dest));
        return match (a, b) {
            (Ok(a), Ok(b)) if a == b => vec![format!("{}: {} e deja deoparte la {} (pasul {}, sha256 {}, aceeasi suma); nimic scris", Q, path, dest, done, a)],
            (Ok(a), Ok(b)) => vec![format!("{}: NU: la {} e alt fisier (sha256 {}, punctul are {}); nu scriu peste el; nimic scris", Q, dest, b, a)],
            (Err(e), _) | (_, Err(e)) => vec![format!("{}: NU: {}; nimic scris", Q, e)],
        };
    }
    if fs::kind(&new).is_ok() {
        return vec![format!("{}: NU: a ramas {} de la o copie taiata; nu-l sterg (il poate sterge doar omul); nimic scris", Q, new)];
    }
    if let Ok(Some((_, free))) = fs::space(top) {
        if free < size + (64 << 20) {
            return vec![format!("{}: NU: loc pe disc {} MiB, copia cere {} MiB (+ 64 MiB rezerva); nimic scris", Q, free >> 20, size >> 20)];
        }
    }
    let t0 = now_ms();
    let fail = |what: &str, e: fs::FsError| vec![format!("{}: NU: {} {}: {}; {} ramane (nu-l sterg), punctul e neatins", Q, what, new, e.message(), new)];
    if let Err(e) = fs::create_dirs(&dir) {
        return vec![format!("{}: NU: nu pot face {}: {}; nimic scris", Q, dir, e.message())];
    }
    if let Err(e) = fs::create(&new, Kind::File) {
        return fail("nu pot face", e);
    }
    let mut hs = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut off = 0u64;
    while off < size {
        let n = match fs::read(path, off, &mut buf) {
            Ok(0) => return vec![format!("{}: NU: {} se termina la {} din {} octeti; {} ramane (nu-l sterg)", Q, path, off, size, new)],
            Ok(n) => n,
            Err(e) => return vec![format!("{}: NU: nu pot citi {}: {}; {} ramane (nu-l sterg)", Q, path, e.message(), new)],
        };
        hs.update(&buf[..n]);
        match fs::write(&new, off, &buf[..n]) {
            Ok(w) if w == n => {}
            Ok(_) => return fail("scriere scurta in", fs::FsError::NoSpace),
            Err(e) => return fail("nu pot scrie", e),
        }
        off += n as u64;
    }
    if let Err(e) = fs::flush(&new) {
        return fail("nu pot goli", e);
    }
    let mut sum = [0u8; 32];
    hs.finish_into(&mut sum);
    let src: String = sum.iter().map(|b| format!("{:02x}", b)).collect();
    let copy_ms = now_ms().saturating_sub(t0);
    let back = match pc::file_sha(&new) {
        Ok(s) => s,
        Err(e) => return vec![format!("{}: NU: copia nu se poate reciti ({}); {} ramane (nu-l sterg)", Q, e, new)],
    };
    if back != src {
        return vec![format!("{}: NU: copia recitita are sha256 {}, punctul {}; {} ramane (nu-l sterg), punctul e neatins", Q, back, src, new)];
    }
    if let Err(e) = fs::rename(&new, &dest).and_then(|_| fs::flush(&dest)) {
        return fail("nu pot redenumi", e);
    }
    vec![format!(
        "{}: GATA: {} (pasul {}) copiat la {}: {} MiB in {} ms, recitit in {} ms; sha256 {} la amandoua (punctul doar citit, nimic sters)",
        Q, path, done, dest, size >> 20, copy_ms, now_ms().saturating_sub(t0) - copy_ms, src
    )]
}
