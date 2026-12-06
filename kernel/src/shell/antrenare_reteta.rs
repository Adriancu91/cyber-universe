//! P6-378 (C-183 A0, cyber-gpu `9b09997`, note `C-183_A0_pachetul-kronos`, sessions 401–402):
//! `antrenare reteta <reteta.json> [--ferestre <ferestre.bin>]` and `antrenare reteta --proba` — reads the recipe of
//! a Kronos start package (`comanda_windows`, the Windows `laborator_date` command) into the long loop's settings with
//! Cyber-GPU's `KronosArgs::from_command` → `RunConfig::from_kronos` (Kronos's own f64 arithmetic, same bits), and
//! checks that a window list (`ferestre.bin`, KFE1) belongs to the same recipe. Pure CPU, nothing touches the board:
//! this is the part of O1 that replaces hand-written settings. `--proba` replays Cyber-GPU's T433 on the fixture
//! written by Kronos's unchanged code (`date_reteta/`): every setting and 24 learning-rate points bit for bit.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use gpu_compute::kfe1::Windows;
use gpu_compute::run_loop::{KronosArgs, RunConfig};

const USAGE: &str = "folosire: antrenare reteta <reteta.json> [--ferestre <ferestre.bin>] | antrenare reteta --proba   (reteta pachetului Kronos -> setarile buclei lungi; doar citire, pe procesor)";

pub const FIXTURE: &str = include_str!("date_reteta/reteta_fixtura.json");
const EXPECTED: &str = include_str!("date_reteta/asteptat.txt");

/// `comanda_windows` from a `reteta.json`: a one-line string. Kronos writes it with `json.dumps`; an escape (`\`)
/// would mean a character the command parser does not expect, so it is refused rather than guessed.
pub fn comanda_windows(json: &str) -> Result<&str, String> {
    let key = "\"comanda_windows\"";
    let at = json.find(key).ok_or_else(|| String::from("reteta.json: lipseste comanda_windows"))?;
    let rest = json[at + key.len()..].trim_start();
    let rest = rest.strip_prefix(':').ok_or_else(|| String::from("reteta.json: comanda_windows fara ':'"))?.trim_start();
    let rest = rest.strip_prefix('"').ok_or_else(|| String::from("reteta.json: comanda_windows nu e text"))?;
    let end = rest.find('"').ok_or_else(|| String::from("reteta.json: comanda_windows neterminata"))?;
    let cmd = &rest[..end];
    if cmd.contains('\\') {
        return Err(String::from("reteta.json: comanda_windows are caractere scapate (\\); refuz"));
    }
    Ok(cmd)
}

fn describe(a: &KronosArgs, c: &RunConfig) -> Vec<String> {
    let mut out = Vec::new();
    out.push(format!(
        "antrenare reteta: reteta {} ({}), buget {} s, faza pe bucati {} s (K = {}), adunare {}, lot {}, context {} -> {} simboluri pe pas",
        a.reteta,
        if a.reteta == 1 { "intai pe bucati" } else { "doar simboluri" },
        c.budget_s,
        c.patch_s,
        a.k_bucata(),
        c.micro,
        c.batch,
        c.ctx,
        c.symbols_per_step()
    ));
    out.push(format!(
        "antrenare reteta: rata varf {}, incalzire {} s, racire {} s, semnale la {} s; modelul {} straturi, {} capete, E {}",
        c.lr.peak, c.lr.warmup_s, c.lr.cooldown_s, c.signal_every_s, a.straturi, a.capete, a.n_emb
    ));
    out
}

pub fn command(args: &[&str]) -> Vec<String> {
    match args {
        ["--proba"] => proba(),
        [path] => from_files(path, None),
        [path, "--ferestre", w] => from_files(path, Some(w)),
        _ => alloc::vec![String::from(USAGE)],
    }
}

fn from_files(path: &str, windows: Option<&str>) -> Vec<String> {
    let run = || -> Result<Vec<String>, String> {
        let b = crate::fs::read_all(path).map_err(|e| format!("nu pot citi {}: {}", path, e.message()))?;
        let json = core::str::from_utf8(&b).map_err(|_| format!("{}: nu e text UTF-8", path))?;
        let a = KronosArgs::from_command(comanda_windows(json)?).map_err(|e| format!("{}: {}", path, e))?;
        let c = RunConfig::from_kronos(&a);
        let mut out = describe(&a, &c);
        if let Some(wp) = windows {
            let f = crate::fs::read_all(wp).map_err(|e| format!("nu pot citi {}: {}", wp, e.message()))?;
            let w = Windows::parse(&f).map_err(|e| format!("{}: {}", wp, e))?;
            a.check_windows(&w).map_err(|e| format!("{}: {}", wp, e))?;
            out.push(format!(
                "antrenare reteta: {}: {} ferestre, adunare {}, lot {}, context {}, K {} = ale retetei",
                wp,
                w.len(),
                w.accumulation,
                w.batch,
                w.context,
                w.k
            ));
        }
        Ok(out)
    };
    match run() {
        Ok(v) => v,
        Err(e) => alloc::vec![format!("antrenare reteta: REFUZAT: {}", e)],
    }
}

fn f64_hex(hex: &str) -> Option<f64> {
    u64::from_str_radix(hex, 16).ok().map(f64::from_bits)
}

fn expected(name: &str) -> Option<&'static str> {
    EXPECTED.lines().find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(' ')))
}

/// A KFE1 window list with this header and one step of windows (the package's FORMAT.md, as T433 builds it).
pub(super) fn kfe1(accumulation: u32, batch: u32, context: u32, k: u32) -> Vec<u8> {
    let groups = ["en", "wiki", "web", "carti", "ro_alt", "cod", "numere"];
    let mut f = b"KFE1".to_vec();
    f.extend(1u32.to_le_bytes());
    f.extend(1u64.to_le_bytes());
    for v in [accumulation, batch, context, k, groups.len() as u32] {
        f.extend(v.to_le_bytes());
    }
    for g in groups {
        f.extend((g.len() as u32).to_le_bytes());
        f.extend(g.as_bytes());
    }
    let n = (accumulation * batch) as usize;
    for i in 0..n {
        f.extend((i as i64 * 1000).to_le_bytes());
    }
    f.extend((0..n).map(|i| (i % 7) as u8));
    f
}

/// Cyber-GPU's T433 (R1, R2, R4, R5, R6) replayed in the OS on the fixture written by Kronos's code.
pub fn proba() -> Vec<String> {
    let mut out = Vec::new();
    let mut bad = 0usize;
    let a = match comanda_windows(FIXTURE).and_then(|c| KronosArgs::from_command(c).map_err(|e| format!("{}", e))) {
        Ok(a) => a,
        Err(e) => return alloc::vec![format!("antrenare reteta: proba: PICA: fixtura nu se citeste: {}", e)],
    };
    let c = RunConfig::from_kronos(&a);
    out.extend(describe(&a, &c));
    // R1: every setting = Kronos's, bit for bit.
    let floats = [
        ("buget", c.budget_s),
        ("prag_bucati", c.patch_s),
        ("incalzire", c.lr.warmup_s),
        ("racire", c.lr.cooldown_s),
        ("rata_varf", c.lr.peak),
        ("semnale", c.signal_every_s),
    ];
    let ints = [("adunare", c.micro), ("lot", c.batch), ("context", c.ctx), ("k", a.k_bucata())];
    let mut same = 0;
    for (name, v) in floats {
        if expected(name).and_then(f64_hex).map(|x| x.to_bits()) == Some(v.to_bits()) {
            same += 1;
        } else {
            bad += 1;
            out.push(format!("antrenare reteta: proba: R1 {} diferit ({})", name, v));
        }
    }
    for (name, v) in ints {
        if expected(name) == Some(format!("{}", v).as_str()) {
            same += 1;
        } else {
            bad += 1;
            out.push(format!("antrenare reteta: proba: R1 {} diferit ({})", name, v));
        }
    }
    out.push(format!("antrenare reteta: proba: R1 setarile fata de Kronos: {} din 10 ACEIASI BITI", same));
    // R2: the rate and the phase at 24 chosen seconds = Kronos's rata_dupa_ceas / secunde_bucati.
    let (mut n, mut ok) = (0, 0);
    for l in EXPECTED.lines().filter(|l| l.starts_with("rata ")) {
        n += 1;
        let p: Vec<&str> = l.split(' ').collect();
        let (Some(now), Some(rate)) = (p.get(1).and_then(|h| f64_hex(h)), p.get(2).and_then(|h| f64_hex(h))) else {
            continue;
        };
        let phase = if now < c.patch_s { "bucati" } else { "simboluri" };
        if c.lr.at(now, c.budget_s).to_bits() == rate.to_bits() && p.get(3) == Some(&phase) {
            ok += 1;
        }
    }
    if n != 24 || ok != n {
        bad += 1;
    }
    out.push(format!("antrenare reteta: proba: R2 rata si faza in {} momente: {} din {} ACEIASI BITI", n, ok, n));
    // R4: defaults (recipe 0 = 60 min, tokens only, accumulation 8).
    let r4 = KronosArgs::from_command("--reteta 0 --iesire x")
        .map(|a0| {
            let c0 = RunConfig::from_kronos(&a0);
            a0 == KronosArgs::DEFAULT && (c0.budget_s, c0.patch_s, c0.micro, c0.batch, c0.ctx) == (3600.0, 0.0, 8, 12, 512)
        })
        .unwrap_or(false);
    if !r4 {
        bad += 1;
    }
    // R5: commands that must be refused.
    let refused = [
        "--reteta 1 --iesire x --necunoscut 3",
        "--reteta 1 --iesire x --amestec-2 en=1 --minut-schimb 5",
        "--reteta 1 --minute nan",
        "--reteta 2",
        "--reteta 1 --k 1",
        "--reteta 0 --minute=38",
        "",
    ];
    let r5 = refused.iter().filter(|t| KronosArgs::from_command(t).is_err()).count();
    if r5 != refused.len() {
        bad += 1;
    }
    out.push(format!(
        "antrenare reteta: proba: R4 implicitele {}; R5 refuzate {} din {}",
        if r4 { "bune" } else { "GRESITE" },
        r5,
        refused.len()
    ));
    // R6: the window list must be this recipe's.
    let good = Windows::parse(&kfe1(2, 12, 512, 4)).map(|w| a.check_windows(&w).is_ok()).unwrap_or(false);
    let others = [kfe1(2, 6, 512, 4), kfe1(2, 12, 512, 1), kfe1(2, 12, 256, 4), kfe1(8, 12, 512, 4)];
    let r6 = others
        .iter()
        .filter(|f| Windows::parse(f).map(|w| a.check_windows(&w).is_err()).unwrap_or(false))
        .count();
    if !good || r6 != others.len() {
        bad += 1;
    }
    out.push(format!(
        "antrenare reteta: proba: R6 ferestrele retetei {}, ale altor retete refuzate {} din {}",
        if good { "primite" } else { "REFUZATE" },
        r6,
        others.len()
    ));
    out.push(String::from(if bad == 0 { "antrenare reteta: proba: TRECE" } else { "antrenare reteta: proba: PICA" }));
    out
}
