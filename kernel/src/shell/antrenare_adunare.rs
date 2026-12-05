//! P6-363 (C-170 U3 b, C-158 point 10; cyber-gpu `33ec45c`, note `C-170_G3_adunarea-loturilor`):
//! `antrenare adunare-sim [--n 2|4|8] [--vocabular V]` — gradient accumulation in the board's own training list
//! (`nvidia_ga104::grad_accum::Accum`: one AdamW step over n micro-batches, loss ÷ n, gradients summed with `vadd`,
//! clipping 1.0, one optimizer step), on the SIMULATED board, with the two checks of Cyber-GPU's T414:
//! A3 — n = 2 with the same batch twice is the plain step bit for bit (losses, norms, weights; 3 steps);
//! A4 — n micro-batches of different batches against the CPU oracle of PyTorch's accumulation (tolerance 1e-3).
//! The shape of `antrenare mini` (context 32, E 64, 4 heads, 2 layers, batch 2 × 32, AdamW lr 1e-3).
//! Test builds only (`test-gpu-sim`); nothing here touches a real board, and the production steps (`--pas-q8…`) do not
//! use it yet.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const USAGE: &str = "folosire: antrenare adunare-sim [--n 2|4|8] [--vocabular <64..16384>] (adunarea loturilor in lista placii, doar SIMULARE)";

#[cfg(not(feature = "test-gpu-sim"))]
pub fn command(_args: &[&str]) -> Vec<String> {
    alloc::vec![String::from(
        "antrenare adunare-sim: exista doar in build-ul de simulare (test-gpu-sim); pe placa reala doar cu o comanda noua"
    )]
}

#[cfg(feature = "test-gpu-sim")]
pub fn command(args: &[&str]) -> Vec<String> {
    use super::antrenare_mini as mini;
    use super::antrenare_sim::{Layout, SimBoard};
    use super::date_bucati::Mt19937;
    use gpu_compute::train::{self, AdamW, Batch};

    const STEPS: usize = 3;
    const B: usize = 2;
    const T: usize = 32;
    const LR: f64 = 1e-3;
    const TOL: f64 = 1e-3;
    let (mut n, mut vocab) = (4usize, 16_384usize);
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).and_then(|s| s.parse::<usize>().ok());
        match (args[i], v) {
            ("--n", Some(k)) if matches!(k, 2 | 4 | 8) => n = k,
            ("--vocabular", Some(k)) if (64..=16_384).contains(&k) => vocab = k,
            _ => return alloc::vec![String::from(USAGE)],
        }
        i += 2;
    }
    let mut rows = Vec::new();
    let a = mini::arch(vocab, T);
    let params = mini::initial(&a, 0);
    let opt = AdamW::new(&params, LR, 0.9, 0.999, 1e-8, 0.1);
    // STEPS × n different batches (MT19937, seed 0x363), rows of 33 symbols.
    let mut g = Mt19937::new(0x363);
    let batches: Vec<(Vec<u32>, Vec<u32>)> = (0..STEPS * n)
        .map(|_| {
            let (mut x, mut y) = (Vec::new(), Vec::new());
            for _ in 0..B {
                let row: Vec<u32> = (0..=T).map(|_| g.next_u32() % vocab as u32).collect();
                x.extend_from_slice(&row[..T]);
                y.extend_from_slice(&row[1..]);
            }
            (x, y)
        })
        .collect();
    rows.push(format!(
        "antrenare adunare-sim: modelul: vocabular {}, context {}, E 64, 4 capete, 2 straturi; micro-lot {} x {}; AdamW lr {}, taiere la 1,0; {} pasi; pasul de aur F32 rezident (SIMULARE, fara placa reala)",
        vocab, T, B, T, LR, STEPS
    ));
    let board = || SimBoard::new(Layout::Simple, false, false, false).map_err(|e| format!("placa simulata: {}", e));
    let fail = |mut rows: Vec<String>, why: String| {
        rows.push(format!("antrenare adunare-sim: ESUAT: {}", why));
        rows
    };
    let bits = |r: &super::antrenare_sim::AccumRun| {
        (
            r.losses.iter().map(|x| x.to_bits()).collect::<Vec<u32>>(),
            r.norms.iter().map(|x| x.to_bits()).collect::<Vec<u32>>(),
            r.weights.iter().flatten().map(|x| x.to_bits()).collect::<Vec<u32>>(),
        )
    };

    // A3: n = 2 with the same batch twice = the plain step.
    let plain = match board().and_then(|mut b| b.accum_run(&a, (B, T), &batches, &params, &opt, 1, STEPS, &|s, _| s)) {
        Ok(r) => r,
        Err(e) => return fail(rows, e),
    };
    let twice = match board().and_then(|mut b| b.accum_run(&a, (B, T), &batches, &params, &opt, 2, STEPS, &|s, _| s)) {
        Ok(r) => r,
        Err(e) => return fail(rows, e),
    };
    let (pb, tb) = (bits(&plain), bits(&twice));
    let w_diff = pb.2.iter().zip(&tb.2).filter(|(p, q)| p != q).count();
    let a3 = pb.0 == tb.0 && pb.1 == tb.1 && w_diff == 0;
    rows.push(format!(
        "antrenare adunare-sim: A3 n = 2 cu acelasi lot de doua ori fata de pasul obisnuit, {} pasi: {} (pierderi {}, norme {}, greutati diferite {} / {}); lansari pe pas {} fata de {}",
        STEPS,
        if a3 { "ACEIASI BITI" } else { "DIFERIT" },
        if pb.0 == tb.0 { "aceleasi" } else { "diferite" },
        if pb.1 == tb.1 { "aceleasi" } else { "diferite" },
        w_diff,
        pb.2.len(),
        twice.launches[0],
        plain.launches[0]
    ));

    // A4: n different micro-batches against the CPU oracle (PyTorch's accumulation: loss ÷ n, sums in order in f32).
    let run = match board().and_then(|mut b| b.accum_run(&a, (B, T), &batches, &params, &opt, n, STEPS, &|s, i| s * n + i)) {
        Ok(r) => r,
        Err(e) => return fail(rows, e),
    };
    let mut p = params.clone();
    let mut adam = opt.clone();
    let inv = 1.0 / n as f32;
    let mut o_losses = Vec::new();
    for s in 0..STEPS {
        let mut acc: Option<Vec<Vec<f32>>> = None;
        let mut sum = 0.0f64;
        for i in 0..n {
            let (x, y) = &batches[s * n + i];
            let b = Batch { inputs: x, targets: y, batch: B, len: T };
            let (loss, gr) = match train::loss_and_grad(&a, &p, &b) {
                Ok(v) => v,
                Err(e) => return fail(rows, format!("oracolul: {:?}", e)),
            };
            sum += loss as f64;
            let gr: Vec<Vec<f32>> = gr.into_iter().map(|t| t.into_iter().map(|v| v * inv).collect()).collect();
            acc = Some(match acc {
                None => gr,
                Some(prev) => prev.into_iter().zip(gr).map(|(u, v)| u.into_iter().zip(v).map(|(p, q)| p + q).collect()).collect(),
            });
        }
        let mut gr = acc.unwrap_or_default();
        o_losses.push((sum / n as f64) as f32);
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
    let w_dev = mini::rel_dev(&run.weights, &p);
    for (s, (l, o)) in run.losses.iter().zip(&o_losses).enumerate() {
        rows.push(format!(
            "antrenare adunare-sim: pasul {} ({} micro-loturi): pierderea {:.4}, norma {:.4}, {} lansari; oracolul: {:.4}",
            s + 1,
            n,
            l,
            run.norms[s],
            run.launches[s],
            o
        ));
    }
    let a4 = worst_loss <= TOL && w_dev <= TOL;
    rows.push(format!(
        "antrenare adunare-sim: A4 n = {} fata de oracol: {} (pierderi {:.1e}, greutati {:.1e}; toleranta 1e-3)",
        n,
        if a4 { "ACELEASI NUMERE" } else { "DIFERIT" },
        worst_loss,
        w_dev
    ));
    rows.push(format!(
        "antrenare adunare-sim: arena placii cu zona acc: {} octeti (din care acc {} = 4 x greutati)",
        run.arena, run.extra
    ));
    rows.push(format!("antrenare adunare-sim: {}", if a3 && a4 { "TRECE" } else { "ESUAT" }));
    rows
}
