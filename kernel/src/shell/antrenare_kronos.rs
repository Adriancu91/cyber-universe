//! P6-379 (C-183 O1, pasul 1; cyber-gpu `9b09997`, notes `C-183_G1_bucla-lunga`, `C-183_G2_faza-pe-bucati`,
//! `C-183_A0_pachetul-kronos`): `antrenare kronos-sim [--paznic-la <pas>] [--dosar <cale>]` — the whole shape of a
//! Kronos lab run started from the OS, on the SIMULATED board and the small model:
//! 1. the start model is read from a KGR1 F32 file with the package's `kronos.*` keys (`kgr1::read_f32` +
//!    `params_for`, `read_keys`), as `start_f32.kgr` will be;
//! 2. the settings come from the recipe of the package (`reteta.json` → `KronosArgs::from_command` →
//!    `RunConfig::from_kronos`; here the T433 fixture of the S160_A_t38 command) — budget, patch phase, rate after the
//!    clock — with the small model's batch (1 × 2 rows) and a **simulated clock** (each step = 95 s), so the 38 minutes
//!    become 24 steps: 10 on patches (K = 4), 14 on tokens, with the same AdamW across the change;
//! 3. the long loop is Cyber-GPU's `run_loop::LongRun` (the rate of every step, the phase, the snapshots of
//!    `progres.csv`, NaN and the guard stop the run);
//! 4. every step runs on the simulated board (`SimBoard::patch_step` / `SimBoard::step`) and on the CPU oracle
//!    (`loss_and_grad_patches` / `loss_and_grad` + clipping 1.0 + AdamW) side by side;
//! 5. the trained model is written as KGR1 F32 with the start's keys (`carry_keys`: only `sursa` new), piece by piece
//!    (`header_f32` + `tensor_bytes`), and read back: the board's weights bit for bit.
//! `--dosar` also writes `model.kgr`, `progres.csv` and `rezultat.json` there (safe writes) and reads the model back.
//! Test builds only (`test-gpu-sim`); the real run (data from the C-184 partition, the board, the guard) is pasul 2+.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const USAGE: &str = "folosire: antrenare kronos-sim [--paznic-la <pas 1..24>] [--dosar <cale>] (o rulare Kronos intreaga in mic: reteta pachetului, bucla lunga, faza pe bucati apoi simboluri, modelul KGR1; doar SIMULARE)";

#[cfg(not(feature = "test-gpu-sim"))]
pub fn command(_args: &[&str]) -> Vec<String> {
    alloc::vec![String::from(
        "antrenare kronos-sim: exista doar in build-ul de simulare (test-gpu-sim); pe placa reala doar cu o comanda noua"
    )]
}

#[cfg(feature = "test-gpu-sim")]
pub fn command(args: &[&str]) -> Vec<String> {
    let (mut guard_at, mut dir) = (0u64, None::<String>);
    let mut i = 0;
    while i < args.len() {
        match (args[i], args.get(i + 1)) {
            ("--paznic-la", Some(v)) => match v.parse::<u64>() {
                Ok(x) if (1..=24).contains(&x) => guard_at = x,
                _ => return alloc::vec![String::from(USAGE)],
            },
            ("--dosar", Some(v)) if v.starts_with('/') => dir = Some(String::from(*v)),
            _ => return alloc::vec![String::from(USAGE)],
        }
        i += 2;
    }
    let mut rows = Vec::new();
    // The small model's random windows (MT19937, seed 0x379), drawn in the same order as before P6-384.
    let mut g = super::date_bucati::Mt19937::new(0x379);
    let mut random = |_step: u64, _phase: gpu_compute::run_loop::Phase, row_len: usize, rows_n: usize| -> Result<Vec<u32>, String> {
        Ok((0..rows_n * row_len).map(|_| g.next_u32() % VOCAB as u32).collect())
    };
    let recipe = super::antrenare_reteta::FIXTURE;
    match run_with("kronos-sim", recipe, "fixtura S160_A_t38", VOCAB, &mut random, guard_at, dir.as_deref(), &mut rows) {
        Ok(true) => rows.push(String::from("antrenare kronos-sim: TRECE")),
        Ok(false) => rows.push(String::from("antrenare kronos-sim: ESUAT")),
        Err(e) => rows.push(format!("antrenare kronos-sim: ESUAT: {}", e)),
    }
    rows
}

/// The small model's vocabulary in `kronos-sim` (random windows).
#[cfg(feature = "test-gpu-sim")]
const VOCAB: usize = 256;

/// Where the windows of a step come from: `(step index from 0, phase, tokens per row, rows)` → the rows, one after the
/// other. `kronos-sim` draws them at random; `kronos-date` (P6-384) reads the package's `ferestre.bin` from the W2 data.
#[cfg(feature = "test-gpu-sim")]
pub(super) type Source<'a> = dyn FnMut(u64, gpu_compute::run_loop::Phase, usize, usize) -> Result<Vec<u32>, String> + 'a;

/// How many steps the simulated clock gives a recipe: (all, on patches).
#[cfg(feature = "test-gpu-sim")]
pub(super) fn sim_steps(budget_s: f64, patch_s: f64) -> (u64, u64) {
    let up = |x: f64| -> u64 {
        let q = x / STEP_S;
        let t = q as u64;
        if (t as f64) < q { t + 1 } else { t }
    };
    (up(budget_s), up(patch_s))
}

/// Seconds of the simulated clock per optimizer step: 2280 s / 95 s = 24 steps, 912 s of patches = 10 of them.
#[cfg(feature = "test-gpu-sim")]
const STEP_S: f64 = 95.0;
/// Seconds between `progres.csv` rows on the simulated clock (Kronos: 60 on the real one).
#[cfg(feature = "test-gpu-sim")]
const SIGNAL_S: f64 = 300.0;
/// Tolerance of the board's step losses against the oracle's (relative) over the whole run.
#[cfg(feature = "test-gpu-sim")]
const TOL_LOSS: f64 = 1e-4;

#[cfg(feature = "test-gpu-sim")]
fn phase_word(p: gpu_compute::run_loop::Phase) -> &'static str {
    match p {
        gpu_compute::run_loop::Phase::Patches => "bucati",
        gpu_compute::run_loop::Phase::Tokens => "simboluri",
    }
}

#[cfg(feature = "test-gpu-sim")]
/// The run. Its rows start with `antrenare kronos-sim:`; a caller with another `name` swaps the prefix afterwards.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_with(
    name: &str,
    recipe: &str,
    recipe_label: &str,
    vocab: usize,
    source: &mut Source,
    guard_at: u64,
    dir: Option<&str>,
    rows: &mut Vec<String>,
) -> Result<bool, String> {
    use super::antrenare_mini as mini;
    use super::antrenare_sim::{Layout, SimBoard};
    use gpu_compute::kgr1::{self, OwnedValue};
    use gpu_compute::run_loop::{After, KronosArgs, LongRun, Next, Phase, RunConfig, StopReason};
    use gpu_compute::train::{self, AdamW, Batch, PatchBatch};

    const B: usize = 2;
    const T: usize = 32;
    let a = mini::arch(vocab, T);

    // 1. The recipe of the package (the T433 fixture: S160_A_t38), the small model's batch, the simulated clock.
    let args = KronosArgs::from_command(super::antrenare_reteta::comanda_windows(recipe)?)
        .map_err(|e| format!("reteta: {}", e))?;
    let k = args.k_bucata() as usize;
    let n = T / k;
    let real = RunConfig::from_kronos(&args);
    let cfg = RunConfig { micro: 1, batch: B as u64, ctx: T as u64, signal_every_s: SIGNAL_S, ..real };
    rows.push(format!(
        "antrenare kronos-sim: reteta pachetului ({}): buget {} s, faza pe bucati {} s (K = {}), rata varf {}, incalzire {} s, racire {} s; ceasul simulat {} s pe pas",
        recipe_label,
        cfg.budget_s, cfg.patch_s, k, cfg.lr.peak, cfg.lr.warmup_s, cfg.lr.cooldown_s, STEP_S
    ));
    rows.push(format!(
        "antrenare kronos-sim: modelul mic: vocabular {}, context {}, E 64, 4 capete, 2 straturi; lot {} (pe bucati {} pozitii x K {}); reteta reala: adunare {}, lot {}, context {} (SIMULARE, fara placa reala)",
        vocab, T, B, n, k, real.micro, real.batch, real.ctx
    ));
    let (want_all, want_patches) = sim_steps(cfg.budget_s, cfg.patch_s);
    if guard_at > want_all {
        return Err(format!("--paznic-la {} e dupa ultimul pas ({})", guard_at, want_all));
    }

    // 2. The start file, as the package's `start_f32.kgr`: Kronos's keys + the `kronos.*` keys of the way back.
    let start = mini::initial(&a, 1163);
    let mut keys = kgr1::kronos_f32_keys(&a, "start (proba kronos-sim)", None);
    keys.push(("kronos.setari", gpu_compute::card::KeyValue::Text("{\"proba\": \"kronos-sim\"}")));
    keys.push(("kronos.vocabular", gpu_compute::card::KeyValue::Text("{\"marime\": 256}")));
    keys.push(("kronos.ordine", gpu_compute::card::KeyValue::Text("[\"ordinea tensorilor\"]")));
    let start_file = kgr1::write_f32(&a, &keys, &start).map_err(|e| format!("startul KGR1: {:?}", e))?;
    let mut params = kgr1::params_for(&a, kgr1::read_f32(&start_file).map_err(|e| format!("citirea startului: {:?}", e))?)
        .map_err(|e| format!("startul: {:?}", e))?;
    let start_keys = kgr1::read_keys(&start_file).map_err(|e| format!("cheile startului: {:?}", e))?;
    let same_start = params.iter().flatten().zip(start.iter().flatten()).all(|(x, y)| x.to_bits() == y.to_bits());
    rows.push(format!(
        "antrenare kronos-sim: O1-1 startul KGR1 F32 ({} octeti, {} chei, {} tensori) citit: {}",
        start_file.len(),
        start_keys.len(),
        params.len(),
        if same_start { "ACEIASI BITI" } else { "DIFERIT" }
    ));

    // 3. The loop: board and oracle side by side.
    let mut board = SimBoard::new(Layout::Simple, false, false, false)?.with_patch_programs();
    let mut adam = AdamW::recipe_513(&params);
    let mut o_params = params.clone();
    let mut o_adam = adam.clone();
    let mut run = LongRun::new(cfg);
    let (mut now, mut worst_loss, mut snapshots) = (0.0f64, 0.0f64, 0usize);
    let mut csv = String::from("secunde,faza,pasi,rata,pierdere_medie,ultima_pierdere,norma,pasi_bucati,pasi_simboluri,simboluri\n");
    let mut phases = (0u64, 0u64);
    let mut snap_row = |s: &gpu_compute::run_loop::Snapshot, rows: &mut Vec<String>, csv: &mut String| {
        rows.push(format!(
            "antrenare kronos-sim: progres {} s: faza {}, {} pasi, rata {:.3e}, pierderea medie {:.4}, norma {:.4}, {} simboluri",
            s.seconds,
            phase_word(s.phase),
            s.steps,
            s.lr,
            s.loss,
            s.last_grad_norm,
            s.symbols_seen
        ));
        csv.push_str(&format!(
            "{},{},{},{:e},{},{},{},{},{},{}\n",
            s.seconds,
            phase_word(s.phase),
            s.steps,
            s.lr,
            s.loss,
            s.last_loss,
            s.last_grad_norm,
            s.steps_patches,
            s.steps_tokens,
            s.symbols_seen
        ));
    };
    loop {
        let (step, lr, phase) = match run.next(now) {
            Next::Step { step, lr, phase } => (step, lr, phase),
            Next::Stop(_) => break,
        };
        adam.lr = lr;
        o_adam.lr = lr;
        let (out, o_loss) = match phase {
            Phase::Patches => {
                phases.0 += 1;
                let w = source(step - 1, phase, (n + 1) * k, B)?;
                let out = board.patch_step(&a, (B, n, k), &w, &mut params, &mut adam)?;
                let pb = PatchBatch::new(&w, B, k).map_err(|e| format!("ferestrele: {:?}", e))?;
                let (l, mut gr) = train::loss_and_grad_patches(&a, &o_params, &pb).map_err(|e| format!("oracolul: {:?}", e))?;
                train::clip_grad_norm(&mut gr, 1.0);
                o_adam.step(&mut o_params, &gr).map_err(|e| format!("oracolul AdamW: {:?}", e))?;
                (out, l)
            }
            Phase::Tokens => {
                phases.1 += 1;
                let w = source(step - 1, phase, T + 1, B)?;
                let (mut xs, mut ys) = (Vec::new(), Vec::new());
                for b in 0..B {
                    let row = &w[b * (T + 1)..(b + 1) * (T + 1)];
                    xs.extend_from_slice(&row[..T]);
                    ys.extend_from_slice(&row[1..]);
                }
                let out = board.step(&a, (B, T), &xs, &ys, &mut params, &mut adam)?;
                let batch = Batch { inputs: &xs, targets: &ys, batch: B, len: T };
                let (l, mut gr) = train::loss_and_grad(&a, &o_params, &batch).map_err(|e| format!("oracolul: {:?}", e))?;
                train::clip_grad_norm(&mut gr, 1.0);
                o_adam.step(&mut o_params, &gr).map_err(|e| format!("oracolul AdamW: {:?}", e))?;
                (out, l)
            }
        };
        let rel = ((out.loss as f64 - o_loss as f64) / (o_loss as f64).abs().max(1e-30)).abs();
        worst_loss = if rel.is_nan() { f64::INFINITY } else { worst_loss.max(rel) };
        now += STEP_S;
        match run.after_step(out.loss, out.norm, now)? {
            After::Continue => {}
            After::Signal(s) => {
                snapshots += 1;
                snap_row(&s, rows, &mut csv);
            }
            After::Stop(_, s) => {
                snapshots += 1;
                snap_row(&s, rows, &mut csv);
            }
        }
        if guard_at != 0 && step == guard_at {
            run.stop_guard(&format!("paznicul de proba la pasul {}", step));
        }
    }
    let sum = run.finish(now);
    if let Some(s) = &sum.final_signal {
        snapshots += 1;
        snap_row(s, rows, &mut csv);
    }
    let stopped = match &sum.stopped {
        None => String::from("bugetul (normal)"),
        Some(StopReason::Guard(w)) => format!("paznicul: {}", w),
        Some(StopReason::NotFinite { step, .. }) => format!("pierderea pasului {} nu e un numar", step),
        Some(r) => format!("{:?}", r),
    };
    rows.push(format!(
        "antrenare kronos-sim: O1-2 bucla: {} pasi ({} pe bucati, {} pe simboluri), {} simboluri, {} randuri de progres; oprit: {}",
        sum.steps, sum.patches.steps, sum.tokens.steps, sum.symbols_seen, snapshots, stopped
    ));
    let worst_w = params
        .iter()
        .flatten()
        .zip(o_params.iter().flatten())
        .map(|(x, y)| (*x as f64 - *y as f64).abs())
        .fold(0.0f64, |m, d| if d.is_nan() { f64::INFINITY } else { m.max(d) });
    let oracle = worst_loss <= TOL_LOSS && worst_w <= train::TOL_ADAMW_W_ABS as f64 && adam.t == o_adam.t;
    rows.push(format!(
        "antrenare kronos-sim: O1-3 placa simulata fata de oracol pe toata rularea: {} (pierderi {:.1e}, toleranta {:.0e}; greutati {:.1e}, toleranta {:.0e}; AdamW t = {})",
        if oracle { "ACELEASI NUMERE" } else { "DIFERIT" },
        worst_loss,
        TOL_LOSS,
        worst_w,
        train::TOL_ADAMW_W_ABS,
        adam.t
    ));
    let want_steps = if guard_at != 0 { guard_at } else { want_all };
    let loop_ok = sum.steps == want_steps
        && phases == (sum.patches.steps, sum.tokens.steps)
        && (guard_at != 0 || (sum.patches.steps == want_patches && sum.tokens.steps == want_all - want_patches && sum.stopped.is_none()))
        && (guard_at == 0 || matches!(sum.stopped, Some(StopReason::Guard(_))));

    // 4. The trained model, as the OS will write it: header, then one tensor at a time (no second copy of the model).
    let sursa = format!("antrenat in OS ({}, {} pasi)", name, sum.steps);
    let out_keys = kgr1::carry_keys(&start_keys, &a, &sursa).map_err(|e| format!("cheile modelului: {:?}", e))?;
    let mut model = kgr1::header_f32(&kgr1::key_values(&out_keys), &a.tensors());
    for p in &params {
        model.extend_from_slice(&kgr1::tensor_bytes(p));
    }
    let check_model = |bytes: &[u8]| -> Result<(usize, bool, bool), String> {
        let back = kgr1::params_for(&a, kgr1::read_f32(bytes).map_err(|e| format!("recitirea: {:?}", e))?)
            .map_err(|e| format!("recitirea: {:?}", e))?;
        let diff = back.iter().flatten().zip(params.iter().flatten()).filter(|(x, y)| x.to_bits() != y.to_bits()).count();
        let got = kgr1::read_keys(bytes).map_err(|e| format!("cheile recitite: {:?}", e))?;
        let keys_ok = got.len() == start_keys.len()
            && got.iter().zip(&start_keys).all(|((gk, gv), (sk, sv))| {
                gk == sk && if gk == "sursa" { *gv == OwnedValue::Text(sursa.clone()) } else { gv == sv }
            });
        Ok((diff, keys_ok, back.len() == params.len()))
    };
    let (diff, keys_ok, count_ok) = check_model(&model)?;
    let model_ok = diff == 0 && keys_ok && count_ok;
    rows.push(format!(
        "antrenare kronos-sim: O1-4 modelul KGR1 F32 ({} octeti, SHA-256 {}): recitit {} (greutati diferite {}), cheile startului {} (doar sursa noua)",
        model.len(),
        &super::antrenare::sha256_hex(&model)[..16],
        if diff == 0 { "ACEIASI BITI" } else { "DIFERIT" },
        diff,
        if keys_ok { "pastrate" } else { "SCHIMBATE" }
    ));

    // 5. Optionally on disk: the three files of a run.
    let mut disk_ok = true;
    if let Some(d) = dir {
        let result = format!(
            "{{\n \"rulare\": \"{}\",\n \"pasi\": {},\n \"pasi_bucati\": {},\n \"pasi_simboluri\": {},\n \"simboluri\": {},\n \"secunde\": {},\n \"ultima_pierdere\": {},\n \"ultima_rata\": {:e},\n \"oprit\": \"{}\",\n \"model\": \"model.kgr\",\n \"model_sha256\": \"{}\"\n}}\n",
            name,
            sum.steps,
            sum.patches.steps,
            sum.tokens.steps,
            sum.symbols_seen,
            sum.seconds,
            sum.final_loss,
            sum.final_lr,
            stopped,
            super::antrenare::sha256_hex(&model)
        );
        let write = || -> Result<(), String> {
            // Only the run's own folder is made (its parent is a mount point, which `create_dirs` would try to make).
            match crate::fs::create(d, crate::fs::Kind::Dir) {
                Ok(()) | Err(crate::fs::FsError::AlreadyExists) => {}
                Err(e) => return Err(format!("{}: {}", d, e.message())),
            }
            for (name, bytes) in [("model.kgr", model.as_slice()), ("progres.csv", csv.as_bytes()), ("rezultat.json", result.as_bytes())] {
                let p = format!("{}/{}", d, name);
                crate::fs::bucati::write_safe(&p, bytes).map_err(|e| format!("{}: {}", p, e.message()))?;
            }
            Ok(())
        };
        disk_ok = match write().and_then(|_| {
            let p = format!("{}/model.kgr", d);
            let back = crate::fs::read_all(&p).map_err(|e| format!("{}: {}", p, e.message()))?;
            check_model(&back)
        }) {
            Ok((0, true, true)) => {
                rows.push(format!(
                    "antrenare kronos-sim: O1-5 pe disc: {}/model.kgr, progres.csv ({} randuri), rezultat.json scrise cu golirea sigura; modelul recitit de pe disc ACEIASI BITI",
                    d, snapshots
                ));
                true
            }
            Ok((diff, _, _)) => {
                rows.push(format!("antrenare kronos-sim: O1-5 pe disc: modelul recitit DIFERIT ({} greutati)", diff));
                false
            }
            Err(e) => {
                rows.push(format!("antrenare kronos-sim: O1-5 pe disc: NU S-A SCRIS: {}", e));
                false
            }
        };
    }
    Ok(same_start && loop_ok && oracle && model_ok && disk_ok)
}
