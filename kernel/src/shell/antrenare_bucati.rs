//! P6-376 (C-183 G2, cyber-gpu `8a867ed`, note `C-183_G2_faza-pe-bucati`, sessions 395–400):
//! `antrenare bucati-sim [--k 2|4|8] [--vocabular V]` — the **patch phase** of Kronos (`model_trepte`, K tokens per
//! patch: the input of a position = the mean of its patch's K embeddings + the position, K targets per row) done by
//! the board's own list (`Plan::new_patches`: `emb_fwd_k`, `xent_k`, `emb_back_k` in place of `emb_fwd`, `xent`,
//! `emb_back`; everything else the token step's), on the SIMULATED board, with two checks (Cyber-GPU's T424 / T430):
//! B1 — K = 1 is the token step bit for bit (losses, norms, weights; 3 steps);
//! B2 — K against the CPU oracle (`gpu_compute::train::loss_and_grad_patches` + clipping 1.0 + AdamW 513).
//! The shape of `antrenare mini` (context 32, E 64, 4 heads, 2 layers), 2 windows, n = 8 positions.
//! Test builds only (`test-gpu-sim`): nothing here touches a real board; the patch programs have not run on one yet.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const USAGE: &str = "folosire: antrenare bucati-sim [--k 2|4|8] [--vocabular <64..16384>] (faza pe bucati in lista placii, doar SIMULARE)";

#[cfg(not(feature = "test-gpu-sim"))]
pub fn command(_args: &[&str]) -> Vec<String> {
    alloc::vec![String::from(
        "antrenare bucati-sim: exista doar in build-ul de simulare (test-gpu-sim); pe placa reala doar cu o comanda noua"
    )]
}

#[cfg(feature = "test-gpu-sim")]
pub fn command(args: &[&str]) -> Vec<String> {
    use super::antrenare_mini as mini;
    use super::antrenare_sim::{Layout, SimBoard};
    use super::date_bucati::Mt19937;
    use gpu_compute::train::{self, AdamW, PatchBatch};

    const STEPS: usize = 3;
    const B: usize = 2;
    const N: usize = 8;
    const T: usize = 32;
    let (mut k, mut vocab) = (4usize, 256usize);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).and_then(|s| s.parse::<usize>().ok());
        match (args[i], v) {
            ("--k", Some(x)) if matches!(x, 2 | 4 | 8) => k = x,
            ("--vocabular", Some(x)) if (64..=16_384).contains(&x) => vocab = x,
            _ => return alloc::vec![String::from(USAGE)],
        }
        i += 2;
    }
    let mut rows = Vec::new();
    let a = mini::arch(vocab, T);
    let params = mini::initial(&a, 0);
    let opt = AdamW::recipe_513(&params);
    let mut g = Mt19937::new(0x376);
    let mut windows = |kk: usize| -> Vec<u32> { (0..B * (N + 1) * kk).map(|_| g.next_u32() % vocab as u32).collect() };
    let (w1, wk) = (windows(1), windows(k));
    rows.push(format!(
        "antrenare bucati-sim: modelul: vocabular {}, context {}, E 64, 4 capete, 2 straturi; {} ferestre, n = {} pozitii; AdamW 513 (lr 5e-5), taiere la 1,0; {} pasi (SIMULARE, fara placa reala)",
        vocab, T, B, N, STEPS
    ));
    let fail = |mut rows: Vec<String>, why: String| {
        rows.push(format!("antrenare bucati-sim: ESUAT: {}", why));
        rows
    };
    let board = || SimBoard::new(Layout::Simple, false, false, false).map(|b| b.with_patch_programs()).map_err(|e| format!("placa simulata: {}", e));
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();

    // B1: K = 1 on the patch plan = the token step with T = n on the same rows.
    let one = match board().and_then(|mut b| b.patch_run(&a, (B, N, 1), &w1, &params, &opt, STEPS)) {
        Ok(r) => r,
        Err(e) => return fail(rows, e),
    };
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for b in 0..B {
        let row = &w1[b * (N + 1)..(b + 1) * (N + 1)];
        xs.extend_from_slice(&row[..N]);
        ys.extend_from_slice(&row[1..]);
    }
    let mut tb = match board() {
        Ok(b) => b,
        Err(e) => return fail(rows, e),
    };
    let (mut tp, mut ta) = (params.clone(), opt.clone());
    let (mut t_losses, mut t_norms, mut t_launches) = (Vec::new(), Vec::new(), 0);
    for _ in 0..STEPS {
        match tb.step(&a, (B, N), &xs, &ys, &mut tp, &mut ta) {
            Ok(o) => {
                t_losses.push(o.loss);
                t_norms.push(o.norm);
                t_launches = o.launches;
            }
            Err(e) => return fail(rows, format!("pasul pe simboluri: {}", e)),
        }
    }
    let ow: Vec<f32> = one.weights.iter().flatten().copied().collect();
    let tw: Vec<f32> = tp.iter().flatten().copied().collect();
    let w_diff = bits(&ow).iter().zip(bits(&tw).iter()).filter(|(p, q)| p != q).count();
    let same_l = bits(&one.losses) == bits(&t_losses);
    let same_n = bits(&one.norms) == bits(&t_norms);
    let b1 = same_l && same_n && w_diff == 0 && ow.len() == tw.len();
    rows.push(format!(
        "antrenare bucati-sim: B1 K = 1 fata de pasul pe simboluri (T = {}), {} pasi: {} (pierderi {}, norme {}, greutati diferite {} / {}); lansari pe pas {} fata de {}",
        N,
        STEPS,
        if b1 { "ACEIASI BITI" } else { "DIFERIT" },
        if same_l { "aceleasi" } else { "diferite" },
        if same_n { "aceleasi" } else { "diferite" },
        w_diff,
        ow.len(),
        one.launches,
        t_launches
    ));

    // B2: K against the processor oracle.
    let run = match board().and_then(|mut b| b.patch_run(&a, (B, N, k), &wk, &params, &opt, STEPS)) {
        Ok(r) => r,
        Err(e) => return fail(rows, e),
    };
    let pb = match PatchBatch::new(&wk, B, k) {
        Ok(p) => p,
        Err(e) => return fail(rows, format!("ferestrele: {:?}", e)),
    };
    let mut p = params.clone();
    let mut adam = opt.clone();
    let mut o_losses = Vec::new();
    for _ in 0..STEPS {
        let (loss, mut gr) = match train::loss_and_grad_patches(&a, &p, &pb) {
            Ok(v) => v,
            Err(e) => return fail(rows, format!("oracolul: {:?}", e)),
        };
        o_losses.push(loss);
        train::clip_grad_norm(&mut gr, 1.0);
        if let Err(e) = adam.step(&mut p, &gr) {
            return fail(rows, format!("oracolul AdamW: {:?}", e));
        }
    }
    let worst_loss = run
        .losses
        .iter()
        .zip(&o_losses)
        .map(|(b, o)| ((*b as f64 - *o as f64) / (*o as f64).abs().max(1e-30)).abs())
        .fold(0.0f64, f64::max);
    let worst_w = run
        .weights
        .iter()
        .flatten()
        .zip(p.iter().flatten())
        .map(|(x, y)| (*x as f64 - *y as f64).abs())
        .fold(0.0f64, |m, d| if d.is_nan() { f64::INFINITY } else { m.max(d) });
    for (s, (l, o)) in run.losses.iter().zip(&o_losses).enumerate() {
        rows.push(format!(
            "antrenare bucati-sim: pasul {} (K = {}): pierderea {:.4}, norma {:.4}, {} lansari; oracolul: {:.4}",
            s + 1,
            k,
            l,
            run.norms[s],
            run.launches,
            o
        ));
    }
    let b2 = worst_loss <= 1e-5 && worst_w <= train::TOL_ADAMW_W_ABS as f64;
    rows.push(format!(
        "antrenare bucati-sim: B2 K = {} fata de oracol: {} (pierderi {:.1e}, toleranta 1e-5; greutati {:.1e}, toleranta {:.0e})",
        k,
        if b2 { "ACELEASI NUMERE" } else { "DIFERIT" },
        worst_loss,
        worst_w,
        train::TOL_ADAMW_W_ABS
    ));
    rows.push(format!("antrenare bucati-sim: arena placii pe bucati: {} octeti", run.arena));
    rows.push(format!("antrenare bucati-sim: {}", if b1 && b2 { "TRECE" } else { "ESUAT" }));
    rows
}
