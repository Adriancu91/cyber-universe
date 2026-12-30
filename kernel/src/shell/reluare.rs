//! P6-459 (C-198 step 3.2): the OS keeps a long training going on its own.
//!
//! - **Resume after a cut** (`reia N` in the automatic list): a boot that finds the list cut off (the marker
//!   `auto/in-lucru.txt`) looks at the command the report says was running (`in lucru (inceput): …`). When it is a #513
//!   training row with checkpoints (`--pasi-513 N … --punct-513 M`) and the checkpoint on the own disk is unfinished
//!   (same kind, the signature the row wrote in the report (P6-525), step 1 … N-1, not stopped at the recipe's budget), the list goes on from that row — the row itself
//!   continues from the checkpoint (P6-426: same weights, m, v, the same batches) — at most N times per list (counted
//!   in the report, `== RELUARE k din N`). Anything else = the old way: INTRERUPT, list renamed, restart.
//!   Without `reia` in the list nothing changes (the centre decides per list).
//! - **Stay on** (`ramai` in the list, `auto.rs`): after the list the OS stays on, without the restart.
//! - **Rotation** (`antrenare roteste [--pastreaza K]`): the models `model_513_pas_<N>.kgr` (+ `.ref`) next to the
//!   checkpoint; the newest K stay (default 3). It only SHOWS what would go, unless Adrian's key
//!   `hub/permite-rotire` is on the stick (deleting needs his separate "da", `REGULI.md` §7). The checkpoint itself is
//!   never touched (its safe rewrite already keeps only the last whole version).
//!
//! Idea: checkpoint/restart of batch jobs (job schedulers requeue a job that dies, it restarts from its checkpoint);
//! our own code and format.

use crate::fs;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most resumes a list may ask for.
pub const MAX_RESUMES: usize = 5;
/// The report's line before every resumed part (counted to know how many there were).
pub const MARK: &str = "== RELUARE ";
/// The report's line a board test writes when it starts (auto.rs).
const STARTED: &str = "in lucru (inceput): ";

/// What the checkpoint on the disk says (only its head).
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub kind_ok: bool,
    /// P6-525: the row this checkpoint belongs to (`ckpt_513_signature`).
    pub sig: String,
    pub step: usize,
    pub at_budget: bool,
    /// P6-519 step 4: the end of a patch phase (its own row is done; only its token run goes on from it).
    pub phase_end: bool,
}

/// The command a cut-off report was running: the last `in lucru (inceput): <cmd> (de la …` line.
pub fn cut_command(report: &str) -> Option<String> {
    let line = report.lines().rev().find(|l| l.starts_with(STARTED))?;
    let rest = &line[STARTED.len()..];
    let cmd = rest.split(" (de la ").next().unwrap_or(rest).trim();
    (!cmd.is_empty()).then(|| String::from(cmd))
}

/// R74-1: the number `k` (from 1) of the `== [k/N] … ==` header the report wrote before its last `in lucru (inceput):`.
pub fn cut_row(report: &str) -> Option<usize> {
    let (mut header, mut cut) = (None, None);
    for l in report.lines() {
        if let Some(rest) = l.strip_prefix("== [") {
            header = rest.split_once('/').and_then(|(k, _)| k.parse::<usize>().ok());
        } else if l.starts_with(STARTED) {
            cut = header;
        }
    }
    cut
}

/// P6-525: what a #513 row writes into the report (`auto::progress`) before its first step: the signature of the
/// checkpoints it takes and writes.
const SIGNED: &str = "#513: semnatura punctelor de control: ";

/// The text of that row.
pub fn signed(sig: &str) -> String {
    format!("{}{}", SIGNED, sig)
}

/// The signature the report shows for `cmd` (of its last start that got that far; other rows' do not count).
pub fn row_signature<'a>(report: &'a str, cmd: &str) -> Option<&'a str> {
    let (mut ours, mut sig) = (false, None);
    for l in report.lines() {
        if let Some(rest) = l.strip_prefix(STARTED) {
            ours = rest.split(" (de la ").next().is_some_and(|c| c.trim() == cmd);
        } else if ours && l.starts_with("pe parcurs ") {
            sig = l.split_once(SIGNED).map(|(_, s)| s.trim()).or(sig);
        }
    }
    sig
}

/// `(steps, every)` of a #513 training row that keeps checkpoints (`--pasi-513 N` … `--punct-513 M`); the test builds'
/// `test-placa-sim` reads like `test-placa`.
pub fn training_row(cmd: &str) -> Option<(usize, usize)> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    if !matches!(words.first(), Some(&"test-placa") | Some(&"test-placa-sim")) {
        return None;
    }
    let after = |flag: &str| words.iter().position(|w| *w == flag).and_then(|i| words.get(i + 1)).and_then(|n| n.parse::<usize>().ok());
    let steps = after("--pasi-513")?;
    let every = after("--punct-513")?;
    (steps > 0 && every > 0).then_some((steps, every))
}

/// P6-519 step 5: the phase a `--faza-bucati` row runs now: `true` = the tokens (its patch phase ended, or the tokens
/// already started and were cut), `false` = the patches; and why. `point` = the head of the checkpoint on the disk: (signature,
/// `oprit`, step); `agreed` = `antrenare punct-nou` was given, so a new run may start. Whether that checkpoint is this very
/// row's is judged where the run takes it (`gpu_i14::ckpt_513_find`): a stranger's phase end refuses the row.
pub fn row_phase(point: Option<(&str, Option<&str>, usize)>, steps: usize, agreed: bool) -> (bool, &'static str) {
    let Some((sig, stopped, step)) = point else { return (false, "niciun punct de control") };
    if agreed {
        return (false, "rulare noua, ceruta cu `antrenare punct-nou`");
    }
    if stopped == Some(crate::drivers::gpu_i14::CKPT_513_AT_PHASE_END) {
        return (true, "punctul de pe disc e capatul fazei pe bucati");
    }
    // R4-1 (e25-revizie-os): P6-599 (K5) puts the data fingerprint after the phase's words, so the phase is read from the
    // signature without it (before: every fingerprinted token checkpoint read as "not a patch phase", and a token phase
    // cut in the middle was refused at the resume as "both phases done").
    let sig = nvidia_ga104::ckpt_guard::data_of(sig).map_or(sig, |(base, _, _)| base);
    let tokens = sig.rsplit_once("; ").is_some_and(|(_, last)| last.starts_with("dupa bucati "));
    match (tokens, stopped.is_none() && step > 0 && step < steps) {
        (true, true) => (true, "punctul de pe disc e din faza pe simboluri, neterminata"),
        (true, false) => (false, "punctul de pe disc e al unei rulari terminate"),
        (false, _) => (false, "punctul de pe disc nu e al unei faze pe bucati incheiate"),
    }
}

/// How many times this report was already resumed.
pub fn resumes_done(report: &str) -> usize {
    report.lines().filter(|l| l.starts_with(MARK)).count()
}

/// The decision at boot: `Ok((index of the row in the list, the report's line))` = resume from that row;
/// `Err(why)` = not resumed (the old INTRERUPT).
pub fn decide(report: &str, commands: &[String], max: usize, point: Option<Point>) -> Result<(usize, String), String> {
    if max == 0 {
        return Err(String::from("lista nu cere reluarea (`reia N`)"));
    }
    let cmd = cut_command(report).ok_or_else(|| String::from("raportul nu arata un test pe placa pornit (doar antrenarile #513 cu puncte se reiau)"))?;
    let (steps, _) = training_row(&cmd).ok_or_else(|| format!("`{}` nu e o antrenare #513 cu puncte de control (`--pasi-513 N … --punct-513 M`)", cmd))?;
    // R74-1 (e25-revizie-motor): a list may hold the same row twice (the night list's [4/7] and [5/7]); the row cut is the
    // one whose header the report wrote before its last start, not the first with the same text.
    let idx = cut_row(report)
        .and_then(|k| k.checked_sub(1))
        .filter(|&i| commands.get(i) == Some(&cmd))
        .or_else(|| commands.iter().position(|c| *c == cmd))
        .ok_or_else(|| format!("`{}` nu mai e in lista", cmd))?;
    let done = resumes_done(report);
    if done >= max {
        return Err(format!("reluarile s-au terminat ({} din {})", done, max));
    }
    let p = point.ok_or_else(|| String::from("niciun punct de control pe discul propriu"))?;
    if !p.kind_ok {
        return Err(String::from("punctul de pe disc nu e al unei antrenari #513 pe placa"));
    }
    // P6-525 (probe D, 17 Dec): a row cut before its first checkpoint found the one of another row and the report said
    // RELUARE from it, while the run itself refused it and started from step 1.
    // P6-519 step 4: a token run cut before its own first checkpoint finds the end of its recipe's patch phase again.
    let change = p.phase_end && row_signature(report, &cmd).is_some_and(|s| crate::drivers::gpu_i14::ckpt_513_after_patches(&p.sig).as_deref() == Some(s));
    match row_signature(report, &cmd) {
        Some(sig) if sig == p.sig || change => {}
        Some(_) => return Err(format!("punctul de pe disc (pasul {}) e al altui rand ({}); randul taiat nu apucase sa scrie unul", p.step, p.sig)),
        None => return Err(format!("randul a fost taiat inainte de primul pas: punctul de pe disc (pasul {}; {}) nu e scris de el", p.step, p.sig)),
    }
    if p.at_budget || (p.phase_end && !change) {
        return Err(format!("punctul de pe disc e al unei rulari terminate (oprita la buget sau la capatul fazei pe bucati dupa pasul {})", p.step));
    }
    if p.step == 0 || p.step >= steps {
        return Err(format!("punctul de pe disc e la pasul {} din {}: nimic de reluat", p.step, steps));
    }
    Ok((idx, format!("{}{} din {}: `{}` continua de la punctul de control, pasul {} din {} ==", MARK, done + 1, max, cmd, p.step, steps)))
}

/// The head of the checkpoint the cut row of this report writes (None = none, or unreadable). P6-484: a probe (at most
/// 26 000 steps) keeps it in `punct-proba.ck` (P6-471), a run that counts in `punct.ck`; looking only at `punct.ck` judged
/// a cut probe by another run's checkpoint.
pub fn point_on_disk(report: &str) -> Option<Point> {
    let (steps, _) = training_row(&cut_command(report)?)?;
    let h = super::punct_control::head(crate::drivers::gpu_i14::ckpt_513_path_for(steps)).ok()?;
    Some(Point {
        sig: String::from(h.get("semnatura").unwrap_or("-")),
        kind_ok: h.get("fel") == Some(crate::drivers::gpu_i14::CKPT_513_KIND),
        step: h.get("pas").and_then(|x| x.parse().ok()).unwrap_or(0),
        // P6-519 step 3: nor a patch phase that came to its end (its row has no more steps to do).
        at_budget: h.get("oprit") == Some("buget"),
        phase_end: h.get("oprit") == Some(crate::drivers::gpu_i14::CKPT_513_AT_PHASE_END),
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Rotation of the models next to the checkpoint.

/// Adrian's key for deleting old models (on the stick; the test builds: the test disk).
#[cfg(not(feature = "test-auto"))]
const KEY: &str = "/usb/hub/permite-rotire";
#[cfg(feature = "test-auto")]
const KEY: &str = "/disk/hub/permite-rotire";
const DEFAULT_KEEP: usize = 3;
const MAX_KEEP: usize = 100;
const P: &str = "antrenare roteste";
const USAGE: &str = "folosire: antrenare roteste [--pastreaza K] (modelele model_513_pas_<N>.kgr de langa punctul #513: raman cele mai noi K, implicit 3; sterge doar cu cheia hub/permite-rotire a lui Adrian, altfel doar arata)";

/// The step of a model file `model_513_pas_<N>.kgr` / `.ref` (None for any other name).
pub fn model_step(name: &str) -> Option<usize> {
    let rest = name.strip_prefix("model_513_pas_")?;
    let n = rest.strip_suffix(".kgr").or_else(|| rest.strip_suffix(".ref"))?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok()).flatten()
}

/// Which files go: the files of the steps older than the newest `keep` steps (a step's `.kgr` and `.ref` together).
/// Other names are never touched. Returned sorted by step.
pub fn to_delete(names: &[String], keep: usize) -> Vec<String> {
    let mut steps: Vec<usize> = names.iter().filter_map(|n| model_step(n)).collect();
    steps.sort_unstable();
    steps.dedup();
    let cut = steps.len().saturating_sub(keep);
    let old = &steps[..cut];
    let mut out: Vec<(usize, String)> = names.iter().filter_map(|n| model_step(n).filter(|s| old.contains(s)).map(|s| (s, n.clone()))).collect();
    out.sort();
    out.into_iter().map(|(_, n)| n).collect()
}

/// P6-556: `gone` without the files of the last finished run's model (`last` = its path).
fn spared(gone: Vec<String>, last: Option<&str>) -> Vec<String> {
    let step = last.and_then(|p| model_step(p.rsplit('/').next().unwrap_or(p)));
    gone.into_iter().filter(|n| step.is_none() || model_step(n) != step).collect()
}

/// `antrenare roteste [--pastreaza K]`.
pub fn roteste(args: &[&str]) -> Vec<String> {
    let keep = match args {
        [] => DEFAULT_KEEP,
        ["--pastreaza", k] => match k.parse::<usize>() {
            Ok(k) if (1..=MAX_KEEP).contains(&k) => k,
            _ => return alloc::vec![format!("{}: --pastreaza intre 1 si {}", P, MAX_KEEP)],
        },
        _ => return alloc::vec![String::from(USAGE)],
    };
    let dir = crate::drivers::gpu_i14::CKPT_513_DIR;
    let names: Vec<String> = match fs::list(dir) {
        Ok(l) => l.into_iter().filter(|(_, k)| *k == fs::Kind::File).map(|(n, _)| n).collect(),
        Err(e) => return alloc::vec![format!("{}: {}: {} (nimic de rotit)", P, dir, e.message())],
    };
    let models = names.iter().filter(|n| model_step(n).is_some()).count();
    // P6-556: "newest" is by step, and a 2-hour run stops at half the steps of a night: the last run's model always stays.
    let last = super::antrenare_model513::last_model().ok();
    let gone = spared(to_delete(&names, keep), last.as_deref());
    let bytes: u64 = gone.iter().map(|n| fs::size(&format!("{}/{}", dir, n)).unwrap_or(0)).sum();
    let mut rows = alloc::vec![format!(
        "{}: {}: {} fisiere de model, raman cele mai noi {} pasi; de sters: {} ({} MiB)",
        P,
        dir,
        models,
        keep,
        gone.len(),
        bytes >> 20
    )];
    if gone.is_empty() {
        return rows;
    }
    let key = fs::kind(KEY).is_ok();
    for n in &gone {
        let path = format!("{}/{}", dir, n);
        if !key {
            rows.push(format!("{}: ar sterge {}", P, path));
            continue;
        }
        match fs::remove(&path) {
            Ok(()) => rows.push(format!("{}: sters {}", P, path)),
            Err(e) => rows.push(format!("{}: NU s-a sters {}: {}", P, path, e.message())),
        }
    }
    if key {
        let _ = fs::flush(dir);
        rows.push(format!("{}: gata (cheia {} e pusa)", P, KEY));
    } else {
        rows.push(format!("{}: NIMIC STERS: stergerea cere cheia lui Adrian {} (\"da\" separat, REGULI.md §7)", P, KEY));
    }
    rows
}

/// Checks without a disk (every `auto` test build): the cut row, the decision, the rotation's choice.
pub fn self_test() {
    let row = "test-placa-sim --baza --lot-513 6 --pasi-513 400 --punct-513 100";
    let report = format!("== [1/2] uptime ==\nin lucru: uptime (de la x)\n== [2/2] {} ==\n{}{} (de la 2026-12-14 05:00:00; randurile ...)\npe parcurs 2026-12-14 05:00:09: {}\npe parcurs: pas 150\n", row, STARTED, row, signed("model; pasi 400"));
    assert_eq!(cut_command(&report).as_deref(), Some(row), "reluare: randul taiat");
    assert_eq!(training_row(row), Some((400, 100)), "reluare: randul de antrenare");
    assert_eq!(training_row("test-placa --baza --lot-513 6 --pasi-513 400"), None, "reluare: fara puncte nu se reia");
    let list = alloc::vec![String::from("uptime"), String::from(row)];
    let point = |step: usize| Point { kind_ok: true, sig: String::from("model; pasi 400"), step, at_budget: false, phase_end: false };
    let good = Some(point(200));
    let d = decide(&report, &list, 2, good.clone());
    assert!(matches!(&d, Ok((1, l)) if l.starts_with("== RELUARE 1 din 2") && l.contains("pasul 200 din 400")), "reluare: {:?}", d);
    assert!(decide(&report, &list, 0, good.clone()).is_err(), "reluare: fara `reia`");
    let twice = format!("{}{}\n{}\n", report, d.as_ref().map(|x| x.1.clone()).unwrap_or_default(), "== RELUARE 2 din 2: x ==");
    assert!(decide(&twice, &list, 2, good.clone()).is_err_and(|e| e.contains("s-au terminat")), "reluare: limita");
    assert!(decide(&report, &list, 2, None).is_err(), "reluare: fara punct");
    assert!(decide(&report, &list, 2, Some(point(400))).is_err(), "reluare: punct terminat");
    assert!(decide(&report, &list, 2, Some(Point { at_budget: true, ..point(200) })).is_err(), "reluare: oprit la buget");
    assert!(decide(&report, &list, 2, Some(Point { kind_ok: false, ..point(200) })).is_err(), "reluare: alt fel");
    assert!(decide(&report, &[String::from("uptime")], 2, good).is_err(), "reluare: randul nu mai e in lista");
    // P6-525: another row's checkpoint is not this row's, nor one found by a row cut before it said what it writes; a
    // second cut, before the resumed row says it again, still has the first start's signature.
    let other = Some(Point { sig: String::from("model; pasi 900"), ..point(200) });
    assert!(decide(&report, &list, 2, other).is_err_and(|e| e.contains("al altui rand")), "reluare: punctul altui rand");
    // P6-519 step 4: the end of the patch phase: not for its own row (no more steps on patches), only for the token run of
    // exactly the same recipe, steps and batch.
    let patch_sig = "model; pasi 400; lot 6 x 128; date sintetice; rata kronos 1 2; ferestre pachet; bucati 4";
    let token_sig = "model; pasi 400; lot 6 x 512; date sintetice; rata kronos 1 2; ferestre pachet; dupa bucati 4";
    assert_eq!(crate::drivers::gpu_i14::ckpt_513_after_patches(patch_sig).as_deref(), Some(token_sig), "reluare: semnatura trecerii");
    assert_eq!(crate::drivers::gpu_i14::ckpt_513_after_patches(token_sig), None, "reluare: trecerea se face o singura data");
    let says = |sig: &str| report.replace("model; pasi 400", sig);
    let end = |sig: &str| Some(Point { sig: String::from(sig), phase_end: true, ..point(200) });
    assert!(decide(&says(token_sig), &list, 2, end(patch_sig)).is_ok(), "reluare: taiat imediat dupa trecere");
    assert!(decide(&says(patch_sig), &list, 2, end(patch_sig)).is_err_and(|e| e.contains("terminate")), "reluare: faza pe bucati incheiata");
    for wrong in [token_sig.replace("pasi 400", "pasi 800"), token_sig.replace("kronos 1", "kronos 3"), token_sig.replace("lot 6", "lot 2"), token_sig.replace("; dupa bucati 4", "")] {
        assert!(decide(&says(&wrong), &list, 2, end(patch_sig)).is_err(), "reluare: trecerea altui rand: {}", wrong);
    }
    let going = Some(Point { sig: String::from(patch_sig), ..point(200) });
    assert!(decide(&says(token_sig), &list, 2, going).is_err(), "reluare: faza pe bucati neincheiata");
    // P6-519 step 5: the phase of a `--faza-bucati` row.
    let end = Some(crate::drivers::gpu_i14::CKPT_513_AT_PHASE_END);
    for (point, agreed, tokens) in [
        (None, false, false),
        (Some((patch_sig, None, 200)), false, false),
        (Some((patch_sig, end, 200)), false, true),
        (Some((patch_sig, end, 200)), true, false),
        (Some((token_sig, None, 300)), false, true),
        (Some((token_sig, Some("buget"), 300)), false, false),
        (Some((token_sig, None, 400)), false, false),
        (Some(("model; pasi 400", None, 200)), false, false),
    ] {
        assert_eq!(row_phase(point, 400, agreed).0, tokens, "reluare: faza randului --faza-bucati: {:?}", point);
    }
    // R4-1 (e25-revizie-os): the same rows with the data fingerprint of a package run (K5, P6-599).
    let fp = "0".repeat(64);
    let token_fp = nvidia_ga104::ckpt_guard::with_data(token_sig, &fp, &fp).expect("reluare: amprenta");
    let patch_fp = nvidia_ga104::ckpt_guard::with_data(patch_sig, &fp, &fp).expect("reluare: amprenta");
    for (point, tokens) in [
        (Some((patch_fp.as_str(), None, 200)), false),
        (Some((patch_fp.as_str(), end, 200)), true),
        (Some((token_fp.as_str(), None, 300)), true),
        (Some((token_fp.as_str(), Some("buget"), 300)), false),
        (Some((token_fp.as_str(), None, 400)), false),
    ] {
        assert_eq!(row_phase(point, 400, false).0, tokens, "reluare: faza randului --faza-bucati cu amprenta (R4-1): {:?}", point);
    }
    // R74-1 (e25-revizie-motor): the same row twice in the list, cut in the second: resumed from the second.
    let twin = alloc::vec![String::from("uptime"), String::from(row), String::from(row), String::from("uptime")];
    let cut_second = format!(
        "== [1/4] uptime ==\n== [2/4] {r} ==\n{s}{r} (de la a)\npe parcurs a: {g}\n-- gata\n== [3/4] {r} ==\n{s}{r} (de la b)\npe parcurs b: {g}\n",
        r = row,
        s = STARTED,
        g = signed("model; pasi 400")
    );
    assert_eq!(cut_row(&cut_second), Some(3), "reluare: randul taiat dupa antet (R74-1)");
    assert!(matches!(decide(&cut_second, &twin, 2, Some(point(200))), Ok((2, _))), "reluare: al doilea din doua randuri identice (R74-1)");
    let resumed_second = format!("{}== RELUARE 1 din 2: x ==\n== [3/4] {r} ==\n{s}{r} (de la c)\n", cut_second, r = row, s = STARTED);
    assert!(matches!(decide(&resumed_second, &twin, 2, Some(point(300))), Ok((2, _))), "reluare: taiat a doua oara in al doilea (R74-1)");
    let cut_first = String::from(cut_second.split("-- gata").next().unwrap_or(""));
    assert!(matches!(decide(&cut_first, &twin, 2, Some(point(200))), Ok((1, _))), "reluare: taiat in primul din doua (R74-1)");
    // A header that does not name the cut row (an older report, another list): the first row with that text, as before.
    let moved = alloc::vec![String::from("uptime"), String::from("uptime"), String::from(row)];
    assert!(matches!(decide(&report, &moved, 2, Some(point(200))), Ok((2, _))), "reluare: antetul nu se potriveste (R74-1)");
    let early = report.replace("semnatura", "-");
    assert!(decide(&early, &list, 2, Some(point(200))).is_err_and(|e| e.contains("inainte de primul pas")), "reluare: taiat devreme");
    let again = format!("{}{}{} (de la y)\n", report, STARTED, row);
    assert!(decide(&again, &list, 2, Some(point(200))).is_ok(), "reluare: taiat a doua oara");
    let next = format!("{}{}test-placa-sim --pasi-513 900 --punct-513 100 (de la y)\npe parcurs z: {}\n{}{} (de la y)\n", report, STARTED, signed("model; pasi 900"), STARTED, row);
    assert_eq!(row_signature(&next, row), Some("model; pasi 400"), "reluare: semnatura altui rand nu conteaza");
    // P6-484: the checkpoint looked at is the one the row writes.
    #[cfg(not(feature = "test-gpu-sim"))]
    {
        use crate::drivers::gpu_i14::{ckpt_513_path_for, CKPT_513_PATH, CKPT_513_PROBE_PATH};
        assert_eq!(ckpt_513_path_for(400), CKPT_513_PROBE_PATH, "reluare: punctul unei probe");
        assert_eq!(ckpt_513_path_for(26_000), CKPT_513_PROBE_PATH, "reluare: punctul celei mai lungi probe");
        assert_eq!(ckpt_513_path_for(36_446), CKPT_513_PATH, "reluare: punctul unei rulari care conteaza");
    }
    let names: Vec<String> = ["model_513_pas_100.kgr", "model_513_pas_300.kgr", "model_513_pas_300.ref", "model_513_pas_200.kgr", "model_513_pas_400.kgr", "punct.ck", "model_513_pas_x.kgr", "alt.kgr"]
        .iter()
        .map(|s| String::from(*s))
        .collect();
    assert_eq!(to_delete(&names, 2), alloc::vec![String::from("model_513_pas_100.kgr"), String::from("model_513_pas_200.kgr")], "rotire: 2 raman");
    assert_eq!(to_delete(&names, 3), alloc::vec![String::from("model_513_pas_100.kgr")], "rotire: 3 raman");
    assert!(to_delete(&names, 10).is_empty(), "rotire: nimic de sters");
    assert_eq!(spared(to_delete(&names, 2), Some("/disk/x/model_513_pas_100.kgr")), alloc::vec![String::from("model_513_pas_200.kgr")], "rotire: modelul ultimei rulari ramane");
    assert_eq!(spared(to_delete(&names, 2), None).len(), 2, "rotire: fara ultima rulare");
    assert_eq!(to_delete(&names, 1).len(), 4, "rotire: .ref merge cu pasul lui");
    crate::info!("test: reluarea dupa pana (P6-459): randul taiat, decizia, limita, rotirea modelelor OK");
}
