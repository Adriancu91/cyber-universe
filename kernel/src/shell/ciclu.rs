//! The automatic test cycle from the hub (task P6-75, command C-105) — PREPARED, DISABLED BY DEFAULT.
//!
//! A hub command `K-<nr>: ciclu-test os-<N>` (taken by `hub ruleaza` / `hub asculta`) does, on the workstation:
//! (1) `actualizeaza --versiune os-<N>` (that exact release, every file checked against SHA256SUMS, the running version
//! kept in `boot/vechi/`), (2) a restart into it (trial boot + confirmation, revenire.rs), (3) `gpu recupereaza`
//! (Booter Unload; skipped by itself when WPR2 is already down) and `gpu lant` WITHOUT the typed `DA`, (4) the report on
//! the stick, `trimite`, and the answer `integrare/cyber-universe/raspunsuri/K-<nr>.txt` in the hub, (5) back to
//! listening. When the cycle itself fails (the update fails, the new version never confirms, the system falls over
//! during the test) the old version comes back from `boot/vechi/` and the report says so. The chain's own result
//! (all steps passed / stopped at Ix) is a RESULT, not a failure of the cycle.
//!
//! It runs ONLY with both keys, checked at every command: (a) the file `/usb/hub/permite-test-placa`, put on the stick by
//! Adrian; (b) a decision line (`- …`) in the hub's `DECIZII.md` containing `ciclu-test activat`. Adrian's rule today
//! is "writes to the card only with Adrian present" (DECIZII.md, 2026-11-11 14:36): without both keys the command is
//! refused and nothing happens.
//!
//! The phases live in `/usb/hub/ciclu.txt` (they survive the restart): `actualizare` -> `test` -> `test-pornit`
//! (written just before the card is touched) -> done (file removed).
//!
//! P6-96 (command C-143, Adrian's "Da chei", DECIZII.md 2026-11-18 17:48): the keys are on. The test is now the chain that
//! passes on the real board — I9 `c135` by default (`ciclu-test os-<N> --i9 c125|c133|c135|os302` for another one) — and,
//! when #513 is on the stick, `kronos --gpu --n 16 Buna ziua` in the same chain (the keys stand for the `DA`, for that one
//! program). When `gpu recupereaza` does not bring the card back (WPR2 still raised; it never ran on the real board before),
//! the cycle stops cleanly with "trebuie pornire rece (Adrian)" and does not try again. The same test runs from the
//! automatic list (`test-placa` in `auto/teste.txt`, auto.rs) with the same keys: one boot from the stick, the test, the
//! journal up to the hub, back to Windows — no restart in between (C-143 completion of 17:58).
//! Idea: hardware test labs with job queues, A/B updates; our own code.

use super::{auto, hubcmd, raport};
use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

/// The words a decision line in the hub's DECIZII.md must contain (key b).
pub const PHRASE: &str = "ciclu-test activat";
/// The stick the system started from (where `actualizeaza` writes and revenire.rs keeps the old version).
const STICK: &str = "/usb";

/// The phase of a cycle in progress.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Phase {
    /// `actualizeaza` is running (or was cut off).
    Update,
    /// The new version is in place; the test runs after the restart.
    Test,
    /// The test started (the card may have been touched).
    TestStarted,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Update => "actualizare",
            Phase::Test => "test",
            Phase::TestStarted => "test-pornit",
        }
    }
}

/// A cycle in progress: its phase, the hub command, the release and (P6-96) the I9 of the chain (`c135` when absent).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct State {
    pub phase: Phase,
    pub id: String,
    pub tag: String,
    pub i9: String,
    /// P6-351 step 3: the `test-placa …` row of a queue cycle (`Q-<nr>`, `coada.rs`); None = a hub command's cycle.
    pub row: Option<String>,
    /// P6-351 step 4: when the cycle began (RTC seconds since 1970, `inceput=` in `ciclu.txt`); None = unknown.
    pub started: Option<u64>,
}

/// P6-351 step 4: the longest a queue cycle may take, unless `/usb/hub/coada.conf` says `timp_maxim_min=<N>` (15…600).
pub const MAX_MIN_DEFAULT: u32 = 90;

/// The `timp_maxim_min=` line of `coada.conf`; missing, unreadable or outside 15…600 minutes = the default.
pub fn parse_max_min(text: &str) -> u32 {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("timp_maxim_min="))
        .filter_map(|v| v.trim().parse::<u32>().ok())
        .find(|m| (15..=600).contains(m))
        .unwrap_or(MAX_MIN_DEFAULT)
}

/// P6-351 step 4: `Some(minutes)` when a cycle that began at `started` has gone past `max_min` at `now` (both RTC
/// seconds). Unknown times, or a clock that went backwards, never count as too long (the cycle goes on as before).
pub fn too_long(started: Option<u64>, now: Option<u64>, max_min: u32) -> Option<u64> {
    let (a, b) = (started?, now?);
    let min = b.checked_sub(a)? / 60;
    (min > max_min as u64).then_some(min)
}

/// The RTC as seconds since 1970 (the same clock writes and reads `inceput=`).
pub fn rtc_secs() -> Option<u64> {
    let t = crate::drivers::rtc::now()?;
    let days = crate::net::sntp::days_from_civil(t.year as i64, t.month as u32, t.day as u32);
    (days >= 0).then(|| days as u64 * 86_400 + t.hour as u64 * 3600 + t.minute as u64 * 60 + t.second as u64)
}

fn max_min() -> u32 {
    let text = fs::read_all(&format!("{}/coada.conf", hubcmd::dir())).unwrap_or_default();
    parse_max_min(&String::from_utf8_lossy(&text))
}

/// P6-96: the I9 the cycle uses when the command does not name one (the one that passed on the board at os-305/os-306).
pub const I9_DEFAULT: &str = "c135";
/// P6-96: the model the cycle runs after the chain when it is on the stick (`kronos --gpu`, C-141).
pub const K513: &str = "/usb/kronos/kronos_513_q8_0.kgr";
/// P6-100 (C-148 point 5): the same model on the computer's own disk (a partition marked `cyber.rw`, mounted at /disk).
pub const K513_DISK: &str = "/disk/kronos/kronos_513_q8_0.kgr";

/// P6-100: where the cycle finds #513: the own disk when it is marked `cyber.rw` and has it, else the stick
/// (`/bin/kronos` picks its folder the same way: /disk/kronos when /disk has cyber.rw and a model there).
pub fn k513_path() -> Option<&'static str> {
    if fs::own_disk_writable() && fs::kind(K513_DISK).is_ok() {
        return Some(K513_DISK);
    }
    fs::kind(K513).is_ok().then_some(K513)
}
/// P6-96: what `kronos --gpu` generates in the cycle (the command of CITESTE.txt).
pub const K513_ARGS: [&str; 6] = ["kronos", "--gpu", "--n", "16", "Buna", "ziua"];

/// P6-122 (C-158 point 3): Kronos #651 (24 layers, hub `integrare/kronos/MODEL_651.md`), run by the cycle only when the
/// list asks for it (`test-placa … --k651`); #513 stays the default.
pub const K651: &str = "/usb/kronos/kronos_651_q8_0.kgr";
pub const K651_DISK: &str = "/disk/kronos/kronos_651_q8_0.kgr";

/// P6-122: where the cycle finds #651 (as `k513_path`: the own disk first, then the stick).
pub fn k651_path() -> Option<&'static str> {
    if fs::own_disk_writable() && fs::kind(K651_DISK).is_ok() {
        return Some(K651_DISK);
    }
    fs::kind(K651).is_ok().then_some(K651)
}

/// P6-122: the same text as #513 (`K513_ARGS`), with #651's file named.
pub fn k651_args(path: &str) -> [&str; 8] {
    ["kronos", "--gpu", "--model", path, "--n", "16", "Buna", "ziua"]
}

/// What to do at boot with the state found on the stick.
#[derive(Debug, PartialEq, Eq)]
pub enum AtBoot {
    /// No cycle in progress.
    Nothing,
    /// The new version is on trial: wait for its confirmation, then test.
    WaitThenTest,
    /// The new version is confirmed (or there was nothing to update): test now.
    Test,
    /// The new version never confirmed and revenire.rs already put the old one back: report.
    NotConfirmed,
    /// The machine restarted in the middle of `actualizeaza`: report (actualizeaza repairs its files at the next run).
    UpdateCut,
    /// The machine restarted during the test: the old version back, report.
    FellDuringTest,
}

/// The decision, kept pure so the test covers every case. `on_trial` = `boot/incercare.txt` exists;
/// `returned` = `boot/revenit.txt` names this release.
pub fn decide(state: Option<Phase>, on_trial: bool, returned: bool) -> AtBoot {
    match state {
        None => AtBoot::Nothing,
        Some(Phase::Update) => AtBoot::UpdateCut,
        Some(Phase::Test) if returned => AtBoot::NotConfirmed,
        Some(Phase::Test) if on_trial => AtBoot::WaitThenTest,
        Some(Phase::Test) => AtBoot::Test,
        Some(Phase::TestStarted) => AtBoot::FellDuringTest,
    }
}

/// True when the hub command is a test cycle (it then goes through `gate`, never through the allow-list).
pub fn is_cycle(command: &str) -> bool {
    command.split_whitespace().next() == Some("ciclu-test")
}

/// `os-<N>`, or (P6-351 step 2, C-179) `cand-<N><letter>`: a TUF candidate prerelease (P6-348), the same files and
/// SHA256SUMS as a Release.
fn release_name(tag: &str) -> bool {
    super::coada::release_ok(tag)
}

/// `--i9 <x>` checked against the chain's own list (`gpu_golden::i9_option`).
fn i9_ok(x: &str) -> bool {
    crate::drivers::gpu_golden::i9_option(x).is_some()
}

/// `ciclu-test os-<N> [--i9 c125|c133|c135|os302]` -> (the release's name, the I9).
pub fn target(command: &str) -> Result<(String, String), &'static str> {
    let words: Vec<&str> = command.split_whitespace().collect();
    match words.as_slice() {
        ["ciclu-test", tag] if release_name(tag) => Ok((String::from(*tag), String::from(I9_DEFAULT))),
        ["ciclu-test", tag, "--i9", x] if release_name(tag) && i9_ok(x) => Ok((String::from(*tag), String::from(*x))),
        _ => Err("forma corecta: `ciclu-test os-<numar>` sau `ciclu-test os-<numar> --i9 c135` (c125, c133, c135, os302)"),
    }
}

/// Every `test-placa` option in the one order the line must keep (each at most once); the I9 text carries them as
/// suffixes in this order. P6-236: shared with `board_refusal_hint`.
const BOARD_OPTIONS: &[&str] = &[FLR_PROBA, TABLOU, TABLOU_VITEZA, VITEZA_1800, GAP_PROBE, LIPIT, SIMPLU, LN_NOU, LN_VECHI, LIPITA_LN, SFERTURI, LN_32, K651_OPT, ARGMAX_PLACA, ARGMAX_TOP, DIETA2, LOT, TOKEN32, TOKEN32_V2, TOKEN32_V2C, TOKEN32_V3, P8, P8_S8, BARIERA, BARIERA_LARGA, COLSUM, PAS_AUR, MM_TC, MM_TC128, MM_TC_PF, MM_TC_V4, MM_TC_V5, MM_TC_V6, MM_TC_V7, MM_TC_V8, MM_TC_V8R, MM_TC_V9, MM_TC128_V4, MM_TC_DIAG, MM_TC_64K, MM_TC_100K, PROBA_D3H, MM_TC_DXDW, MM_TC_ONLY_64K, MM_TC_ONLY_DW, MM_TC_S8, MM_TC_S8V9, MM_TC_F16, MM_TC_F16_DXDW, Q8_S2, Q8_S2_VITEZA, Q8_S2_INVERS, MM_S8_SPLIT, MM_S8_D3, ATTN_TILE, ATTN_TILE2, ATTN_TILE3, ATTN_TILE4, ATTN_TC, ATTN_TC_V4, ATTN_TC0, ATTN_TC0_V4, ATTN_TC_64K, ATTN_FWD_TC, RAM_VRAM, ADAM_RAM, STATE_RAM, P_ONLY, TRAIN_MINI, TRAIN_MIXED, TRAIN_MIXED_FAST, TRAIN_VRAM, TRAIN_FUSED, TRAIN_513, TRAIN_513_TILES3, TRAIN_513_MM_TILE, TRAIN_513_FUSED_TILE, TRAIN_513_COLSUM, TRAIN_513_MIXED, TRAIN_513_MIXED_FAST, TRAIN_513_VIA_RAM, TRAIN_513_SLOTS, TRAIN_513_ATTN_TC16, TRAIN_513_ATTN_V4, TRAIN_513_ATTN_DS, TRAIN_513_MM_V5, TRAIN_513_MM_V6, TRAIN_513_MM_V7, TRAIN_513_MM_V8, TRAIN_513_MM_V8_LONG_K, TRAIN_513_ATTN_FWD_TC, TRAIN_513_FUSED_BACK, TRAIN_513_FUSED_GELU_FAST, TRAIN_513_MM_V8R, TRAIN_513_FUSED_GELU_FWD, TRAIN_513_FUSED_RES_FWD, TRAIN_513_TAIL_PF, TRAIN_513_MM_V9, TRAIN_513_STEP_100K, TRAIN_513_TIER, TRAIN_513_TIER_NARROW, TRAIN_513_DW_V9, TRAIN_513_DW_WIDE, TRAIN_513_DW_FILLED, TRAIN_513_NT_FILLED, TRAIN_513_V10, TRAIN_513_V10_NO_CAP, TRAIN_513_V10_CAP, TRAIN_513_V10_CAP_DW, TRAIN_513_V10_CAP_X16, TRAIN_513_V10_CAP_O16, TRAIN_513_V10_CAP_R, TRAIN_513_V10_CAP_R3, TRAIN_513_V10_OPT, TRAIN_513_V10_OPT2, TRAIN_513_V10_NO_OPT2, TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP, TRAIN_513_Q8_PMAX, TRAIN_513_Q8_PMAX2, TRAIN_513_Q8_NO_PMAX, TRAIN_513_Q8_WSU, TRAIN_513_Q8_WSF, TRAIN_513_Q8_PF, TRAIN_513_Q8_RW, TRAIN_513_ATTN_V5, TRAIN_513_ATTN_V6, TRAIN_513_ATTN_NO_V5, TRAIN_513_ATTN_F1, TRAIN_513_ATTN_H16, TRAIN_513_ATTN_FA, TRAIN_513_Q8_ACCUM2, TRAIN_513_MM_CHOICE, TRAIN_513_SM_STEP, TRAIN_513_MM_MODEL, TRAIN_513_RACE, TRAIN_513_PROBE_64K8, TRAIN_513_OCCUPANCY, TRAIN_RAM, DATE_REALE, VITEZA_513];

/// P6-412 (C191-3, SG-3): `--baza` = one word for the base chain of today's witness row (os-630 / os-631, 31 options,
/// `--tablou-viteza` … `--pas-q8`). Only as the first option (after `--i9 cNNN` when there is one); the rest of the row
/// follows it in the usual order. When a new default enters the chain, it changes here, in the same commit.
pub const BASE_WORD: &str = "--baza";
/// P6-412: what [`BASE_WORD`] stands for, in the one order of [`BOARD_OPTIONS`].
const BASE_CHAIN: &[&str] = &[TABLOU_VITEZA, TRAIN_MINI, TRAIN_VRAM, TRAIN_513, TRAIN_513_TILES3, TRAIN_513_MM_TILE, TRAIN_513_COLSUM, TRAIN_513_MIXED, TRAIN_513_MIXED_FAST, TRAIN_513_VIA_RAM, TRAIN_513_SLOTS, TRAIN_513_ATTN_TC16, TRAIN_513_ATTN_V4, TRAIN_513_ATTN_DS, TRAIN_513_MM_V5, TRAIN_513_MM_V6, TRAIN_513_MM_V7, TRAIN_513_MM_V8, TRAIN_513_MM_V8_LONG_K, TRAIN_513_ATTN_FWD_TC, TRAIN_513_FUSED_BACK, TRAIN_513_FUSED_GELU_FAST, TRAIN_513_MM_V8R, TRAIN_513_FUSED_GELU_FWD, TRAIN_513_FUSED_RES_FWD, TRAIN_513_TAIL_PF, TRAIN_513_MM_V9, TRAIN_513_STEP_100K, TRAIN_513_TIER, TRAIN_513_NT_FILLED, TRAIN_513_Q8];

/// P6-96: `test-placa [--i9 …]` of the automatic list -> the I9.
pub fn board_command(command: &str) -> Option<Result<String, &'static str>> {
    let parsed = board_command_form(command)?;
    // P6-253: Adrian's "da" of 27 Nov 14:35 holds the 1 800 s request only for the long multiplication trial, so
    // `--viteza-1800` is taken only in a row that also runs `--mm-tc-dxdw`.
    if let Ok(out) = &parsed {
        if out.split(' ').any(|w| w == VITEZA_1800.trim()) && !out.split(' ').any(|w| w == MM_TC_DXDW.trim()) {
            return Some(Err(VITEZA_1800_SCOPE));
        }
    }
    Some(parsed)
}

/// P6-253: why a row with `--viteza-1800` but without `--mm-tc-dxdw` is refused.
pub const VITEZA_1800_SCOPE: &str = "`--viteza-1800` doar intr-un rand cu `--mm-tc-dxdw` (decizia lui Adrian din 27 nov 14:35: 1 800 s doar pentru proba lunga a inmultirilor)";

/// The one order of the options (every rule except the scope of `--viteza-1800`, see [`board_command`]).
fn board_command_form(command: &str) -> Option<Result<String, &'static str>> {
    const FORM: &str = "forma corecta: `test-placa` sau `test-placa --i9 c135` (c125, c133, c135, os302), optional `--baza` primul (= lantul de baza al martorului, `--tablou-viteza` ... `--pas-q8`, apoi restul randului in aceeasi ordine), plus optional `--flr-proba`, `--tablou` sau `--tablou-viteza`, `--viteza-1800`, `--proba-gol-lansari`, `--lipit`, `--simplu`, `--ln-nou`, `--ln-vechi`, `--lipita-ln`, `--sferturi` sau `--ln-32`, apoi `--k651`, apoi `--argmax-placa` sau `--argmax-fara-copie`, apoi `--dieta2`, apoi `--lot`, apoi `--token32` (urmat optional de `--token32-v2`, iar dupa el optional `--token32-v2c` sau `--token32-v3`), apoi `--p8` (urmat optional de `--p8-s8`), apoi `--bariera`, apoi `--bariera-larga`, apoi `--colsum`, apoi `--pas-aur`, apoi `--mm-tc` (urmat optional de `--mm-tc128`), apoi `--atentie-placi`, apoi `--atentie2`, apoi `--atentie3`, apoi `--atentie4`, apoi `--atentie-tc`, apoi `--atentie-tc16-v4`, apoi `--atentie-tc0`, apoi `--atentie-tc0-v4`, apoi `--atentie-tc-64k`, apoi `--atentie-fwd-tc`, apoi `--ram-vram`, apoi `--adam-ram`, apoi `--stare-ram` sau `--p-comun`, apoi `--antrenare-mini` la sfarsit, optional urmat de `--mixt` sau `--vram` (iar dupa `--vram` optional `--pas-lipit`, `--antrenare-513` sau `--lot-ram`; dupa `--antrenare-513` optional `--placi3`, dupa el optional `--mm-placi`, dupa el optional `--lipit-placi` (ultimul) sau `--colsum-impartit`, la sfarsit optional `--mixt-513` (ultimul), `--mm-alegere` (ultimul, urmat optional de `--treapta-pas`) sau `--cursa-mm` dupa `--mm-placi` sau `--colsum-impartit`, `--cursa-mm` urmat optional de `--proba-64k8` sau `--ocupare`) (in aceasta ordine; `--mixt` sau `--vram` doar imediat dupa `--antrenare-mini`, nu amandoua; `--pas-lipit`, `--antrenare-513` sau `--lot-ram` doar imediat dupa `--vram`; `--adam-ram` doar imediat dupa `--ram-vram`; `--stare-ram` sau `--p-comun` (nu amandoua) doar imediat dupa `--ram-vram` sau `--adam-ram`; `--atentie2` doar dupa `--atentie-placi`, `--atentie3` doar dupa `--atentie2`, `--atentie4` doar dupa `--atentie3`, `--atentie-tc` doar dupa `--atentie3` sau `--atentie4`, `--atentie-tc16-v4` doar imediat dupa `--atentie-tc`, `--atentie-tc0` doar imediat dupa `--atentie-tc` sau `--atentie-tc16-v4`, `--atentie-tc0-v4` doar imediat dupa `--atentie-tc0`, `--atentie-tc-64k` doar imediat dupa `--atentie-tc`, `--atentie-tc16-v4`, `--atentie-tc0` sau `--atentie-tc0-v4`, `--atentie-fwd-tc` doar intr-un rand cu `--atentie3`; `--atentie-v4` doar imediat dupa `--atentie-tc16`, ultimul; `--atentie-ds` doar imediat dupa `--atentie-tc16` sau `--atentie-v4`, ultimul; `--pas-v5` doar imediat dupa `--atentie-tc16`, `--atentie-v4` sau `--atentie-ds`, ultimul; `--pas-v6` doar imediat dupa `--pas-v5`, ultimul; `--pas-v7` doar imediat dupa `--pas-v6`, ultimul; `--pas-v8` doar imediat dupa `--pas-v7`, ultimul; `--pas-v8-garda` doar imediat dupa `--pas-v8`, ultimul; `--pas-atentie-fwd-tc` doar imediat dupa `--pas-v8` sau `--pas-v8-garda`, ultimul; `--pas-rezidual-lipit` doar imediat dupa `--pas-v8`, `--pas-v8-garda` sau `--pas-atentie-fwd-tc`, ultimul; `--pas-gelu-lipit` doar imediat dupa `--pas-rezidual-lipit`, ultimul; `--pas-v8r` doar imediat dupa `--pas-v8`, `--pas-v8-garda`, `--pas-atentie-fwd-tc`, `--pas-rezidual-lipit` sau `--pas-gelu-lipit`, ultimul; `--pas-gelu-inainte-lipit` doar imediat dupa `--pas-gelu-lipit` sau dupa `--pas-gelu-lipit --pas-v8r`, ultimul; `--pas-rezidual-inainte-lipit` doar imediat dupa `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` sau `--pas-gelu-lipit --pas-v8r`, ultimul; `--pas-coada-pf` doar imediat dupa `--pas-rezidual-inainte-lipit`, `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` sau `--pas-gelu-lipit --pas-v8r`, ultimul; `--pas-v9` doar imediat dupa `--pas-rezidual-inainte-lipit` sau dupa `--pas-rezidual-inainte-lipit --pas-coada-pf`, ultimul; `--pas-100k` doar imediat dupa `--pas-rezidual-inainte-lipit`, `--pas-coada-pf` sau `--pas-v9` (peste `--pas-rezidual-inainte-lipit`), ultimul; `--pas-treapta` sau `--pas-treapta-ingust` (unul singur) doar imediat dupa `--pas-v9 --pas-100k`, ultimul; `--mm-tc-diag` doar intr-un rand cu `--mm-tc` si cu `--mm-tc-64k` imediat dupa el; `--mm-tc-100k` doar imediat dupa `--mm-tc-64k` si doar cu `--mm-tc-v9` sau `--mm-tc-diag`; `--proba-d3h` doar imediat dupa `--mm-tc-64k` sau `--mm-tc-100k`, intr-un rand cu `--mm-tc-diag`; `--mm-tc-dxdw` doar imediat dupa `--mm-tc-64k` sau `--mm-tc-100k`; `--mm-tc-doar-64k` doar imediat dupa `--mm-tc-64k`, `--mm-tc-100k` sau `--mm-tc-dxdw`; `--mm-tc-doar-dw` doar imediat dupa `--mm-tc-dxdw` sau `--mm-tc-doar-64k`, intr-un rand cu `--mm-tc-dxdw` si `--mm-tc-v8r`; `--mm-tc-s8` doar intr-un rand cu `--mm-tc`, ultimul din proba mm_tc; `--mm-tc-s8-v9` doar intr-un rand cu `--mm-tc`, dupa `--mm-tc-s8`; `--mm-tc-f16` doar intr-un rand cu `--mm-tc`, dupa `--mm-tc-s8-v9`; `--mm-tc-f16-dxdw` doar intr-un rand cu `--mm-tc`, dupa `--mm-tc-f16`; `--q8-s2` doar intr-un rand cu `--mm-tc`, dupa `--mm-tc-f16-dxdw`; `--q8-s2-viteza` doar imediat dupa `--q8-s2`, intr-un rand cu `--tablou-viteza`; `--q8-s2-invers` doar imediat dupa `--q8-s2` sau `--q8-s2-viteza`; `--mm-s8-desparte` doar intr-un rand cu `--mm-tc`, dupa `--q8-s2*`; `--mm-tc-v6` doar imediat dupa `--mm-tc` sau `--mm-tc-v5`; doar una din `--lipit`, `--simplu`, `--ln-nou`, `--ln-vechi`, `--lipita-ln`, `--sferturi`, `--ln-32`; `--k651` nu merge cu `--lipit` sau `--simplu`; `--argmax-fara-copie` nu merge cu `--lipit`, `--ln-nou`, `--sferturi` sau `--ln-32`; `--lot` doar cu `--argmax-fara-copie` si lista implicita lipita-ln-32, fara alta alegere de lista; `--viteza-513` ultimul, dupa `--date-reale`, doar cu `--tablou-viteza` si `--antrenare-513`; la sfarsit optional `--lot-513 N` (1-16), apoi optional `--pasi-513 N` (10-600000; peste 26000 doar cu `--punct-513 M`), amandoua doar cu `--antrenare-513`; dupa `--pasi-513 N` optional `--norme-grupuri`, ultimul cuvant, sau `--punct-513 M` (10-N), ultimele doua cuvinte; la sfarsit optional `--rata-kronos` (dupa `--pasi-513 N` sau `--punct-513 M`, nu cu `--norme-grupuri`), apoi optional `--start-pachet` (dupa `--pasi-513 N`, `--punct-513 M` sau `--rata-kronos`, nu cu `--norme-grupuri`), apoi optional `--adunare-loturi`, `--adunare-loturi-4` sau `--adunare-loturi-8` (ultimul doar cu `--zone-comune` la capat; dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos` sau `--start-pachet`, doar intr-un rand cu `--pas-q8-adunare-2`, nu cu `--norme-grupuri`), apoi optional `--ferestre-pachet` (ultimul cuvant, dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos`, `--start-pachet` sau `--adunare-loturi`, nu cu `--norme-grupuri` sau `--date-reale`), apoi optional `--faza-bucati` (imediat dupa `--ferestre-pachet`, doar cu `--punct-513 M --rata-kronos --start-pachet`; pe placa cere \"da\" separat), apoi optional `--ecran-ab` (ultimul cuvant al unei rulari lungi, dupa `--pasi-513 N` si cuvintele de dupa el), sau `--pierderi-ferestre` (ultimul cuvant, imediat dupa `--ferestre-pachet` sau `--faza-bucati`, nu cu `--ecran-ab`), apoi optional `--zone-comune` (dupa toate cuvintele de mai sus, doar intr-o rulare lunga cu `--pas-q8-adunare-2`), urmat optional de `--greutati-o-data`, apoi optional `--mareste-16` sau `--mareste-24` (ultimul cuvant, imediat dupa `--zone-comune` sau `--greutati-o-data`, doar cu `--start-pachet`; `--mareste-24` doar intr-o proba, `--pasi-513 N` cu N cel mult 26000; dupa el doar `--fara-zone-moarte`, `--p-impaturit`, `--garda-scara` [`--garda-creste N`, N 100 ... 2000], `--nefinit-unde` [`--din-deoparte N`, pasul copiei puse deoparte], `--rata-pe-pas`))";
    let words: Vec<&str> = command.split_whitespace().collect();
    let Some(("test-placa", rest)) = words.split_first().map(|(a, b)| (*a, b)) else { return None };
    let (i9, flags) = match rest {
        ["--i9", x, flags @ ..] if i9_ok(x) => (*x, flags),
        ["--i9", ..] => return Some(Err(FORM)),
        flags => (I9_DEFAULT, flags),
    };
    // P6-101 (C-152 point 1): `--flr-proba` = the usual test, then the chain a second time in the same power-on.
    // P6-105 (C-152 point 5): `--tablou` = the board's dashboard at the end of the test's chain.
    // P6-142 (C-157 point 5): `--tablou-viteza` = in its place, the dashboard before the max-speed request, kept on.
    // P6-110 (C-155 point 1): `--lipit` = #513 a second time with P3's glued list, compared bit for bit with the plain one.
    // P6-112: `--simplu` = #513 with the plain list alone (as in os-324); without either, the glued list alone.
    // P6-114 (C-155 point 2): `--ln-nou` = the glued list with the old LayerNorm, then with the new one, compared.
    // P6-120 (center's proposal 21 Nov 19:25): without any of them, the new LayerNorm alone (`FusedLn`); `--ln-vechi` =
    // the glued list with the old LayerNorm alone (as in os-329 … os-335).
    // P6-124 (C-155 point 4): `--sferturi` = the glued list, then the glued list on quarters (`Fused32`), compared.
    // P6-122 (C-158 point 3): `--k651` = Kronos #651 instead of #513, with the glued lists only (the plain one does not
    // fit #651's pushbuffer area and records' stride: 388 launches).
    // P6-123 (C-155 point 3): `--argmax-placa` = the argmax program after the copy of the logits, checked (the trial).
    // P6-126 (C-155 point 4): `--argmax-fara-copie` = in its place, the argmax program alone (the token chosen on the
    // board, checked after it); not with the two-run lists (they need the logits). P6-138 (cyber-gpu note C-157_P2j):
    // with `--dieta2` too (only its parts A+B run then: two records, the planned wait).
    // P6-119 (C-157 point 3): `--dieta2` = the driver's second diet for #513 (nothing new for the board).
    // P6-145 (C-157 point 7): `--lot` = after the texts, the same generation in batches (the token stays on the board,
    // `embed_dev`); only with `--argmax-fara-copie` and the default list (`lipita-ln-32`, no list choice).
    // P6-117 (C-161 point 2): `--p8` = after #513's texts, P8 (the first tensor-core computation).
    // P6-134 (C-161 point 4): `--colsum` = after everything, the first backward program of the training.
    // P6-136 (C-161 point 4): `--pas-aur` = after everything (after `--colsum`), the small golden step on the board.
    // P6-137 (C-161 point 4): `--mm-tc` = after everything (after `--pas-aur`), the `mm_tc` probe (training matmul).
    // P6-141 (C-161 point 4): `--atentie-placi` = after everything (after `--mm-tc`), the tiled training attention probe.
    // P6-149 (cyber-gpu note C-157_P2m): `--atentie2` = right after `--atentie-placi`, the new programs beside the old.
    // P6-160 (cyber-gpu note C-157_P2n): `--atentie3` = right after `--atentie2`, the third generation after the second.
    // P6-168 (cyber-gpu note C-157_P2q): `--atentie4` = right after `--atentie3`, the fourth generation after the third.
    // P6-227 (cyber-gpu note C-157_P2zm): `--atentie-tc` = right after `--atentie3` or `--atentie4`, dQ / dK / dV on the
    // tensor cores (`attn_back_tile_tc`, `attn_back_tile_tc16`) after the newest chain.
    // P6-161 (C-157, cyber-gpu `9359f21`): `--ram-vram` = after everything, the RAM ↔ VRAM probe with the copy engine.
    // P6-163 (C-157, cyber-gpu `ab9b537`): `--adam-ram` = right after `--ram-vram`, the golden step with m, v in RAM.
    // P6-164 (C-161, center's note 23 Nov 18:16): `--antrenare-mini` = last, the whole step of `antrenare mini` on the board.
    // P6-167 (center's note 23 Nov 23:36): `--mixt` = right after `--antrenare-mini`, the same step with every matmul on `mm_tc`.
    // Each at most once, in this order (the I9 text carries them as suffixes, read back in the same order).
    // P6-208 (centre note 25 Nov 14:40, point 2): `--lot-513 N` (1..=16) = the last two words, #513's batch of N
    // sequences of 512 per step (default 2); only with `--antrenare-513` in the list. Carried as a suffix with its number.
    // P6-409 (C-191 nr. 2, SG-1 b): `--pasi-513 N` (10..=2000) = the very last two words (after `--lot-513 N`), #513's
    // number of steps (default 10); only with `--antrenare-513` in the list. Carried as a suffix with its number.
    // P6-410 (C191-2b, SG-1 a, note Cyber-GPU C-192_F7_pachet): `--norme-grupuri` = the very last word (after
    // `--pasi-513 N`): the gradient's norm on each of #513's 75 groups at steps 1-10, read by the processor.
    // P6-412 (C191-3): `--baza` first = the base chain, spelled out before any other rule (the I9 text, and so the
    // chain, the report, everything after, is byte for byte that of the long row).
    let expanded = expand_base(flags);
    let flags: &[&str] = &expanded;
    // P6-426 (C191-7 step 3): `--punct-513 M` = the very last two words (after `--pasi-513 N`; not with
    // `--norme-grupuri`): #513's checkpoint every M steps (10..=N) on the own disk, and the run of the same row continues
    // from an unfinished one. Above `TRAIN_513_STEPS_NO_CKPT_MAX` steps the row needs it (a power cut would lose hours).
    // P6-435 (C-197, centre note 11 Dec 08:20): `--rata-kronos` = the very last word (after `--pasi-513 N` or
    // `--punct-513 M`): the long run's learning rate after the clock of the Kronos recipe on the own disk.
    // P6-435 b (C-197, centre note 11 Dec 10:55 (B)): `--start-pachet` = the very last word (after `--pasi-513 N`,
    // `--punct-513 M` or `--rata-kronos`): the long run starts from the Kronos package's `start_f32.kgr`.
    // P6-435 d (C-197, centre note 11 Dec 10:55 (B)): `--adunare-loturi` = the very last word (after `--pasi-513 N`,
    // `--punct-513 M`, `--rata-kronos` or `--start-pachet`): the accumulation's two micro-batches are two different batches.
    // P6-435 c (C-197; Kronos 11 Dec 17:15): `--ferestre-pachet` = the very last word (after `--pasi-513 N`, `--punct-513 M`,
    // `--rata-kronos`, `--start-pachet` or `--adunare-loturi`), not with `--date-reale`: the package's window list.
    // P6-458 (PLAN-OS 2.4, C-198; PREDARE Cyber-GPU 5f467b9): `--ecran-ab` = the very last word of a long run (after
    // `--pasi-513 N` and every word that may follow it): the steps in 8 blocks A (no load) / B (the screen's load:
    // the whole screen 10 times a second, through the remote screen's encoder, nothing sent), one row per block.
    // P6-587 (C-210): `--pierderi-ferestre` = the very last word, right after `--ferestre-pachet` or `--faza-bucati`; not
    // with `--ecran-ab`: the loss of every window of the long run, written on the own disk for Kronos's map (E-1).
    // P6-600 (C-210, PREDAREA Cyber-GPU 05cd07d + C-205 zones): `--zone-comune` = the very last word of all (after every
    // word above), optionally followed by `--greutati-o-data`: the accumulation's micro-batches on one set of chain zones
    // (`Accum::micro_mixed_shared`, the copy `acc = g` after micro-batch 0) and, with the second word, the weight copies
    // only at micro-batch 0 (`grad_accum::weights_once`). Both off by default; only in a row with `--pas-q8-adunare-2`.
    // P6-601 (C-210, PREDAREA Cyber-GPU 6fd4dce): `--mareste-16` = the very last word, right after `--zone-comune` or
    // `--greutati-o-data`, only with `--start-pachet`: the package's 12 x 768 grown to 16 layers before the arena.
    // C-210 (centre notes 24 Dec 15:49 / 16:27, PREDAREA Cyber-GPU bed4c46): `--nefinit-unde` = the very last word of all,
    // only on a long run (`--pasi-513 N`): at a step whose gradient norm is not a number, before the stop, `g` (and `acc`)
    // are read back and `nefinit::locate` names the first tensor with a NaN / infinity; the run writes no checkpoint and
    // sends no step ahead. Off by default; nothing new for the board (memory reads only).
    // C-210 (centre note 24 Dec 18:01, PREDAREA Cyber-GPU 1951888): `--scara-513 <S>` = the very last two words, right
    // after `--nefinit-unde` (so it inherits "nothing written, nothing sent ahead"): the probe at another loss scale S,
    // a power of two between 1 024 and 16 384 (`nefinit::probe_scale`). Off by default.
    // P6-612 (C-210, centre notes 24 Dec 22:05 (a) / 22:39 (1)): `--rata-pe-pas` = the very last word of all, once, only
    // in a row with `--rata-kronos` and without `--punct-513` / `--nefinit-unde`: the recipe's rate taken at a clock that
    // counts steps (step k at (k - 1) x 0,275 s), not the wall clock, so two probes (M / Z / O) get the same rates, bit
    // for bit. Off by default; a probe word only (no checkpoint, nothing new for the board).
    // P6-657 (C-210 note 28 Dec 14:58 (1), PF-4): `--trecere-proba S` = the very last two words of all, once, only on a
    // probe of the `--faza-bucati` row: the patch phase ends at S seconds of the recipe's clock instead of the recipe's
    // ~7 296 s, so the change to tokens is seen inside a probe (`punct-proba.ck` only). Off by default.
    // P6-663 (C-216 E, PREDAREA Cyber-GPU 540, nota V5 `nota-OS_C-210_V5_fara_acc.md`): `--adunare-fara-acc` = the very last
    // word of all, once, only in a long row with the accumulation over several batches (`--adunare-loturi-N`) on the shared
    // zones (`--zone-comune`), without `--faza-bucati` and `--nefinit-unde`: `g` itself holds the sum (variant A), only the
    // token table's `tab` beside it, `acc` is not mapped. Off by default; one new program for the board (`colsum_tab_add`).
    let (flags, no_acc) = match flags {
        [rest @ .., "--adunare-fara-acc"] => (rest, true),
        f => (f, false),
    };
    // P6-670 (C-216 E b, PREDAREA Cyber-GPU R-4 pasii 2 + 3): `--act-comun` and / or `--ln-comun` (in this order) = the
    // last words, right before `--adunare-fara-acc` (or the very last of all), each once, only in a long row on the shared
    // zones (`--zone-comune`) without `--faza-bucati`: one `act` zone (`Plan::with_act_recompute`) and / or one `h1` / `h2`
    // pair (`Plan::with_ln_recompute`) for all layers, rebuilt on the way back by `gelu_tr` / `ln_fwd` (programs the board
    // knows). Off by default; nothing new for the board but launches of known programs.
    let (flags, ln_shared) = match flags {
        [rest @ .., "--ln-comun"] => (rest, true),
        f => (f, false),
    };
    let (flags, act_shared) = match flags {
        [rest @ .., "--act-comun"] => (rest, true),
        f => (f, false),
    };
    let (flags, patch_end_probe) = match flags {
        [rest @ .., "--trecere-proba", v] => match v.parse::<u32>() {
            Ok(x) if PATCH_END_PROBE_RANGE.contains(&x) && *v == alloc::format!("{}", x) => (rest, Some(x)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, lr_per_step) = match flags {
        [rest @ .., "--rata-pe-pas"] => (rest, true),
        f => (f, false),
    };
    // P6-634 (C-210 note 26 Dec 20:52 (ii), PREDAREA Cyber-GPU 522): `--din-deoparte N` = the very last two words, right
    // after `--nefinit-unde` (so it inherits "nothing written, nothing sent ahead"): the probe resumes from the copy put
    // aside after step N (`antrenare punct-deoparte`, P6-627) instead of `punct.ck`; both only read. Not with `--scara-513`.
    let (flags, from_aside) = match flags {
        [rest @ .., "--din-deoparte", v] if rest.last() == Some(&"--nefinit-unde") => match v.parse::<usize>() {
            Ok(x) if FROM_ASIDE_RANGE.contains(&x) && *v == alloc::format!("{}", x) => (rest, Some(x)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, scale_s) = match flags {
        [rest @ .., "--scara-513", v] if rest.last() == Some(&"--nefinit-unde") => match v.parse::<u32>() {
            Ok(x) if nvidia_ga104::nefinit::probe_scale(x as f32).is_ok() => (rest, Some(x)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, nf_where) = match flags {
        [rest @ .., "--nefinit-unde"] => (rest, true),
        f => (f, false),
    };
    // P6-616 (C-210 notes 07:51 / 10:05, PREDAREA Cyber-GPU a35449e; GR-1 ... GR-8 + e25-revizie-motor GG-1 ... GG-5):
    // `--garda-scara` right before `--nefinit-unde` / `--rata-pe-pas` (or last), only on a long run with the accumulation
    // (`--pas-q8-adunare-2`), never with `--scara-513` (GG-5): the guard P3, a step whose norm is not a number is redone
    // at S / 2 (the word 1/(S*n) rewritten and read back, the lists at the step's S). Off by default.
    // P6-633 (C-210, PREDAREA Cyber-GPU 521, `nota-OS_C-210_garda_urcarea.md`, GU-1 ... GU-3): `--garda-creste N` = the two
    // words right after `--garda-scara`: S doubles back after N good steps (100 ... 2 000) instead of `GROW_AFTER` 2 000.
    // Off by default (without it 2 000, as today); nothing new for the board (a comparison on the processor).
    let (flags, guard_grow) = match flags {
        [rest @ .., "--garda-creste", v] if rest.last() == Some(&"--garda-scara") => match v.parse::<u32>() {
            Ok(x) if GUARD_GROW_RANGE.contains(&x) && *v == alloc::format!("{}", x) => (rest, Some(x)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, scale_guard) = match flags {
        [rest @ .., "--garda-scara"] => (rest, true),
        f => (f, false),
    };
    // P6-613 (C-210 R-3, the sure part; PREDAREA Cyber-GPU d52979c): `--fara-zone-moarte` right after `--zone-comune` or
    // `--zone-comune --greutati-o-data` (before `--nefinit-unde` / `--rata-pe-pas`, never with `--mareste-16`):
    // `dlogits` + `dwide` out of the arena (228 MiB at lot 6), the guard window without pages, the final list checked
    // before step 1 (`dead_zones::check`). Off by default; nothing new for the board (only addresses).
    // P6-622 (C-210 R-8, PREDAREA Cyber-GPU b6f38fa): `--p-impaturit` right after `--zone-comune`, `--greutati-o-data` or
    // `--fara-zone-moarte` (before `--garda-scara` / `--nefinit-unde` / `--rata-pe-pas`, never with `--mareste-16`): every
    // layer's P zone folded (-378 MiB at lot 6) and the three folded attention programs in every final list. Off by
    // default; new for the board: 3 programs.
    let (flags, p_fold) = match flags {
        [rest @ .., "--p-impaturit"] => (rest, true),
        f => (f, false),
    };
    // P6-632 (I16): over the grown model too: `... --zone-comune [--greutati-o-data] --mareste-16 [--fara-zone-moarte] --p-impaturit`.
    if p_fold && !matches!(flags.last(), Some(&"--zone-comune") | Some(&"--greutati-o-data") | Some(&"--fara-zone-moarte") | Some(&"--mareste-16") | Some(&"--mareste-24")) {
        return Some(Err(FORM));
    }
    let (flags, dead_out) = match flags {
        [rest @ .., "--fara-zone-moarte"] => (rest, true),
        f => (f, false),
    };
    if dead_out && !matches!(flags.last(), Some(&"--zone-comune") | Some(&"--greutati-o-data") | Some(&"--mareste-16") | Some(&"--mareste-24")) {
        return Some(Err(FORM));
    }
    // C-216 (e25-drum24): `--mareste-24` in the place of `--mareste-16` (never both): the same growth to 24 layers, only
    // on a probe (`--pasi-513 N`, N at most `TRAIN_513_STEPS_NO_CKPT_MAX`; checked below, where the I9 text is written).
    let (flags, grow16, grow24) = match flags {
        [rest @ .., "--mareste-16"] => (rest, true, false),
        [rest @ .., "--mareste-24"] => (rest, false, true),
        f => (f, false, false),
    };
    if (grow16 || grow24) && !matches!(flags.last(), Some(&"--zone-comune") | Some(&"--greutati-o-data")) {
        return Some(Err(FORM));
    }
    let (flags, weights_once) = match flags {
        [rest @ .., "--greutati-o-data"] => (rest, true),
        f => (f, false),
    };
    let (flags, shared_zones) = match flags {
        [rest @ .., "--zone-comune"] => (rest, true),
        f => (f, false),
    };
    if weights_once && !shared_zones {
        return Some(Err(FORM));
    }
    let (flags, window_losses) = match flags {
        [rest @ .., "--pierderi-ferestre"] => (rest, true),
        f => (f, false),
    };
    let (flags, screen_ab) = match flags {
        [rest @ .., "--ecran-ab"] => (rest, true),
        f => (f, false),
    };
    // P6-519 step 5: `--faza-bucati` = the very last word, right after `--ferestre-pachet`; not with `--ecran-ab`.
    let (flags, patch_phase) = match flags {
        [rest @ .., "--faza-bucati"] => (rest, true),
        f => (f, false),
    };
    let (flags, pkg_windows) = match flags {
        [rest @ .., "--ferestre-pachet"] => (rest, true),
        f => (f, false),
    };
    // P6-447 (PLAN-OS 1.4): `--adunare-loturi-4` in the same place = four different batches per step (lot 6 x 4).
    // P6-602 (C-210, bratul B / DP (a)): `--adunare-loturi-8` in the same place = eight different batches per step (lot 3 x 8),
    // only in a row that ends with `--zone-comune` (without the shared zones it would need 7 copies of the chain's zones).
    let (flags, micro_distinct, micro4, micro8) = match flags {
        [rest @ .., "--adunare-loturi"] => (rest, true, false, false),
        [rest @ .., "--adunare-loturi-4"] => (rest, true, true, false),
        [rest @ .., "--adunare-loturi-8"] => (rest, true, false, true),
        f => (f, false, false, false),
    };
    let (flags, start_pkg) = match flags {
        [rest @ .., "--start-pachet"] => (rest, true),
        f => (f, false),
    };
    let (flags, lr_kronos) = match flags {
        [rest @ .., "--rata-kronos"] => (rest, true),
        f => (f, false),
    };
    let (flags, ckpt_513) = match flags {
        [rest @ .., "--punct-513", n] => match n.parse::<usize>() {
            Ok(n) if n >= TRAIN_513_CKPT_MIN => (rest, Some(n)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, group_norms) = match flags {
        [rest @ .., "--norme-grupuri"] => (rest, true),
        f => (f, false),
    };
    let (flags, steps_513) = match flags {
        [rest @ .., "--pasi-513", n] => match n.parse::<usize>() {
            Ok(n) if (TRAIN_513_STEPS_MIN..=TRAIN_513_STEPS_MAX).contains(&n) => (rest, Some(n)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let (flags, batch_513) = match flags {
        [rest @ .., "--lot-513", n] => match n.parse::<usize>() {
            Ok(n) if (1..=TRAIN_513_BATCH_MAX).contains(&n) => (rest, Some(n)),
            _ => return Some(Err(FORM)),
        },
        f => (f, None),
    };
    let mut out = String::from(i9);
    let mut next = 0;
    // P6-128: `--ln-32` = `lipita-ln`, then `lipita-ln-32` (every product on quarters), compared; one more list choice.
    // P6-135 (note C-157_P2i, point 1): `--lipita-ln` = the default until now (`lipita-ln` alone); without any list
    // choice the cycle now runs `lipita-ln-32` alone. The checks below go by name, not by position.
    let all = BOARD_OPTIONS;
    let pos = |x: &str| all.iter().position(|y| *y == x).unwrap_or(0);
    let lists = pos(LIPIT)..=pos(LN_32);
    // The two-run lists: the argmax without the copy reads no logits, they need both runs' logits.
    let two_runs = [LIPIT, LN_NOU, SFERTURI, LN_32];
    let flags = expand_defaults(flags);
    for f in &flags {
        let Some(at) = all.iter().position(|x| x.trim() == *f) else { return Some(Err(FORM)) };
        if at < next {
            return Some(Err(FORM));
        }
        if all[at] == K651_OPT && (out.ends_with(LIPIT) || out.ends_with(SIMPLU)) {
            return Some(Err(FORM));
        }
        if all[at] == ARGMAX_TOP && two_runs.iter().any(|x| out.split(' ').any(|w| w == x.trim())) {
            return Some(Err(FORM));
        }
        // P6-145: the batch needs the token chosen on the board and the default list (`lipita-ln-32` alone).
        if all[at] == LOT && (!out.split(' ').any(|w| w == ARGMAX_TOP.trim()) || all[lists.clone()].iter().any(|x| out.split(' ').any(|w| w == x.trim()))) {
            return Some(Err(FORM));
        }
        // P6-243: `token32_v2` only right after `token32` (it runs after it, on the same warmed board).
        if all[at] == TOKEN32_V2 && !out.ends_with(TOKEN32) {
            return Some(Err(FORM));
        }
        // P6-255: `token32_v2c` only right after `token32_v2` (it runs after a v2 that passed).
        if all[at] == TOKEN32_V2C && !out.ends_with(TOKEN32_V2) {
            return Some(Err(FORM));
        }
        // P6-257: `token32_v3` only right after `token32_v2` (it runs after a v2 that passed; not with `token32_v2c`).
        if all[at] == TOKEN32_V3 && !out.ends_with(TOKEN32_V2) {
            return Some(Err(FORM));
        }
        // P6-200: `mma16_s8` only right after P8 (the same path, the same page).
        if all[at] == P8_S8 && !out.ends_with(P8) {
            return Some(Err(FORM));
        }
        // P6-197: `mm_tc128` only beside `mm_tc`, in its probe.
        if all[at] == MM_TC128 && !out.ends_with(MM_TC) {
            return Some(Err(FORM));
        }
        // P6-207: `mm_tc_pf` only right after `mm_tc` (not with `mm_tc128`: one companion per probe).
        if all[at] == MM_TC_PF && !out.ends_with(MM_TC) {
            return Some(Err(FORM));
        }
        // P6-210: `mm_tc_v4` only right after `mm_tc` or `mm_tc_pf` (not with `mm_tc128`).
        if all[at] == MM_TC_V4 && !(out.ends_with(MM_TC) || out.ends_with(MM_TC_PF)) {
            return Some(Err(FORM));
        }
        // P6-242: `mm_tc_v5` only right after `mm_tc_v4` (the note compares it with v4, set by set).
        if all[at] == MM_TC_V5 && !out.ends_with(MM_TC_V4) {
            return Some(Err(FORM));
        }
        // P6-246: `mm_tc_v6` only right after `mm_tc_v5` (the note compares it with v5, set by set).
        // P6-251 (P2zzm): or right after `mm_tc` (the row `--mm-tc --mm-tc-v6 --mm-tc-v7`; each companion is compared
        // with `mm_tc` on its own, v5 is not needed for v6 to run).
        if all[at] == MM_TC_V6 && !(out.ends_with(MM_TC_V5) || out.ends_with(MM_TC)) {
            return Some(Err(FORM));
        }
        // P6-248: `mm_tc_v7` only right after `mm_tc_v6` (the note compares it with v6, set by set).
        if all[at] == MM_TC_V7 && !out.ends_with(MM_TC_V6) {
            return Some(Err(FORM));
        }
        // P6-258 (C-168 p.3, P3a): `mm_tc_v8` + `mm_tc_v8n` only right after `mm_tc_v7` (the note compares them with v7).
        if all[at] == MM_TC_V8 && !out.ends_with(MM_TC_V7) {
            return Some(Err(FORM));
        }
        // P6-263 (C-168 p.3 follow-up, P3d): `mm_tc_v8r` only right after `mm_tc_v8` (the note compares it with v8 / v8n in
        // the same cycle).
        if all[at] == MM_TC_V8R && !out.ends_with(MM_TC_V8) {
            return Some(Err(FORM));
        }
        // P6-274 (C-168 p.3, P3h): `mm_tc_v9` only right after `mm_tc_v8r` (the note compares it with v8n / v8r in the same
        // cycle).
        if all[at] == MM_TC_V9 && !out.ends_with(MM_TC_V8R) {
            return Some(Err(FORM));
        }
        // P6-212: `mm_tc128_v4` only right after `mm_tc`, `mm_tc_pf`, `mm_tc_v4` or `mm_tc_v5` (not with `mm_tc128`).
        if all[at] == MM_TC128_V4 && !(out.ends_with(MM_TC) || out.ends_with(MM_TC_PF) || out.ends_with(MM_TC_V4) || out.ends_with(MM_TC_V5) || out.ends_with(MM_TC_V6) || out.ends_with(MM_TC_V7) || out.ends_with(MM_TC_V8) || out.ends_with(MM_TC_V8R) || out.ends_with(MM_TC_V9)) {
            return Some(Err(FORM));
        }
        // P6-279 (C-168 p.3, P3l): the diagnostic programs only in a row with `mm_tc` (the reference on the tiled operands);
        // `--mm-tc-64k` must follow right after (checked there and at the end).
        if all[at] == MM_TC_DIAG && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-214: the 64 KiB step only right after `mm_tc` or one of its companions (last of them).
        // P6-279: or right after `--mm-tc-diag`.
        if all[at] == MM_TC_64K && ![MM_TC, MM_TC128, MM_TC_PF, MM_TC_V4, MM_TC_V5, MM_TC_V6, MM_TC_V7, MM_TC_V8, MM_TC_V8R, MM_TC_V9, MM_TC128_V4, MM_TC_DIAG].iter().any(|x| out.ends_with(x)) {
            return Some(Err(FORM));
        }
        // P6-279: nothing between `--mm-tc-diag` and `--mm-tc-64k`.
        if out.ends_with(MM_TC_DIAG) && all[at] != MM_TC_64K {
            return Some(Err(FORM));
        }
        // P6-277 (C-168 p.3, P3j): the 100 KiB step only right after `--mm-tc-64k` and only with `--mm-tc-v9` (the note
        // compares v8n / v8r / v9 at both steps in the same cycle).
        // P6-279: or with `--mm-tc-diag` (the note P3l runs the three at both steps).
        if all[at] == MM_TC_100K && !(out.ends_with(MM_TC_64K) && out.split(' ').any(|w| w == MM_TC_V9.trim() || w == MM_TC_DIAG.trim())) {
            return Some(Err(FORM));
        }
        // P6-347 (C-180 step 1): `--proba-d3h` only right after `--mm-tc-64k` or `--mm-tc-100k`, in a row with `--mm-tc-diag`
        // (its baseline `mm_tc_d3_noldg` runs in the diagnostic part, the same run and step).
        if all[at] == PROBA_D3H && !((out.ends_with(MM_TC_64K) || out.ends_with(MM_TC_100K)) && out.split(' ').any(|w| w == MM_TC_DIAG.trim())) {
            return Some(Err(FORM));
        }
        // P6-247: the two backward qkv sets only right after `--mm-tc-64k` (the note wants them at the 64 KiB step).
        // P6-277: or right after `--mm-tc-100k`.
        if all[at] == MM_TC_DXDW && !(out.ends_with(MM_TC_64K) || out.ends_with(MM_TC_100K)) {
            return Some(Err(FORM));
        }
        // P6-270 (C-168 p.3, P3f): the companions only at 64 KiB, right after `--mm-tc-64k` or `--mm-tc-dxdw`.
        // P6-277: or `--mm-tc-100k` (the 100 KiB runs stay; only the plain runs of the companions are dropped).
        if all[at] == MM_TC_ONLY_64K && !(out.ends_with(MM_TC_64K) || out.ends_with(MM_TC_100K) || out.ends_with(MM_TC_DXDW)) {
            return Some(Err(FORM));
        }
        // P6-279 (C-168 p.3, os-521 §3.2): the short dW row, right after `--mm-tc-dxdw` or `--mm-tc-doar-64k`, in a row with
        // `--mm-tc-dxdw` (the dW set) and `--mm-tc-v8r` (v8n / v8r are the martors on dW).
        if all[at] == MM_TC_ONLY_DW && !((out.ends_with(MM_TC_DXDW) || out.ends_with(MM_TC_ONLY_64K)) && out.split(' ').any(|w| w == MM_TC_DXDW.trim()) && out.split(' ').any(|w| w == MM_TC_V8R.trim())) {
            return Some(Err(FORM));
        }
        // P6-284 (C-169 I2): `mm_s8` only in a row with `mm_tc` (it runs right before that probe), last of its options.
        if all[at] == MM_TC_S8 && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-286 (C-169 I3): `mm_s8_v9*` likewise only in a row with `mm_tc`, last of its options (after `--mm-tc-s8`).
        if all[at] == MM_TC_S8V9 && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-290 (C-168 v10 F2): `mm_tc_v10*` likewise only in a row with `mm_tc`, last of its options.
        if all[at] == MM_TC_F16 && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-294 (C-168 v10 F4a): the f16 dX / dW likewise only in a row with `mm_tc`.
        if all[at] == MM_TC_F16_DXDW && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-297 (C-169 S2): the short 8-bit row likewise only in a row with `mm_tc`.
        if all[at] == Q8_S2 && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-298: the request sent again before each large shape only right after `--q8-s2`, with the thermal watch.
        if all[at] == Q8_S2_VITEZA && (!out.ends_with(Q8_S2) || !out.split(' ').any(|w| w == TABLOU_VITEZA.trim())) {
            return Some(Err(FORM));
        }
        // P6-299: the reverse order of the large shapes only right after `--q8-s2` or `--q8-s2-viteza`.
        if all[at] == Q8_S2_INVERS && !out.ends_with(Q8_S2) && !out.ends_with(Q8_S2_VITEZA) {
            return Some(Err(FORM));
        }
        // P6-336 (C-169 §63): the split probe likewise only in a row with `mm_tc`, last of its options.
        if all[at] == MM_S8_SPLIT && !out.split(' ').any(|w| w == MM_TC.trim()) {
            return Some(Err(FORM));
        }
        // P6-340 (C-169 §70): D3 (the persistent program) only right after `--mm-s8-desparte` (beside its D0).
        if all[at] == MM_S8_D3 && !out.ends_with(MM_S8_SPLIT) {
            return Some(Err(FORM));
        }
        // P6-149: the new chain only beside the old one.
        if all[at] == ATTN_TILE2 && !out.ends_with(ATTN_TILE) {
            return Some(Err(FORM));
        }
        // P6-160: the third only right after the second.
        if all[at] == ATTN_TILE3 && !out.ends_with(ATTN_TILE2) {
            return Some(Err(FORM));
        }
        // P6-168: the fourth only right after the third.
        if all[at] == ATTN_TILE4 && !out.ends_with(ATTN_TILE3) {
            return Some(Err(FORM));
        }
        // P6-227: the tensor-core programs only right after the third or the fourth (they replace `attn_back_tile_3`).
        if all[at] == ATTN_TC && !(out.ends_with(ATTN_TILE3) || out.ends_with(ATTN_TILE4)) {
            return Some(Err(FORM));
        }
        // P6-233: v4 / v4pf only right after the tensor-core programs (they are compared with tc16).
        if all[at] == ATTN_TC_V4 && !out.ends_with(ATTN_TC) {
            return Some(Err(FORM));
        }
        // P6-234: dS on the tensor cores only right after the dQ / dK / dV ones (tc or the v4 pair).
        if all[at] == ATTN_TC0 && !(out.ends_with(ATTN_TC) || out.ends_with(ATTN_TC_V4)) {
            return Some(Err(FORM));
        }
        // P6-235: v4 of the dS on the tensor cores only right after `--atentie-tc0`.
        if all[at] == ATTN_TC0_V4 && !out.ends_with(ATTN_TC0) {
            return Some(Err(FORM));
        }
        // P6-238: the 64 KiB step of the tensor-core programs only right after them (or their companions).
        if all[at] == ATTN_TC_64K && ![ATTN_TC, ATTN_TC_V4, ATTN_TC0, ATTN_TC0_V4].iter().any(|o| out.ends_with(o)) {
            return Some(Err(FORM));
        }
        // P6-262 (C-168 p.4, note P4a): `attn_fwd_tc` beside `attn_fwd_tile3` only in a row with `--atentie3` (it runs
        // after the tiled attention probe, whose third generation brings `attn_fwd_tile3`).
        if all[at] == ATTN_FWD_TC && !out.split(' ').any(|w| w == ATTN_TILE3.trim()) {
            return Some(Err(FORM));
        }
        // P6-163: m, v in RAM only right after the RAM ↔ VRAM probe (it must pass first, in the same power-on).
        if all[at] == ADAM_RAM && !out.ends_with(RAM_VRAM) {
            return Some(Err(FORM));
        }
        // P6-589: the state in RAM likewise only right after the RAM ↔ VRAM probe (or the m, v in RAM step after it).
        if all[at] == STATE_RAM && !(out.ends_with(RAM_VRAM) || out.ends_with(ADAM_RAM)) {
            return Some(Err(FORM));
        }
        // P6-597: the shared-P probe (M-2) likewise, a probe of its own: not in a row with `--stare-ram`.
        if all[at] == P_ONLY && !(out.ends_with(RAM_VRAM) || out.ends_with(ADAM_RAM)) {
            return Some(Err(FORM));
        }
        // P6-167: the mixed step only right after the whole step (it changes how `--antrenare-mini` runs).
        if all[at] == TRAIN_MIXED && !out.ends_with(TRAIN_MINI) {
            return Some(Err(FORM));
        }
        // P6-215: the fast `mm_tc` programs in the mixed step only right after `--mixt`, last.
        if all[at] == TRAIN_MIXED_FAST && !out.ends_with(TRAIN_MIXED) {
            return Some(Err(FORM));
        }
        // P6-169: the resident arena only right after the whole step (not with `--mixt`: one new thing per test).
        if all[at] == TRAIN_VRAM && !out.ends_with(TRAIN_MINI) {
            return Some(Err(FORM));
        }
        // P6-175: the glued step only right after the resident arena (it compares two resident runs).
        if all[at] == TRAIN_FUSED && !out.ends_with(TRAIN_VRAM) {
            return Some(Err(FORM));
        }
        // P6-172: #513's step only right after the resident arena (the small model's resident run must pass first).
        if all[at] == TRAIN_513 && !out.ends_with(TRAIN_VRAM) {
            return Some(Err(FORM));
        }
        // P6-185: the tiled attention of #513's step only right after `--antrenare-513`.
        if all[at] == TRAIN_513_TILES3 && !out.ends_with(TRAIN_513) {
            return Some(Err(FORM));
        }
        // P6-188: #513's products on `mm_train_tile` only right after `--placi3`.
        if all[at] == TRAIN_513_MM_TILE && !out.ends_with(TRAIN_513_TILES3) {
            return Some(Err(FORM));
        }
        // P6-193: #513's glued step on the 64x64 tiles only right after `--mm-placi`, last (nothing may follow it:
        // `--colsum-impartit` and `--cursa-mm` check what comes right before them).
        if all[at] == TRAIN_513_FUSED_TILE && !out.ends_with(TRAIN_513_MM_TILE) {
            return Some(Err(FORM));
        }
        // P6-189: #513's `colsum` split over rows only right after `--mm-placi`.
        if all[at] == TRAIN_513_COLSUM && !out.ends_with(TRAIN_513_MM_TILE) {
            return Some(Err(FORM));
        }
        // P6-198: #513's mixed step only right after `--mm-placi` or `--colsum-impartit`; last (every later option checks
        // what comes right before it).
        if all[at] == TRAIN_513_MIXED && !out.ends_with(TRAIN_513_MM_TILE) && !out.ends_with(TRAIN_513_COLSUM) {
            return Some(Err(FORM));
        }
        // P6-215: the fast `mm_tc` programs in #513's mixed step only right after `--mixt-513`, last.
        if all[at] == TRAIN_513_MIXED_FAST && !out.ends_with(TRAIN_513_MIXED) {
            return Some(Err(FORM));
        }
        // P6-216: #513's batch and results through pinned RAM only right after `--mixt-513-rapid`, last.
        if all[at] == TRAIN_513_VIA_RAM && !out.ends_with(TRAIN_513_MIXED_FAST) {
            return Some(Err(FORM));
        }
        // P6-217: two batch slots only right after `--lot-prin-ram`, last.
        if all[at] == TRAIN_513_SLOTS && !out.ends_with(TRAIN_513_VIA_RAM) {
            return Some(Err(FORM));
        }
        // P6-231: dQ / dK / dV on `attn_back_tile_tc16` in #513's fast mixed step only right after `--mixt-513-rapid`,
        // `--lot-prin-ram` or `--doua-locuri`, last.
        if all[at] == TRAIN_513_ATTN_TC16
            && !out.ends_with(TRAIN_513_MIXED_FAST)
            && !out.ends_with(TRAIN_513_VIA_RAM)
            && !out.ends_with(TRAIN_513_SLOTS)
        {
            return Some(Err(FORM));
        }
        // P6-237: the v4 winner of P2zq in #513's fast mixed step only right after `--atentie-tc16`, last.
        if all[at] == TRAIN_513_ATTN_V4 && !out.ends_with(TRAIN_513_ATTN_TC16) {
            return Some(Err(FORM));
        }
        // P6-241: dS on `attn_back_tile0_tc` / `_v4` in #513's fast mixed step only right after `--atentie-tc16` or `--atentie-v4`.
        if all[at] == TRAIN_513_ATTN_DS && !out.ends_with(TRAIN_513_ATTN_TC16) && !out.ends_with(TRAIN_513_ATTN_V4) {
            return Some(Err(FORM));
        }
        // P6-245: `mm_tc_v5` in #513's fast mixed step only right after `--atentie-tc16`, `--atentie-v4` or `--atentie-ds`.
        if all[at] == TRAIN_513_MM_V5
            && !out.ends_with(TRAIN_513_ATTN_TC16)
            && !out.ends_with(TRAIN_513_ATTN_V4)
            && !out.ends_with(TRAIN_513_ATTN_DS)
        {
            return Some(Err(FORM));
        }
        // P6-247: `mm_tc_v6` in #513's fast mixed step only right after `--pas-v5` (v5 stays loaded beside it).
        if all[at] == TRAIN_513_MM_V6 && !out.ends_with(TRAIN_513_MM_V5) {
            return Some(Err(FORM));
        }
        // P6-254: `mm_tc_v7` in #513's fast mixed step only right after `--pas-v6` (v5 / v6 stay loaded beside it).
        if all[at] == TRAIN_513_MM_V7 && !out.ends_with(TRAIN_513_MM_V6) {
            return Some(Err(FORM));
        }
        // P6-259: v7 / v8 / v8n picked by shape in #513's fast mixed step only right after `--pas-v7`.
        if all[at] == TRAIN_513_MM_V8 && !out.ends_with(TRAIN_513_MM_V7) {
            return Some(Err(FORM));
        }
        // P6-264 (note C-168_P3e): the long-sum guard (k >= 8 192 back on v7) only right after `--pas-v8`.
        if all[at] == TRAIN_513_MM_V8_LONG_K && !out.ends_with(TRAIN_513_MM_V8) {
            return Some(Err(FORM));
        }
        // P6-265 (note C-168_P4b): `attn_fwd_tc` in the step only right after `--pas-v8` or `--pas-v8-garda`.
        if all[at] == TRAIN_513_ATTN_FWD_TC && !out.ends_with(TRAIN_513_MM_V8) && !out.ends_with(TRAIN_513_MM_V8_LONG_K) {
            return Some(Err(FORM));
        }
        // P6-266 (note C-168_P5a): `ln_back_res` in the fast step only right after `--pas-v8`, `--pas-v8-garda` or
        // `--pas-atentie-fwd-tc`.
        if all[at] == TRAIN_513_FUSED_BACK && !out.ends_with(TRAIN_513_MM_V8) && !out.ends_with(TRAIN_513_MM_V8_LONG_K) && !out.ends_with(TRAIN_513_ATTN_FWD_TC) {
            return Some(Err(FORM));
        }
        // P6-268 (note C-168_P5b): GELU' in the fast products' tail only right after `--pas-rezidual-lipit` (over P5a).
        if all[at] == TRAIN_513_FUSED_GELU_FAST && !out.ends_with(TRAIN_513_FUSED_BACK) {
            return Some(Err(FORM));
        }
        // P6-269 (note C-168_P3g): `mm_tc_v8r` in the step only right after `--pas-v8` or one of the options after it.
        if all[at] == TRAIN_513_MM_V8R && ![TRAIN_513_MM_V8, TRAIN_513_MM_V8_LONG_K, TRAIN_513_ATTN_FWD_TC, TRAIN_513_FUSED_BACK, TRAIN_513_FUSED_GELU_FAST].iter().any(|o| out.ends_with(o)) {
            return Some(Err(FORM));
        }
        // P6-271 (note C-168_P5c): GELU's forward in the tail of "fc" only over `--pas-gelu-lipit` (P5b), right after it or
        // after the `--pas-v8r` that follows it.
        if all[at] == TRAIN_513_FUSED_GELU_FWD && !out.ends_with(TRAIN_513_FUSED_GELU_FAST) && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_GELU_FAST, TRAIN_513_MM_V8R)) {
            return Some(Err(FORM));
        }
        // P6-272 (note C-168_P5d): the forward residual in the tail of "out" / "proj" only over `--pas-gelu-lipit` (P5b):
        // right after `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` or `--pas-gelu-lipit --pas-v8r`.
        if all[at] == TRAIN_513_FUSED_RES_FWD
            && !out.ends_with(TRAIN_513_FUSED_GELU_FWD)
            && !out.ends_with(TRAIN_513_FUSED_GELU_FAST)
            && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_GELU_FAST, TRAIN_513_MM_V8R))
        {
            return Some(Err(FORM));
        }
        // P6-273 (note C-168_P5e): the `_pf` programs only over `--pas-gelu-lipit` (P5b): right after
        // `--pas-rezidual-inainte-lipit`, `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` or `--pas-gelu-lipit --pas-v8r`.
        if all[at] == TRAIN_513_TAIL_PF
            && !out.ends_with(TRAIN_513_FUSED_RES_FWD)
            && !out.ends_with(TRAIN_513_FUSED_GELU_FWD)
            && !out.ends_with(TRAIN_513_FUSED_GELU_FAST)
            && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_GELU_FAST, TRAIN_513_MM_V8R))
        {
            return Some(Err(FORM));
        }
        // P6-275 (note C-168_P3i): `mm_tc_v9n` in the step only over today's row: right after
        // `--pas-rezidual-inainte-lipit` (os-515) or `--pas-rezidual-inainte-lipit --pas-coada-pf` (os-516).
        if all[at] == TRAIN_513_MM_V9
            && !out.ends_with(TRAIN_513_FUSED_RES_FWD)
            && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_RES_FWD, TRAIN_513_TAIL_PF))
        {
            return Some(Err(FORM));
        }
        // P6-278 (note C-168_P3k): the whole step at 100 KiB only over today's row: right after
        // `--pas-rezidual-inainte-lipit`, `… --pas-coada-pf`, `… --pas-v9` or `… --pas-coada-pf --pas-v9`.
        if all[at] == TRAIN_513_STEP_100K
            && !out.ends_with(TRAIN_513_FUSED_RES_FWD)
            && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_RES_FWD, TRAIN_513_TAIL_PF))
            && !out.ends_with(&format!("{}{}", TRAIN_513_FUSED_RES_FWD, TRAIN_513_MM_V9))
            && !out.ends_with(&format!("{}{}{}", TRAIN_513_FUSED_RES_FWD, TRAIN_513_TAIL_PF, TRAIN_513_MM_V9))
        {
            return Some(Err(FORM));
        }
        // P6-280 (note C-168_P3m): the step per launch (100 KiB only on the v9 launches) only right after
        // `--pas-v9 --pas-100k`; one of `--pas-treapta` (with the wide `mm_tc_v9_nt` on the head) / `--pas-treapta-ingust`.
        if (all[at] == TRAIN_513_TIER || all[at] == TRAIN_513_TIER_NARROW)
            && !out.ends_with(&format!("{}{}", TRAIN_513_MM_V9, TRAIN_513_STEP_100K))
        {
            return Some(Err(FORM));
        }
        // P6-281 (note C-168_P3n): dW on v9 only right after `--pas-treapta` (the wide head); one of `--pas-dw-v9` /
        // `--pas-dw-lat` (with the wide `mm_tc_v9_tn` on the head's dW).
        // P6-282 (note C-168_P3o): `--pas-v9-plin` (both wide, the "after filling" rule) in the same place, instead of them.
        if (all[at] == TRAIN_513_DW_V9 || all[at] == TRAIN_513_DW_WIDE || all[at] == TRAIN_513_DW_FILLED || all[at] == TRAIN_513_NT_FILLED) && !out.ends_with(TRAIN_513_TIER) {
            return Some(Err(FORM));
        }
        // P6-293 (note C-168_V10_F3b): the 13 `_nt` on v10 only right after `--pas-v9-nt-plin` (it finishes P3p's zone).
        if all[at] == TRAIN_513_V10 && !out.ends_with(TRAIN_513_NT_FILLED) {
            return Some(Err(FORM));
        }
        // P6-313 (note C-157_OS553_cap-f16): the old witness without the f16 head only right after `--pas-v10`.
        if all[at] == TRAIN_513_V10_NO_CAP && !out.ends_with(TRAIN_513_V10) {
            return Some(Err(FORM));
        }
        // P6-308 (note C-168_V10_F4c_cap): the head's backward on v10 only right after `--pas-v10` (one of the two).
        if (all[at] == TRAIN_513_V10_CAP || all[at] == TRAIN_513_V10_CAP_DW) && !out.ends_with(TRAIN_513_V10) {
            return Some(Err(FORM));
        }
        // P6-309 (note C-168_V10_F4d_xent-h16): `xent_h16` only right after `--pas-v10-cap` (it needs the head's dY copy).
        if all[at] == TRAIN_513_V10_CAP_X16 && !out.ends_with(TRAIN_513_V10_CAP) {
            return Some(Err(FORM));
        }
        // P6-310 (note C-168_V10_F4e_xent-o16): `xent_o16` only right after `--pas-v10-cap-x16` (over the head with dX).
        if all[at] == TRAIN_513_V10_CAP_O16 && !out.ends_with(TRAIN_513_V10_CAP_X16) {
            return Some(Err(FORM));
        }
        // P6-315 (note C-168_V10_F4f_xent-r): `xent_r` only right after `--pas-v10-cap-o16` (it replaces `xent_o16`).
        if all[at] == TRAIN_513_V10_CAP_R && !out.ends_with(TRAIN_513_V10_CAP_O16) {
            return Some(Err(FORM));
        }
        // P6-323 (note C-168_V10_F4h_xent-r3): `xent_r3` in place of `xent_r`, at the same place (so never with `-r`).
        if all[at] == TRAIN_513_V10_CAP_R3 && !out.ends_with(TRAIN_513_V10_CAP_O16) {
            return Some(Err(FORM));
        }
        // P6-309 (note C-168_V10_F3d_opt-h16): `opt_step_h16` last on the v10 step: right after `--pas-v10`,
        // `--pas-v10-cap`, `--pas-v10-cap-dw`, `--pas-v10-cap-x16`, `--pas-v10-cap-o16` (P6-310) or `--pas-v10-cap-r` (P6-315).
        // P6-318 (note C-168_V10_F3e_opt-h16-v2): `opt_step_h16_v2` in place of `opt_step_h16`, at the same place (so
        // never with `--pas-v10-opt`).
        // P6-322: the witness `--pas-v10-fara-opt2` at the same place (so never with `-opt` / `-opt2`).
        if (all[at] == TRAIN_513_V10_OPT || all[at] == TRAIN_513_V10_OPT2 || all[at] == TRAIN_513_V10_NO_OPT2)
            && ![TRAIN_513_V10, TRAIN_513_V10_NO_CAP, TRAIN_513_V10_CAP, TRAIN_513_V10_CAP_DW, TRAIN_513_V10_CAP_X16, TRAIN_513_V10_CAP_O16, TRAIN_513_V10_CAP_R, TRAIN_513_V10_CAP_R3].iter().any(|x| out.ends_with(x))
        {
            return Some(Err(FORM));
        }
        // P6-301 (note C-169_S4d_pas-q8): the 8-bit step only right after `--pas-v9-nt-plin` (it finishes P3p's zone, in
        // place of v10: both rewrite qkv, so they never come together); `--pas-q8-v2` only right after `--pas-q8`.
        if all[at] == TRAIN_513_Q8 && !out.ends_with(TRAIN_513_NT_FILLED) {
            return Some(Err(FORM));
        }
        if all[at] == TRAIN_513_Q8_V2 && !out.ends_with(TRAIN_513_Q8) {
            return Some(Err(FORM));
        }
        // P6-317 (note C-169_S2c_q8-cols-t-v3): `q8_cols_t` v3 only right after `--pas-q8` (in place of `-v2`).
        if all[at] == TRAIN_513_Q8_V3 && !out.ends_with(TRAIN_513_Q8) {
            return Some(Err(FORM));
        }
        // P6-313: the old `q8_cols_t` (v1) witness only right after `--pas-q8` (so never with `--pas-q8-v2`).
        if all[at] == TRAIN_513_Q8_V1 && !out.ends_with(TRAIN_513_Q8) {
            return Some(Err(FORM));
        }
        // P6-302 (note C-169_S4e_pas-q8-v10): the head on v10 only right after `--pas-q8` or `--pas-q8-v2`.
        if all[at] == TRAIN_513_Q8_V10 && !out.ends_with(TRAIN_513_Q8) && !out.ends_with(TRAIN_513_Q8_V1) && !out.ends_with(TRAIN_513_Q8_V2) && !out.ends_with(TRAIN_513_Q8_V3) {
            return Some(Err(FORM));
        }
        // P6-316 (note C-157_OS554): the old witness without the head on v10 only right after `--pas-q8-v2`;
        // `--pas-q8-cap` (note C-169_F4q_pas-q8-cap-f16) only right after `--pas-q8-v10`.
        if all[at] == TRAIN_513_Q8_NO_V10 && !out.ends_with(TRAIN_513_Q8_V2) {
            return Some(Err(FORM));
        }
        if all[at] == TRAIN_513_Q8_CAP && !out.ends_with(TRAIN_513_Q8_V10) {
            return Some(Err(FORM));
        }
        // P6-319 (note C-157_OS558_q8-cap): the witness without the f16 head only right after `--pas-q8-v10` (so never
        // with `--pas-q8-cap`).
        if all[at] == TRAIN_513_Q8_NO_CAP && !out.ends_with(TRAIN_513_Q8_V10) {
            return Some(Err(FORM));
        }
        // P6-320 (note C-169_S5B_q8-rows-cm): `q8_rows_cm` last of the 8-bit group, right after `--pas-q8-cap` or
        // `--pas-q8-fara-cap`, and only over `q8_cols_t` v2 / v3 (`finish_rows_cm` refuses v1).
        if all[at] == TRAIN_513_Q8_RCM
            && (!(out.ends_with(TRAIN_513_Q8_CAP) || out.ends_with(TRAIN_513_Q8_NO_CAP))
                || !(out.contains(&format!("{} ", TRAIN_513_Q8_V2)) || out.contains(&format!("{} ", TRAIN_513_Q8_V3))))
        {
            return Some(Err(FORM));
        }
        // P6-326 (note C-169_S6_q8-dy-cm): dY read once (`q8_rows_cm` in the dX job) last of the 8-bit group, right after
        // `--pas-q8-cap`, `--pas-q8-fara-cap` or `--pas-q8-rcm`, and only over `q8_cols_t` v2 / v3 (`finish_dy_cm` refuses v1).
        if all[at] == TRAIN_513_Q8_DY
            && (!(out.ends_with(TRAIN_513_Q8_CAP) || out.ends_with(TRAIN_513_Q8_NO_CAP) || out.ends_with(TRAIN_513_Q8_RCM))
                || !(out.contains(&format!("{} ", TRAIN_513_Q8_V2)) || out.contains(&format!("{} ", TRAIN_513_Q8_V3))))
        {
            return Some(Err(FORM));
        }
        // P6-329 (note C-173_1b_q8-wq): all the weight copies in 3 launches at the place of `--pas-q8-rcm` (right after
        // `--pas-q8-cap` or `--pas-q8-fara-cap`), only over `q8_cols_t` v2 / v3 (`finish_wq` refuses v1); so never with
        // `-rcm` / `-dy` (each needs the head option right before it), as the note asks.
        if all[at] == TRAIN_513_Q8_WQ
            && (!(out.ends_with(TRAIN_513_Q8_CAP) || out.ends_with(TRAIN_513_Q8_NO_CAP))
                || !(out.contains(&format!("{} ", TRAIN_513_Q8_V2)) || out.contains(&format!("{} ", TRAIN_513_Q8_V3))))
        {
            return Some(Err(FORM));
        }
        // P6-334 (note C-173_1a_q8-wqa): the pairs on `q8_wq` only right after `--pas-q8-wq` (they need 1b's area and
        // programs); `--pas-q8-pf` may follow.
        if all[at] == TRAIN_513_Q8_WQA && !out.ends_with(TRAIN_513_Q8_WQ) {
            return Some(Err(FORM));
        }
        // P6-341: the witness without `-wqa` at its place (right after `--pas-q8-wq`).
        if all[at] == TRAIN_513_Q8_NO_WQA && !out.ends_with(TRAIN_513_Q8_WQ) {
            return Some(Err(FORM));
        }
        // P6-335 (note C-157_OS571_q8-wq): the witness without `-wq` at its place (right after the head option).
        if all[at] == TRAIN_513_Q8_NO_WQ && !(out.ends_with(TRAIN_513_Q8_CAP) || out.ends_with(TRAIN_513_Q8_NO_CAP)) {
            return Some(Err(FORM));
        }
        // P6-335 (note C-173_1a2_q8-cst): the second pass of the column sums in one `colsum_tab` launch, inside the 8-bit
        // group, right after any of its options (before `--pas-q8-pf`).
        // P6-344: the witness without `-cst` at its place (the same rule as `-cst`).
        if (all[at] == TRAIN_513_Q8_CST || all[at] == TRAIN_513_Q8_NO_CST)
            && ![TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA]
                .iter()
                .any(|x| out.ends_with(x))
        {
            return Some(Err(FORM));
        }
        // P6-337 (note C-169_S65_q8-csw): the pairs' bias sums in `q8_wmax_cs` only right after `--pas-q8-cst` and over
        // `--pas-q8-wqa` (it needs both areas).
        if all[at] == TRAIN_513_Q8_CSW && !(out.ends_with(TRAIN_513_Q8_CST) && out.contains(&format!("{} ", TRAIN_513_Q8_WQA))) {
            return Some(Err(FORM));
        }
        // P6-337 (note C-169_S67_q8-lns): the LayerNorm sums on `ln_back_res_cs` right after `--pas-q8-cst` or
        // `--pas-q8-csw` (it needs `-cst`'s partials; with or without `-csw`).
        if all[at] == TRAIN_513_Q8_LNS && !(out.ends_with(TRAIN_513_Q8_CST) || out.ends_with(TRAIN_513_Q8_CSW)) {
            return Some(Err(FORM));
        }
        // P6-340 (note C-169_S70_mm-s8-pp): the products of plain `mm_s8_v9n_nt_rs` on the persistent `_pp`, the last
        // rewrite of the 8-bit group, right after any of its options; never with `--pas-q8-pf` (`-pf` must come right
        // after an 8-bit option, and `finish_pp` needs the plain `_rs` products, which `-pf` moves to its twins).
        if all[at] == TRAIN_513_Q8_PP
            && ![TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS]
                .iter()
                .any(|x| out.ends_with(x))
        {
            return Some(Err(FORM));
        }
        // P6-342 (notes C-169_S72_q8-wsu / -wsf): the scales on `q8_wscale_u` (U) or inside `q8_wmax_sc` (F), the last
        // rewrite of the 8-bit group, right after `-cst` / `-csw` / `-lns` / `-pp` and over `-wqa` (explicit or by default);
        // never both (F refuses after U; a second one is not right after those) and never with `-pf` (after them).
        // P6-345: `-wsu` also right after `--pas-q8-pmax` (`finish_wsu` runs after `finish_pmax`); `-wsf` never with it.
        // P6-353: right after the witness `--pas-q8-fara-pmax` the same rule holds for what stands before it.
        let before_no_pmax = out.strip_suffix(TRAIN_513_Q8_NO_PMAX).unwrap_or(&out);
        if (all[at] == TRAIN_513_Q8_WSU || all[at] == TRAIN_513_Q8_WSF)
            && !(([TRAIN_513_Q8_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP].iter().any(|x| before_no_pmax.ends_with(x))
                || (all[at] == TRAIN_513_Q8_WSU && (out.ends_with(TRAIN_513_Q8_PMAX) || out.ends_with(TRAIN_513_Q8_PMAX2))))
                && out.contains(&format!("{} ", TRAIN_513_Q8_WQA)))
        {
            return Some(Err(FORM));
        }
        // P6-345 (note C-169_S77_q8-pmax): the producers' partial maxima, after `finish_cst` / `finish_pp`, over `-wqa`
        // (explicit or by default): right after `-wqa`, `-cst` / its witness, `-lns` or `-pp`; never after `-csw` (the
        // pairs have no plain `q8_wmax` / `q8_wscale` any more), and `-wsf` / `-pf` never after it (rules above / below).
        // P6-346 (note C-169_S81_q8-pmax2): `--pas-q8-pmax2` at the same place, in place of `-pmax` (never both: the second
        // is not right after `-wqa` / `-cst` / `-lns` / `-pp`).
        // P6-353: the witness `--pas-q8-fara-pmax` at the same place (never with `-pmax` / `-pmax2`, the same way).
        if (all[at] == TRAIN_513_Q8_PMAX || all[at] == TRAIN_513_Q8_PMAX2 || all[at] == TRAIN_513_Q8_NO_PMAX)
            && !([TRAIN_513_Q8_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP].iter().any(|x| out.ends_with(x))
                && (out.ends_with(TRAIN_513_Q8_WQA) || out.contains(&format!("{} ", TRAIN_513_Q8_WQA)))
                && !out.contains(&format!("{} ", TRAIN_513_Q8_CSW))
                && !out.ends_with(TRAIN_513_Q8_CSW))
        {
            return Some(Err(FORM));
        }
        // P6-331 (note C-173_A1_attn0-v5): dS on `attn_back_tile0_tc_v5` only where the step has dS on the f16 circuits
        // (`--atentie-ds`), after the whole step group (under `--pas-q8` and `--pas-v10` alike: the attention is the same).
        if all[at] == TRAIN_513_ATTN_V5 && !(out.ends_with(TRAIN_513_ATTN_DS) || out.contains(&format!("{} ", TRAIN_513_ATTN_DS))) {
            return Some(Err(FORM));
        }
        // P6-333 (note C-173_A2_attn0-v6): `--pas-atentie-v6` at the place of `-v5` (the same dS slot), so never both.
        // P6-335 (note C-157_OS576_attn-v5): the witness on v4 at the place of `-v5` / `-v6` (never with them).
        if all[at] == TRAIN_513_ATTN_NO_V5
            && (out.ends_with(TRAIN_513_ATTN_V5) || out.ends_with(TRAIN_513_ATTN_V6) || !(out.ends_with(TRAIN_513_ATTN_DS) || out.contains(&format!("{} ", TRAIN_513_ATTN_DS))))
        {
            return Some(Err(FORM));
        }
        if all[at] == TRAIN_513_ATTN_V6
            && (out.ends_with(TRAIN_513_ATTN_V5) || !(out.ends_with(TRAIN_513_ATTN_DS) || out.contains(&format!("{} ", TRAIN_513_ATTN_DS))))
        {
            return Some(Err(FORM));
        }
        // P6-398 (note C-173_F1_attn-fwd-f1): `attn_fwd_tc_f1` takes `attn_fwd_tc`'s slot, so only in a row with
        // `--pas-atentie-fwd-tc`, after the step group and the dS choice.
        let named = |x: &str| out.ends_with(x) || out.contains(&format!("{} ", x));
        if all[at] == TRAIN_513_ATTN_F1 && !named(TRAIN_513_ATTN_FWD_TC) {
            return Some(Err(FORM));
        }
        // P6-398 (note C-173_D1_attn-ds-f16): the D1 pair takes BOTH slots (dS and dQKV), so only with `--atentie-v4` and
        // `--atentie-ds`; it replaces v5 (the default) in the dS slot, but never mixes with an explicit `-v6` or witness.
        if all[at] == TRAIN_513_ATTN_H16
            && (!named(TRAIN_513_ATTN_V4) || !named(TRAIN_513_ATTN_DS) || named(TRAIN_513_ATTN_V6) || named(TRAIN_513_ATTN_NO_V5))
        {
            return Some(Err(FORM));
        }
        // P6-405 (note C-173_Fe_pas-atentie-fa): F7 rewrites the attention QMDs last (after the 8-bit rewrites), so only
        // in a `--pas-q8` row with all four attention slots on the f16 circuits; never with the other attention programs
        // (`-f1`, `-h16`, `-v6`) nor `-pmax2` (the attention's cbuf changed): `finish_flash` would refuse them.
        if all[at] == TRAIN_513_ATTN_FA
            && (!out.contains(&format!("{} ", TRAIN_513_Q8))
                || ![TRAIN_513_ATTN_TC16, TRAIN_513_ATTN_V4, TRAIN_513_ATTN_DS, TRAIN_513_ATTN_FWD_TC].iter().all(|x| named(x))
                || [TRAIN_513_ATTN_F1, TRAIN_513_ATTN_H16, TRAIN_513_ATTN_V6, TRAIN_513_Q8_PMAX2].iter().any(|x| named(x)))
        {
            return Some(Err(FORM));
        }
        // P6-366 (note C-170_G3_adunarea-cu-capul-v10): the accumulation N = 2 right after the 8-bit group (any of its
        // options) or the attention's dS choice, in a `--pas-q8` row with `--doua-locuri` (as the proof row of the note).
        // P6-406 (note C-173_Fe point 7, cyber-gpu `89632df`, T453): also right after `--pas-atentie-fa` (F7 + accumulation).
        if all[at] == TRAIN_513_Q8_ACCUM2
            && !(out.contains(&format!("{} ", TRAIN_513_Q8))
                && out.contains(&format!("{} ", TRAIN_513_SLOTS))
                && [TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP, TRAIN_513_Q8_PMAX, TRAIN_513_Q8_PMAX2, TRAIN_513_Q8_NO_PMAX, TRAIN_513_Q8_WSU, TRAIN_513_Q8_WSF, TRAIN_513_Q8_PF, TRAIN_513_Q8_RW, TRAIN_513_ATTN_V5, TRAIN_513_ATTN_V6, TRAIN_513_ATTN_NO_V5, TRAIN_513_ATTN_F1, TRAIN_513_ATTN_H16, TRAIN_513_ATTN_FA]
                    .iter()
                    .any(|x| out.ends_with(x)))
        {
            return Some(Err(FORM));
        }
        // P6-343 (note C-169_S75_q8-rw): `ln_fwd_q8_w` / `q8_rows_w`, the very last rewrite of the 8-bit group, right after
        // any of its options (`-pp`, `-wsu`, `-wsf` and `-pf` included: `finish_rows_w` runs after all of them).
        if all[at] == TRAIN_513_Q8_RW
            && ![TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP, TRAIN_513_Q8_PMAX, TRAIN_513_Q8_PMAX2, TRAIN_513_Q8_NO_PMAX, TRAIN_513_Q8_WSU, TRAIN_513_Q8_WSF, TRAIN_513_Q8_PF]
                .iter()
                .any(|x| out.ends_with(x))
        {
            return Some(Err(FORM));
        }
        // P6-327 (note C-169_S7_mm-s8-pf): the `_pf` products last of the 8-bit group, right after any of its options
        // (over v1 / v2 / v3 alike: every `finish*` takes the same `Q8Programs`; P6-329: `finish_wq` too).
        if all[at] == TRAIN_513_Q8_PF
            && ![TRAIN_513_Q8, TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3, TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10, TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY, TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_CSW, TRAIN_513_Q8_LNS]
                .iter()
                .any(|x| out.strip_suffix(TRAIN_513_Q8_NO_PMAX).unwrap_or(&out).ends_with(x))
        {
            return Some(Err(FORM));
        }
        // P6-196: #513's products on the variant the os-416 race picked only right after `--mm-placi` or
        // `--colsum-impartit`, last (`--cursa-mm` checks what comes right before it).
        if all[at] == TRAIN_513_MM_CHOICE && !out.ends_with(TRAIN_513_MM_TILE) && !out.ends_with(TRAIN_513_COLSUM) {
            return Some(Err(FORM));
        }
        // P6-205: one SM shared-memory step on all of #513's step only right after `--mm-alegere`, last.
        if all[at] == TRAIN_513_SM_STEP && !out.ends_with(TRAIN_513_MM_CHOICE) {
            return Some(Err(FORM));
        }
        // P6-213: the waves model's choice only right after `--treapta-pas` (it judges the shapes at 64 KiB), last.
        if all[at] == TRAIN_513_MM_MODEL && !out.ends_with(TRAIN_513_SM_STEP) {
            return Some(Err(FORM));
        }
        // P6-190: the night race only right after `--mm-placi` or `--colsum-impartit`.
        if all[at] == TRAIN_513_RACE && !out.ends_with(TRAIN_513_MM_TILE) && !out.ends_with(TRAIN_513_COLSUM) {
            return Some(Err(FORM));
        }
        // P6-195: the lone `mm_tv_64x64k8` probe only right after `--cursa-mm` (it replaces the big race).
        if all[at] == TRAIN_513_PROBE_64K8 && !out.ends_with(TRAIN_513_RACE) {
            return Some(Err(FORM));
        }
        // P6-201: the occupancy probe only right after `--cursa-mm` (it replaces the big race; not with `--proba-64k8`).
        if all[at] == TRAIN_513_OCCUPANCY && !out.ends_with(TRAIN_513_RACE) {
            return Some(Err(FORM));
        }
        // P6-178: the batch through RAM only right after the resident arena (it compares two resident runs).
        if all[at] == TRAIN_RAM && !out.ends_with(TRAIN_VRAM) {
            return Some(Err(FORM));
        }
        // P6-261 (C-168 p.2): Kronos's real data only with #513's step in the line, last (before `--lot-513 N`).
        if all[at] == DATE_REALE && !out.split(' ').any(|w| w == TRAIN_513.trim()) {
            return Some(Err(FORM));
        }
        // P6-291 (C-170 U1 a): the request sent again in #513's steps only with #513's step and the thermal watch
        // (`--tablou-viteza`) in the line, last (before `--lot-513 N`).
        if all[at] == VITEZA_513 && (!out.split(' ').any(|w| w == TRAIN_513.trim()) || !out.split(' ').any(|w| w == TABLOU_VITEZA.trim())) {
            return Some(Err(FORM));
        }
        out.push_str(all[at]);
        // The list choices exclude each other (each picks the lists #513 runs with); likewise `--argmax-placa` and
        // `--argmax-fara-copie`.
        next = if lists.contains(&at) {
            pos(K651_OPT)
        } else if all[at] == ARGMAX_PLACA {
            pos(DIETA2)
        } else if all[at] == TABLOU {
            // P6-142: `--tablou` or `--tablou-viteza`, not both.
            pos(LIPIT)
        } else {
            at + 1
        };
    }
    // P6-279: `--mm-tc-diag` needs `--mm-tc-64k` right after it (also when it is the last option).
    if out.ends_with(MM_TC_DIAG) {
        return Some(Err(FORM));
    }
    if let Some(n) = batch_513 {
        if !out.split(' ').any(|w| w == TRAIN_513.trim()) {
            return Some(Err(FORM));
        }
        out.push_str(&format!("{} {}", TRAIN_513_BATCH, n));
    }
    if let Some(n) = steps_513 {
        if !out.split(' ').any(|w| w == TRAIN_513.trim()) {
            return Some(Err(FORM));
        }
        out.push_str(&format!("{} {}", TRAIN_513_STEPS, n));
    }
    // P6-410: `--norme-grupuri` only after `--pasi-513 N` (so only with `--antrenare-513`).
    if group_norms {
        if steps_513.is_none() || ckpt_513.is_some() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_GROUP_NORMS);
    }
    // P6-426: `--punct-513 M` only after `--pasi-513 N`, with M <= N; more than `TRAIN_513_STEPS_NO_CKPT_MAX` steps need it.
    match (steps_513, ckpt_513) {
        (Some(n), Some(m)) if m <= n => out.push_str(&format!("{} {}", TRAIN_513_CKPT, m)),
        (_, Some(_)) => return Some(Err(FORM)),
        (Some(n), None) if n > TRAIN_513_STEPS_NO_CKPT_MAX => return Some(Err(FORM)),
        _ => {}
    }
    // P6-435: `--rata-kronos` only on a long run (after `--pasi-513 N`), never with `--norme-grupuri`.
    if lr_kronos {
        if steps_513.is_none() || group_norms {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_LR_KRONOS);
    }
    // P6-435 b: `--start-pachet` only on a long run (after `--pasi-513 N`), never with `--norme-grupuri`.
    if start_pkg {
        if steps_513.is_none() || group_norms {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_START_PACKAGE);
    }
    // P6-435 d: `--adunare-loturi` only on a long run with the accumulation (`--pas-q8-adunare-2`), never with `--norme-grupuri`.
    if micro_distinct {
        if steps_513.is_none() || group_norms || !out.contains(&format!("{} ", TRAIN_513_Q8_ACCUM2)) {
            return Some(Err(FORM));
        }
        if micro8 && !shared_zones {
            return Some(Err(FORM));
        }
        out.push_str(if micro8 { TRAIN_513_MICRO_DISTINCT8 } else if micro4 { TRAIN_513_MICRO_DISTINCT4 } else { TRAIN_513_MICRO_DISTINCT });
    }
    // P6-435 c: `--ferestre-pachet` only on a long run, never with `--norme-grupuri` or `--date-reale` (S141's draw).
    if pkg_windows {
        if steps_513.is_none() || group_norms || out.split_whitespace().any(|w| w == DATE_REALE.trim()) {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_WINDOWS_PACKAGE);
    }
    // P6-519 step 5: the patch phase needs the recipe's clock, start and windows, and the checkpoint the tokens go on from.
    if patch_phase {
        if !(pkg_windows && start_pkg && lr_kronos && ckpt_513.is_some()) || screen_ab {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_PATCH_PHASE);
    }
    // P6-458: `--ecran-ab` only on a long run (after `--pasi-513 N`).
    if screen_ab {
        if steps_513.is_none() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_SCREEN_AB);
    }
    // P6-587: the windows' losses only right after the package's windows (or the patch phase), never with `--ecran-ab`.
    if window_losses {
        if !pkg_windows || screen_ab {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_WINDOW_LOSSES);
    }
    // P6-600: the shared zones (and the weights once) only on a long run with the accumulation.
    if shared_zones {
        if steps_513.is_none() || !out.contains(&format!("{} ", TRAIN_513_Q8_ACCUM2)) {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_SHARED_ZONES);
        if weights_once {
            out.push_str(TRAIN_513_WEIGHTS_ONCE);
        }
    }
    // P6-613: the dead zones out only over the shared zones (the last of the zone words).
    if dead_out {
        if !shared_zones {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_DEAD_ZONES_OUT);
    }
    // P6-622: the folded P only over the shared zones (after the last of the zone words).
    if p_fold {
        if !shared_zones {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_P_FOLDED);
    }
    // P6-601: the grown model only over the shared zones, from the package's start.
    if grow16 || grow24 {
        if !shared_zones || !start_pkg {
            return Some(Err(FORM));
        }
        // C-216: to 24 layers only on a probe (its checkpoints in `punct-proba.ck`, no model at its end).
        if grow24 && !steps_513.is_some_and(|n| n <= TRAIN_513_STEPS_NO_CKPT_MAX) {
            return Some(Err(FORM));
        }
        out.push_str(if grow24 { TRAIN_513_GROW24 } else { TRAIN_513_GROW16 });
    }
    // P6-616: the guard of the loss scale, only on a long run with the accumulation, not with another S (GG-5).
    if scale_guard {
        if steps_513.is_none() || !out.contains(&format!("{} ", TRAIN_513_Q8_ACCUM2)) || scale_s.is_some() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_SCALE_GUARD);
        if let Some(n) = guard_grow {
            out.push_str(&format!("{} {}", TRAIN_513_GUARD_GROW, n));
        }
    }
    // C-210 (15:49 / 16:27): where the first non-finite value is, only on a long run; the very last word of all.
    if nf_where {
        if steps_513.is_none() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_NONFINITE_WHERE);
    }
    // P6-634: the copy put aside, the very last two words, only right after `--nefinit-unde` (never with `--scara-513`).
    if let Some(n) = from_aside {
        if !nf_where || scale_s.is_some() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_FROM_ASIDE);
        out.push_str(&alloc::format!("{}", n));
    }
    // C-210 (18:01): the probe's S, the very last two words, only right after `--nefinit-unde`.
    if let Some(x) = scale_s {
        if !nf_where {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_SCALE);
        out.push_str(&alloc::format!("{}", x));
    }
    // P6-612: the rate on a clock of steps, the very last word of all: only with `--rata-kronos`, without checkpoints and
    // without `--nefinit-unde` (a probe of a few hundred steps, compared with another probe).
    if lr_per_step {
        if steps_513.is_none() || ckpt_513.is_some() || nf_where || !lr_kronos {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_LR_PER_STEP);
    }
    // P6-657: the moved end of the patch phase, the very last two words of all: only on a probe (N at most
    // `TRAIN_513_STEPS_NO_CKPT_MAX`) of the `--faza-bucati` row, never with `--nefinit-unde` / `--rata-pe-pas`.
    if let Some(x) = patch_end_probe {
        if !patch_phase || nf_where || lr_per_step || !steps_513.is_some_and(|n| n <= TRAIN_513_STEPS_NO_CKPT_MAX) {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_PATCH_END_PROBE);
        out.push_str(&alloc::format!("{}", x));
    }
    // P6-663: "no acc", the very last word of all: only with several batches per step on the shared zones, on the token
    // phase (never with `--faza-bucati`: there `EmbBackK` names `g` without a role, VA-3) and never with `--nefinit-unde`
    // (it reads `acc` back whole).
    // P6-670 (R-4): the shared `act` / `h1` `h2`, only on the token phase of a long row over the shared zones.
    if act_shared || ln_shared {
        if !shared_zones || patch_phase || steps_513.is_none() {
            return Some(Err(FORM));
        }
        if act_shared {
            out.push_str(TRAIN_513_ACT_SHARED);
        }
        if ln_shared {
            out.push_str(TRAIN_513_LN_SHARED);
        }
    }
    if no_acc {
        if !micro_distinct || !shared_zones || patch_phase || nf_where || steps_513.is_none() {
            return Some(Err(FORM));
        }
        out.push_str(TRAIN_513_NO_ACC);
    }
    Some(Ok(out))
}

/// P6-236 (centre note 26 Nov 17:50, after os-462 / os-465): why a refused `test-placa` line was refused, in one
/// sentence for the report: the first word the line cannot take where it stands (the line up to it is refused while
/// the line before it is not), or the `--lot-513 N` ending. `None` when the line is not `test-placa` or is accepted.
pub fn board_refusal_hint(command: &str) -> Option<String> {
    let raw: Vec<&str> = command.split_whitespace().collect();
    // P6-412: the hint reads the row with `--baza` spelled out (the word numbers then count the long row).
    let at = if raw.get(1) == Some(&"--i9") { 3 } else { 1 };
    let words: Vec<&str> = if raw.len() > at {
        let mut w = raw[..at].to_vec();
        w.extend(expand_base(&raw[at..]));
        w
    } else {
        raw
    };
    if words.first() != Some(&"test-placa") || !matches!(board_command(command), Some(Err(_))) {
        return None;
    }
    if matches!(board_command_form(command), Some(Ok(_))) {
        return Some(String::from(VITEZA_1800_SCOPE));
    }
    let refused = |n: usize| matches!(board_command_form(&words[..n].join(" ")), Some(Err(_)));
    let mut start = 1;
    if words.get(1) == Some(&"--i9") {
        if words.len() < 3 || refused(3) {
            return Some(String::from("dupa `--i9` vine una din c125, c133, c135, os302"));
        }
        start = 3;
    }
    // P6-426: `--punct-513 M` = the very last two words, `--pasi-513 N` right before them.
    // P6-435: `--rata-kronos` = the very last word (after `--pasi-513 N` or `--punct-513 M`).
    // P6-435 b: `--start-pachet` = the very last word (after `--rata-kronos`, `--punct-513 M` or `--pasi-513 N`).
    // P6-435 d: `--adunare-loturi` = the very last word (after `--start-pachet`, `--rata-kronos`, `--punct-513 M` or `--pasi-513 N`).
    // P6-435 c: `--ferestre-pachet` = the very last word (after `--adunare-loturi`, `--start-pachet`, ... or `--pasi-513 N`).
    // P6-458: `--ecran-ab` = the very last word (after everything above).
    // P6-587: `--pierderi-ferestre` = the very last word, right after `--ferestre-pachet` or `--faza-bucati`.
    // P6-600: `--zone-comune` = the very last word of all, `--greutati-o-data` only right after it.
    // P6-601: `--mareste-16` = the very last word, right after `--zone-comune` / `--greutati-o-data`, with `--start-pachet`.
    // C-210 (18:01): `--scara-513 S` = the very last two words, right after `--nefinit-unde`, once; S a power of two
    // between 1 024 and 16 384.
    // P6-612: `--rata-pe-pas` = the very last word of all, once, with `--rata-kronos`, without `--punct-513` / `--nefinit-unde`.
    // P6-663: `--adunare-fara-acc` = the very last word of all, once, with `--adunare-loturi-N` and `--zone-comune`.
    const FA: &str = "`--adunare-fara-acc` sta doar la sfarsitul randului (ultimul cuvant al tuturor), o singura data, intr-o rulare lunga (`--pasi-513 N`) cu `--adunare-loturi-N` si `--zone-comune`, fara `--faza-bucati` si fara `--nefinit-unde` (adunarea fara zona acc doar pe faza pe simboluri)";
    let fa_n = words[start.min(words.len())..].iter().filter(|w| **w == "--adunare-fara-acc").count();
    let fa = fa_n == 1 && words.len() > start + 1 && words[words.len() - 1] == "--adunare-fara-acc";
    if (fa_n > 0 && !fa) || (fa && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(FA));
    }
    let words: Vec<&str> = if fa { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-670 (R-4): `--act-comun` then `--ln-comun`, each once, the last words (before `--adunare-fara-acc`).
    const R4: &str = "`--act-comun` si `--ln-comun` (in aceasta ordine, oricare sau amandoua) stau la sfarsitul randului, inaintea lui `--adunare-fara-acc`, cate o singura data, intr-o rulare lunga (`--pasi-513 N`) cu `--zone-comune`, fara `--faza-bucati` (pe bucati biblioteca le refuza)";
    let mut words = words;
    for w4 in ["--ln-comun", "--act-comun"] {
        let n4 = words[start.min(words.len())..].iter().filter(|w| **w == w4).count();
        let at_end = n4 == 1 && words.len() > start + 1 && words[words.len() - 1] == w4;
        if (n4 > 0 && !at_end) || (at_end && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
            return Some(String::from(R4));
        }
        if at_end {
            words.pop();
        }
    }
    // P6-657: `--trecere-proba S` = the very last two words of all, once, on a probe of the `--faza-bucati` row.
    const TP: &str = "`--trecere-proba S` sta doar la sfarsitul randului (ultimele doua cuvinte ale tuturor), o singura data, intr-o proba (`--pasi-513 N`, N cel mult 26000) a randului `--faza-bucati`, fara `--nefinit-unde` si `--rata-pe-pas`; S = secundele ceasului retetei la care se termina faza pe bucati (60 ... 7200)";
    let tp_n = words[start.min(words.len())..].iter().filter(|w| **w == "--trecere-proba").count();
    let tp = tp_n == 1 && words.len() > start + 3 && words[words.len() - 2] == "--trecere-proba";
    let tp_ok = tp && words[words.len() - 1].parse::<u32>().is_ok_and(|x| PATCH_END_PROBE_RANGE.contains(&x) && words[words.len() - 1] == alloc::format!("{}", x));
    if (tp_n > 0 && !tp_ok) || (tp_ok && matches!(board_command(&words[..words.len() - 2].join(" ")), Some(Ok(_)))) {
        return Some(String::from(TP));
    }
    let words: Vec<&str> = if tp { words[..words.len() - 2].to_vec() } else { words.clone() };
    const RP: &str = "`--rata-pe-pas` sta doar la sfarsitul randului (ultimul cuvant al tuturor), o singura data, intr-o rulare lunga cu `--rata-kronos`, fara `--punct-513` si fara `--nefinit-unde` (o proba de comparat cu alta proba)";
    let rp_n = words[start.min(words.len())..].iter().filter(|w| **w == "--rata-pe-pas").count();
    let rp = rp_n == 1 && words.len() > start + 1 && words[words.len() - 1] == "--rata-pe-pas";
    if (rp_n > 0 && !rp) || (rp && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(RP));
    }
    let words: Vec<&str> = if rp { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-634: `--din-deoparte N` = the very last two words, right after `--nefinit-unde`, once; N a step (1 ... 600 000).
    const DD: &str = "`--din-deoparte N` sta doar la sfarsitul randului (ultimele doua cuvinte), imediat dupa `--nefinit-unde`, o singura data, fara `--scara-513`; N = pasul copiei puse deoparte de `antrenare punct-deoparte` (1 ... 600000, de ex. 88000)";
    let dd_n = words[start.min(words.len())..].iter().filter(|w| **w == "--din-deoparte").count();
    let dd = dd_n == 1 && words.len() > start + 3 && words[words.len() - 2] == "--din-deoparte" && words[words.len() - 3] == "--nefinit-unde";
    let dd_ok = dd && words[words.len() - 1].parse::<usize>().is_ok_and(|x| FROM_ASIDE_RANGE.contains(&x) && words[words.len() - 1] == alloc::format!("{}", x));
    if (dd_n > 0 && !dd_ok) || (dd_ok && words[start.min(words.len())..].contains(&"--scara-513")) || (dd_ok && matches!(board_command(&words[..words.len() - 2].join(" ")), Some(Ok(_)))) {
        return Some(String::from(DD));
    }
    let words: Vec<&str> = if dd { words[..words.len() - 2].to_vec() } else { words.clone() };
    const SC: &str = "`--scara-513 S` sta doar la sfarsitul randului (ultimele doua cuvinte), imediat dupa `--nefinit-unde`, o singura data; S = o putere a lui 2 intre 1024 si 16384 (azi 16384)";
    let sc_n = words[start.min(words.len())..].iter().filter(|w| **w == "--scara-513").count();
    let sc = sc_n == 1 && words.len() > start + 3 && words[words.len() - 2] == "--scara-513" && words[words.len() - 3] == "--nefinit-unde";
    let sc_ok = sc && words[words.len() - 1].parse::<u32>().is_ok_and(|x| nvidia_ga104::nefinit::probe_scale(x as f32).is_ok());
    // P6-616 (GG-5): the guard starts at today's S, so it never goes with another S.
    if sc_ok && words[start.min(words.len())..].contains(&"--garda-scara") {
        return Some(String::from("`--garda-scara` nu merge cu `--scara-513` (paza porneste de la S de azi, 16384; GG-5)"));
    }
    if (sc_n > 0 && !sc_ok) || (sc_ok && matches!(board_command(&words[..words.len() - 2].join(" ")), Some(Ok(_)))) {
        return Some(String::from(SC));
    }
    let words: Vec<&str> = if sc { words[..words.len() - 2].to_vec() } else { words.clone() };
    // C-210 (15:49 / 16:27): `--nefinit-unde` = the very last word of all, once, on a long run.
    const NU: &str = "`--nefinit-unde` sta doar la sfarsitul randului (ultimul cuvant al tuturor), o singura data, si doar intr-o rulare lunga (`--pasi-513 N`)";
    let nu_n = words[start.min(words.len())..].iter().filter(|w| **w == "--nefinit-unde").count();
    let nu = nu_n == 1 && words.len() > start + 1 && words[words.len() - 1] == "--nefinit-unde";
    if (nu_n > 0 && !nu) || (nu && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(NU));
    }
    let words: Vec<&str> = if nu { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-633: `--garda-creste N` once, the two words right after `--garda-scara`, N between 100 and 2 000.
    const GC: &str = "`--garda-creste N` sta imediat dupa `--garda-scara` (inaintea lui `--nefinit-unde` / `--rata-pe-pas`, sau ultimele doua cuvinte), o singura data; N = pasii buni dupa care S se dubleaza la loc, intre 100 si 2000 (fara el 2000, ca azi)";
    let gc_n = words[start.min(words.len())..].iter().filter(|w| **w == "--garda-creste").count();
    let gc = gc_n == 1 && words.len() > start + 3 && words[words.len() - 2] == "--garda-creste" && words[words.len() - 3] == "--garda-scara";
    let gc_ok = gc && words[words.len() - 1].parse::<u32>().is_ok_and(|x| GUARD_GROW_RANGE.contains(&x) && words[words.len() - 1] == alloc::format!("{}", x));
    if (gc_n > 0 && !gc_ok) || (gc_ok && matches!(board_command(&words[..words.len() - 2].join(" ")), Some(Ok(_)))) {
        return Some(String::from(GC));
    }
    let words: Vec<&str> = if gc { words[..words.len() - 2].to_vec() } else { words.clone() };
    // P6-616: `--garda-scara` once, right before `--nefinit-unde` / `--rata-pe-pas` (or last), with the accumulation.
    const GS: &str = "`--garda-scara` sta imediat inaintea lui `--nefinit-unde` / `--rata-pe-pas` (sau ultimul), o singura data, intr-o rulare lunga cu `--pas-q8-adunare-2`, fara `--scara-513`";
    let gs_n = words[start.min(words.len())..].iter().filter(|w| **w == "--garda-scara").count();
    let gs = gs_n == 1 && words.len() > start + 1 && words[words.len() - 1] == "--garda-scara";
    if (gs_n > 0 && !gs) || (gs && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(GS));
    }
    let words: Vec<&str> = if gs { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-622: `--p-impaturit` once, right after `--zone-comune`, `--greutati-o-data` or `--fara-zone-moarte`.
    // P6-632 (I16): also right after `--mareste-16` (the grown model, 16 layers).
    const PI: &str = "`--p-impaturit` sta imediat dupa `--zone-comune`, `--greutati-o-data`, `--mareste-16` sau `--fara-zone-moarte` (inaintea lui `--garda-scara` / `--nefinit-unde` / `--rata-pe-pas`), o singura data";
    let pi_n = words[start.min(words.len())..].iter().filter(|w| **w == "--p-impaturit").count();
    let pi = pi_n == 1 && words.len() > start + 2 && words[words.len() - 1] == "--p-impaturit" && matches!(words[words.len() - 2], "--zone-comune" | "--greutati-o-data" | "--mareste-16" | "--mareste-24" | "--fara-zone-moarte");
    if (pi_n > 0 && !pi) || (pi && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(PI));
    }
    let words: Vec<&str> = if pi { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-613: `--fara-zone-moarte` once, right after `--zone-comune` or `--zone-comune --greutati-o-data`.
    const FZ: &str = "`--fara-zone-moarte` sta imediat dupa `--zone-comune`, `--zone-comune --greutati-o-data` sau `--mareste-16` (inaintea lui `--p-impaturit` / `--nefinit-unde` / `--rata-pe-pas`), o singura data";
    let fz_n = words[start.min(words.len())..].iter().filter(|w| **w == "--fara-zone-moarte").count();
    let fz = fz_n == 1 && words.len() > start + 2 && words[words.len() - 1] == "--fara-zone-moarte" && matches!(words[words.len() - 2], "--zone-comune" | "--greutati-o-data" | "--mareste-16" | "--mareste-24");
    if (fz_n > 0 && !fz) || (fz && matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(FZ));
    }
    let words: Vec<&str> = if fz { words[..words.len() - 1].to_vec() } else { words.clone() };
    const MR: &str = "`--mareste-16` sta doar la sfarsitul randului (ultimul cuvant), imediat dupa `--zone-comune` sau `--zone-comune --greutati-o-data`, si doar intr-un rand cu `--start-pachet`";
    // C-216: `--mareste-24` stands where `--mareste-16` does (one of them, once), and only on a probe.
    const M24: &str = "`--mareste-24` (C-216) sta in locul lui `--mareste-16` (unul singur din ele, o singura data: ultimul cuvant, imediat dupa `--zone-comune` sau `--zone-comune --greutati-o-data`, intr-un rand cu `--start-pachet`) si merge doar intr-o proba (`--pasi-513 N`, N cel mult 26000: punctele in punct-proba.ck, niciun model)";
    let mr_n = words[start.min(words.len())..].iter().filter(|w| matches!(**w, "--mareste-16" | "--mareste-24")).count();
    let m24 = words[start.min(words.len())..].contains(&"--mareste-24");
    let mr = mr_n == 1 && words.len() > start + 1 && matches!(words[words.len() - 1], "--mareste-16" | "--mareste-24");
    if (mr_n > 0 && !mr) || (mr && !matches!(words[words.len() - 2], "--zone-comune" | "--greutati-o-data")) {
        return Some(String::from(if m24 { M24 } else { MR }));
    }
    // C-216: the word's own condition, the probe: the same row with `--mareste-16` in its place is accepted.
    if mr && m24 && words.contains(&"--start-pachet") {
        let mut as16 = words.clone();
        let last = as16.len() - 1;
        as16[last] = "--mareste-16";
        if matches!(board_command(&as16.join(" ")), Some(Ok(_))) {
            return Some(String::from(M24));
        }
    }
    // With the row's other words accepted, what is left is the word's own condition (`--start-pachet`).
    if mr && (!words.contains(&"--start-pachet") || matches!(board_command(&words[..words.len() - 1].join(" ")), Some(Ok(_)))) {
        return Some(String::from(if m24 { M24 } else { MR }));
    }
    let words: Vec<&str> = if mr { words[..words.len() - 1].to_vec() } else { words.clone() };
    // P6-602: `--adunare-loturi-8` only in a row that ends with the shared zones.
    if words[start.min(words.len())..].contains(&"--adunare-loturi-8") && !words[start.min(words.len())..].contains(&"--zone-comune") {
        return Some(String::from("`--adunare-loturi-8` (8 loturi pe pas, P6-602) merge doar cu zonele comune: randul se termina cu `--zone-comune` (optional `--greutati-o-data`, `--mareste-16`)"));
    }
    const ZC: &str = "`--zone-comune` sta doar la sfarsitul randului (dupa toate celelalte cuvinte), urmat optional de `--greutati-o-data`, si doar intr-o rulare lunga cu `--pas-q8-adunare-2`; `--greutati-o-data` doar imediat dupa `--zone-comune`";
    let tail = &words[start.min(words.len())..];
    let zc_n = tail.iter().filter(|w| **w == "--zone-comune").count();
    let go_n = tail.iter().filter(|w| **w == "--greutati-o-data").count();
    let go = go_n == 1 && words.len() > start + 1 && words[words.len() - 1] == "--greutati-o-data" && words[words.len() - 2] == "--zone-comune";
    let zc_at = words.len() - if go { 2 } else { 1 };
    let zc = zc_n == 1 && words.len() > start && zc_at >= start && words[zc_at] == "--zone-comune";
    if (zc_n > 0 && !zc) || (go_n > 0 && !go) {
        return Some(String::from(ZC));
    }
    if zc && matches!(board_command(&words[..zc_at].join(" ")), Some(Ok(_))) {
        return Some(String::from(ZC));
    }
    let words = if zc { &words[..zc_at] } else { &words[..] };
    const PFE: &str = "`--pierderi-ferestre` sta doar la sfarsitul randului (ultimul cuvant), imediat dupa `--ferestre-pachet` sau `--faza-bucati`, fara `--ecran-ab`";
    let pfe_n = words[start.min(words.len())..].iter().filter(|w| **w == "--pierderi-ferestre").count();
    let pfe = words.len() > start + 1 && words[words.len() - 1] == "--pierderi-ferestre";
    if pfe_n > 0 && (!pfe || pfe_n > 1 || !matches!(words[words.len() - 2], "--ferestre-pachet" | "--faza-bucati")) {
        return Some(String::from(PFE));
    }
    let words = if pfe { &words[..words.len() - 1] } else { &words[..] };
    let eab = words.len() > start && words[words.len() - 1] == "--ecran-ab";
    let wlast = if eab { words.len() - 1 } else { words.len() };
    // P6-519 step 5: `--faza-bucati` = the very last word, right after `--ferestre-pachet`.
    const FBU: &str = "`--faza-bucati` sta doar la sfarsitul randului, imediat dupa `--ferestre-pachet`, si cere `--pasi-513 N --punct-513 M --rata-kronos --start-pachet` in rand, fara `--ecran-ab`";
    let fbu = wlast > start && words[wlast - 1] == "--faza-bucati";
    let patch_words = words[start..].iter().filter(|w| **w == "--faza-bucati").count();
    if patch_words > 0 && (!fbu || eab || patch_words > 1 || !["--ferestre-pachet", "--start-pachet", "--rata-kronos", "--punct-513"].iter().all(|w| words.contains(w))) {
        return Some(String::from(FBU));
    }
    let wlast = if fbu { wlast - 1 } else { wlast };
    let fpk = wlast > start && words[wlast - 1] == "--ferestre-pachet";
    let wfin = if fpk { wlast - 1 } else { wlast };
    let alot = wfin > start && matches!(words[wfin - 1], "--adunare-loturi" | "--adunare-loturi-4" | "--adunare-loturi-8");
    let wall = if alot { wfin - 1 } else { wfin };
    let spk = wall > start && words[wall - 1] == "--start-pachet";
    let wend0 = if spk { wall - 1 } else { wall };
    let rata = wend0 > start && words[wend0 - 1] == "--rata-kronos";
    let wend = if rata { wend0 - 1 } else { wend0 };
    let punct = wend >= start + 2 && words[wend - 2] == "--punct-513";
    let end = if punct { wend - 2 } else { wend };
    // P6-410: `--norme-grupuri` = the very last word, `--pasi-513 N` right before it.
    let norme = end > start && words[end - 1] == "--norme-grupuri";
    let end = if norme { end - 1 } else { end };
    // P6-409: `--pasi-513 N` = the very last two words, `--lot-513 N` right before them.
    let pasi = end >= start + 2 && words[end - 2] == "--pasi-513";
    let pasi_n = if pasi { words[end - 1].parse::<usize>().ok() } else { None };
    let end = if pasi { end - 2 } else { end };
    let lot = end >= start + 2 && words[end - 2] == "--lot-513";
    let end = if lot { end - 2 } else { end };
    let rank = |w: &str| BOARD_OPTIONS.iter().position(|x| x.trim() == w);
    // P6-437 (CI 666 red, `ghpush`): a word that may stand only at the very end, found before it (e.g. `--start-pachet
    // --rata-kronos`), is named first; else the word-by-word walk below stops at `--pasi-513` and names that one.
    for w in &words[start..end] {
        if *w == "--start-pachet" {
            return Some(String::from("`--start-pachet` sta doar la sfarsitul randului (dupa `--pasi-513 N`, `--punct-513 M` sau `--rata-kronos`; doar `--adunare-loturi` dupa el)"));
        }
        if matches!(*w, "--adunare-loturi" | "--adunare-loturi-4" | "--adunare-loturi-8") {
            return Some(String::from("`--adunare-loturi` sta doar la sfarsitul randului (dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos` sau `--start-pachet`; doar `--ferestre-pachet` dupa el)"));
        }
        if *w == "--ferestre-pachet" {
            return Some(String::from("`--ferestre-pachet` sta doar la sfarsitul randului (ultimul cuvant, dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos`, `--start-pachet` sau `--adunare-loturi`), fara `--date-reale`"));
        }
        if *w == "--ecran-ab" {
            return Some(String::from("`--ecran-ab` sta doar la sfarsitul randului (ultimul cuvant al unei rulari lungi, dupa `--pasi-513 N` si cuvintele de dupa el)"));
        }
    }
    for k in start..end {
        if !refused(k + 1) {
            continue;
        }
        let w = words[k];
        if w == "--lot-513" {
            return Some(String::from("`--lot-513 N` sta doar la sfarsitul randului (ultimele doua cuvinte, inaintea lui `--pasi-513 N`), cu N intre 1 si 16"));
        }
        if w == "--norme-grupuri" {
            return Some(String::from("`--norme-grupuri` sta doar la sfarsitul randului (ultimul cuvant, imediat dupa `--pasi-513 N`)"));
        }
        if w == "--rata-kronos" {
            return Some(String::from("`--rata-kronos` sta doar la sfarsitul randului (dupa `--pasi-513 N` sau `--punct-513 M`; doar `--start-pachet` dupa el)"));
        }
        if w == "--start-pachet" {
            return Some(String::from("`--start-pachet` sta doar la sfarsitul randului (dupa `--pasi-513 N`, `--punct-513 M` sau `--rata-kronos`; doar `--adunare-loturi` dupa el)"));
        }
        if matches!(w, "--adunare-loturi" | "--adunare-loturi-4" | "--adunare-loturi-8") {
            return Some(String::from("`--adunare-loturi` sta doar la sfarsitul randului (dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos` sau `--start-pachet`; doar `--ferestre-pachet` dupa el)"));
        }
        if w == "--ferestre-pachet" {
            return Some(String::from("`--ferestre-pachet` sta doar la sfarsitul randului (ultimul cuvant, dupa `--pasi-513 N`, `--punct-513 M`, `--rata-kronos`, `--start-pachet` sau `--adunare-loturi`), fara `--date-reale`"));
        }
        if w == "--punct-513" {
            return Some(String::from("`--punct-513 M` sta doar la sfarsitul randului (ultimele doua cuvinte, imediat dupa `--pasi-513 N`), cu M intre 10 si N"));
        }
        if w == "--pasi-513" {
            return Some(String::from("`--pasi-513 N` sta doar la sfarsitul randului (ultimele doua cuvinte, dupa `--lot-513 N`), cu N intre 10 si 600000"));
        }
        let Some(at) = rank(w) else {
            return Some(format!("`{}` nu e o optiune cunoscuta a lui `test-placa` (cuvantul {} din rand)", w, k + 1));
        };
        let prev = words[k - 1];
        // P6-261: `--date-reale` needs #513's step anywhere before it, not one option right before it.
        if w == DATE_REALE.trim() && !words[start..k].contains(&TRAIN_513.trim()) {
            return Some(String::from("`--date-reale` cere `--antrenare-513` in rand (si `--antrenare-mini --vram` inainte)"));
        }
        // P6-291: `--viteza-513` needs #513's step and the thermal watch anywhere before it.
        if w == VITEZA_513.trim() && (!words[start..k].contains(&TRAIN_513.trim()) || !words[start..k].contains(&TABLOU_VITEZA.trim())) {
            return Some(String::from("`--viteza-513` cere `--tablou-viteza` (ceasul termic) si `--antrenare-513` in rand"));
        }
        // P6-298: `--q8-s2-viteza` needs the thermal watch anywhere before it and `--q8-s2` right before it.
        if w == Q8_S2_VITEZA.trim() && (prev != Q8_S2.trim() || !words[start..k].contains(&TABLOU_VITEZA.trim())) {
            return Some(String::from("`--q8-s2-viteza` sta imediat dupa `--q8-s2` si cere `--tablou-viteza` (ceasul termic) in rand"));
        }
        // P6-299: `--q8-s2-invers` right after `--q8-s2` or `--q8-s2-viteza`.
        if w == Q8_S2_INVERS.trim() && prev != Q8_S2.trim() && prev != Q8_S2_VITEZA.trim() {
            return Some(String::from("`--q8-s2-invers` sta imediat dupa `--q8-s2` sau `--q8-s2-viteza`"));
        }
        if words[start..k].contains(&w) {
            return Some(format!("`{}` apare de doua ori", w));
        }
        // An earlier word that comes later in the one order: the usual mistake (os-462 / os-465).
        if let Some(later) = words[start..k].iter().find(|x| rank(x).is_some_and(|r| r > at)) {
            return Some(format!(
                "`{}` e pus prea tarziu: in ordinea optiunilor vine inaintea lui `{}` (muta `{}` inaintea lui `{}`)",
                w, later, w, later
            ));
        }
        return Some(format!("`{}` nu poate sta dupa `{}` (vezi forma corecta: ce optiune o cere imediat inainte)", w, prev));
    }
    if lot && refused(end + 2) {
        return Some(String::from("`--lot-513 N` cere `--antrenare-513` in rand si N intre 1 si 16"));
    }
    if norme && punct {
        return Some(String::from("`--norme-grupuri` si `--punct-513 M` nu merg in acelasi rand"));
    }
    if rata && norme {
        return Some(String::from("`--rata-kronos` si `--norme-grupuri` nu merg in acelasi rand"));
    }
    if fpk && norme {
        return Some(String::from("`--ferestre-pachet` si `--norme-grupuri` nu merg in acelasi rand"));
    }
    if fpk && !pasi {
        return Some(String::from("`--ferestre-pachet` cere `--pasi-513 N` inainte (si `--antrenare-513` in rand)"));
    }
    if fpk && words[start..end].contains(&DATE_REALE.trim()) {
        return Some(String::from("`--ferestre-pachet` si `--date-reale` nu merg in acelasi rand (ferestrele pachetului iau locul tragerii S141)"));
    }
    if alot && norme {
        return Some(String::from("`--adunare-loturi` si `--norme-grupuri` nu merg in acelasi rand"));
    }
    if alot && !pasi {
        return Some(String::from("`--adunare-loturi` cere `--pasi-513 N` inainte (si `--pas-q8-adunare-2` in rand)"));
    }
    if alot && !words[start..end].contains(&"--pas-q8-adunare-2") {
        return Some(String::from("`--adunare-loturi` cere `--pas-q8-adunare-2` in rand (adunarea N = 2; fiecare micro-lot cu lotul lui)"));
    }
    if spk && norme {
        return Some(String::from("`--start-pachet` si `--norme-grupuri` nu merg in acelasi rand"));
    }
    if spk && !pasi {
        return Some(String::from("`--start-pachet` cere `--pasi-513 N` inainte (eventual cu `--punct-513 M` si `--rata-kronos` intre ele; si `--antrenare-513` in rand)"));
    }
    if rata && !pasi {
        return Some(String::from("`--rata-kronos` cere `--pasi-513 N` (sau `--pasi-513 N --punct-513 M`) imediat inainte (si `--antrenare-513` in rand)"));
    }
    if norme && !pasi {
        return Some(String::from("`--norme-grupuri` cere `--pasi-513 N` imediat inainte (si `--antrenare-513` in rand)"));
    }
    if punct && !pasi {
        return Some(String::from("`--punct-513 M` cere `--pasi-513 N` imediat inainte (si `--antrenare-513` in rand)"));
    }
    if punct {
        return Some(String::from("`--punct-513 M` cere M intre 10 si N (N = numarul de la `--pasi-513 N`)"));
    }
    if pasi && pasi_n.is_some_and(|n| n > TRAIN_513_STEPS_NO_CKPT_MAX && n <= TRAIN_513_STEPS_MAX) {
        return Some(String::from("peste 26000 de pasi randul cere si punctele de control: `--pasi-513 N --punct-513 M` (P6-426)"));
    }
    if pasi {
        return Some(String::from("`--pasi-513 N` cere `--antrenare-513` in rand si N intre 10 si 600000 (peste 26000 doar cu `--punct-513 M`)"));
    }
    if lot {
        return Some(String::from("`--lot-513 N` cere `--antrenare-513` in rand si N intre 1 si 16"));
    }
    Some(String::from("randul intreg nu se potriveste cu forma corecta"))
}

/// P6-96 (C-143 point 3): `gpu recupereaza` brought the card back when its last check says the I6 pre-check passes again
/// (WPR2 down, read after the program — or it was never raised). Anything else = a cold start is needed.
pub fn recovery_passed(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains("pregatirea I6 trece din nou"))
}

/// P6-251: the words of Adrian's decision line that let `--viteza-1800` hold the max-speed request 1 800 s.
pub const PHRASE_1800: &str = "viteza maxima 1800 s aprobata";

/// P6-251: a decision line (a list item) of DECIZII.md with [`PHRASE_1800`] (a heading or a quote does not count).
pub fn long_boost_found(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("- ") && l.contains(PHRASE_1800))
}

/// Key b: a decision line (a list item) of DECIZII.md with the exact words.
pub fn decision_found(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("- ") && l.contains(PHRASE))
}

fn state_path() -> String {
    format!("{}/ciclu.txt", hubcmd::dir())
}

fn permit_path() -> String {
    format!("{}/permite-test-placa", hubcmd::dir())
}

pub fn parse_state(text: &str) -> Option<State> {
    let (mut phase, mut id, mut tag, mut i9, mut row, mut started) = (None, None, None, String::from(I9_DEFAULT), None, None);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "faza" => {
                phase = match v {
                    "actualizare" => Some(Phase::Update),
                    "test" => Some(Phase::Test),
                    "test-pornit" => Some(Phase::TestStarted),
                    _ => None,
                }
            }
            "comanda" => id = Some(String::from(v)),
            "versiune" => tag = Some(String::from(v)),
            "i9" if i9_ok(v) => i9 = String::from(v),
            // P6-453: a queue row may also be a line of the automatic list (`coada::row_kind`, checked again here).
            // P6-549: or a whole list, kept next to it on the stick (`lista <sha256>`).
            "rand" if super::coada_lista::stored_word(v).is_some() || super::coada::row_kind(v).is_ok() => row = Some(String::from(v)),
            "inceput" => started = v.parse::<u64>().ok(),
            _ => {}
        }
    }
    Some(State { phase: phase?, id: id?, tag: tag?, i9, row, started })
}

fn read_state() -> Option<State> {
    let bytes = fs::read_all(&state_path()).ok()?;
    parse_state(&String::from_utf8_lossy(&bytes))
}

/// The text of `ciclu.txt` (P6-351: `rand=` only for a queue cycle).
fn state_text(s: &State) -> String {
    let mut text = format!("faza={}\ncomanda={}\nversiune={}\ni9={}\n", s.phase.name(), s.id, s.tag, s.i9);
    if let Some(r) = &s.row {
        text.push_str(&format!("rand={}\n", r));
    }
    if let Some(t) = s.started {
        text.push_str(&format!("inceput={}\n", t));
    }
    text
}

fn write_state(s: &State) -> Result<(), String> {
    let p = state_path();
    let text = state_text(s);
    let _ = fs::remove(&p);
    fs::create(&p, Kind::File).map_err(|e| format!("{}: {}", p, e.message()))?;
    fs::write(&p, 0, text.as_bytes()).map_err(|e| format!("{}: {}", p, e.message()))?;
    fs::flush(&p).map_err(|e| format!("{}: {}", p, e.message()))
}

fn clear_state() {
    let p = state_path();
    let _ = fs::remove(&p);
    let _ = fs::flush(hubcmd::dir());
}

/// Both keys, the command's form and no other cycle in progress. `Ok` = the release's name and the I9.
pub fn gate(command: &str) -> Result<(String, String), String> {
    let target = target(command).map_err(String::from)?;
    keys()?;
    if let Some(s) = read_state() {
        return Err(format!("un ciclu e deja in lucru ({} pentru {}, faza {})", s.id, s.tag, s.phase.name()));
    }
    Ok(target)
}

/// Adrian's two keys: (a) the file on the stick, (b) the decision line in the hub's DECIZII.md (read now, over the network).
pub fn keys() -> Result<(), String> {
    if fs::kind(&permit_path()).is_err() {
        return Err(format!(
            "ciclul de test e DEZACTIVAT: lipseste {} (il pune doar Adrian pe stick) si o decizie a lui in DECIZII.md cu `{}`",
            permit_path(),
            PHRASE
        ));
    }
    if !crate::net::wait_ready(30_000) {
        return Err(String::from("reteaua nu are adresa: decizia lui Adrian din DECIZII.md nu se poate verifica; nimic scris in placa"));
    }
    let local = format!("{}/decizii.md", hubcmd::dir());
    let got = match crate::proc::spawn_path("/bin/gh-ia", &["gh-ia", "--hub-ia", "DECIZII.md", &local]) {
        Ok(id) => crate::proc::wait(id),
        Err(e) => return Err(format!("/bin/gh-ia nu porneste ({}): nu pot verifica decizia lui Adrian", e.message())),
    };
    if got != 0 {
        return Err(String::from("DECIZII.md nu s-a putut lua din hub: nu pot verifica decizia lui Adrian"));
    }
    let text = String::from_utf8_lossy(&fs::read_all(&local).unwrap_or_default()).into_owned();
    if !decision_found(&text) {
        return Err(format!(
            "ciclul de test e DEZACTIVAT: in DECIZII.md din hub nu e nicio decizie cu `{}` (regula de azi: scrieri pe placa doar cu Adrian de fata)",
            PHRASE
        ));
    }
    Ok(())
}

/// Runs a program and returns (exit code, what it printed).
fn run_program(path: &str, args: &[&str]) -> (i64, String) {
    super::program_capture_begin();
    let code = match crate::proc::spawn_path(path, args) {
        Ok(id) => crate::proc::wait(id),
        Err(e) => {
            let _ = super::program_capture_end();
            return (-1, format!("{} nu porneste: {}\n", path, e.message()));
        }
    };
    (code, super::program_capture_end())
}

fn on_trial() -> bool {
    fs::read_all(&format!("{}/boot/incercare.txt", STICK)).is_ok()
}

/// Step 1, from the hub command (both keys already checked): the update. Returns the answer's text; when a new version
/// was put in place the machine restarts into it and this never returns.
pub fn start(id: &str, tag: &str, i9: &str) -> String {
    begin(State { phase: Phase::Update, id: String::from(id), tag: String::from(tag), i9: String::from(i9), row: None, started: rtc_secs() })
}

/// P6-351 step 3: a cycle for one row of the OS's hub queue (`coada::round`, both keys checked, `PORNIT` already in the
/// hub): the same update / restart / test as `start`, with the queue's `test-placa …` row in place of the I9.
pub fn start_row(id: &str, tag: &str, row: &str) -> String {
    begin(State { phase: Phase::Update, id: String::from(id), tag: String::from(tag), i9: String::from(I9_DEFAULT), row: Some(String::from(row)), started: rtc_secs() })
}

/// P6-584 (C-206 p. 4): the id of an update asked through the bridge (`actualizeaza`). Its cycle is the queue's `actualizare`
/// row (signed only, nothing run, the card untouched), but its end goes into the bridge's journal, not into the hub.
pub const BRIDGE_ID: &str = "punte";

/// P6-584: the bridge's `actualizeaza` (every check done by `net::punte`): the signed release `tag` on the disk the OS
/// started from, then a restart into it. Returns the text when nothing was put in place (it never returns otherwise).
pub fn start_bridge(tag: &str) -> String {
    begin(State {
        phase: Phase::Update,
        id: String::from(BRIDGE_ID),
        tag: String::from(tag),
        i9: String::from(I9_DEFAULT),
        row: Some(String::from(super::coada::UPDATE_ROW)),
        started: rtc_secs(),
    })
}

fn begin(mut s: State) -> String {
    let (id, tag) = (s.id.clone(), s.tag.clone());
    let (id, tag) = (id.as_str(), tag.as_str());
    if let Err(e) = write_state(&s) {
        return format!("CICLU OPRIT inainte de actualizare: starea nu se poate scrie ({}); nimic schimbat\n", e);
    }
    auto::say(&format!("ciclu-test {}: {}: actualizez la {}\n", id, auto::now_text(), tag));
    // P6-550: an older return must not be read as this one's; the `actualizare` row takes only a signed release.
    crate::revenire::forget_return(STICK);
    let only_signed = s.row.as_deref() == Some(super::coada::UPDATE_ROW);
    let args: &[&str] = if only_signed { &["actualizeaza", "--semnat", "--versiune", tag] } else { &["actualizeaza", "--versiune", tag] };
    let (code, printed) = run_program("/bin/actualizeaza", args);
    let mut text = format!("== ciclu-test {} ==\n-- {} (codul {})\n{}", tag, args.join(" "), code, printed);
    if code != 0 {
        clear_state();
        text.push_str("\nCICLU OPRIT la actualizare: versiunea de pe stick a ramas cea veche; nicio scriere in placa\n");
        return text;
    }
    s.phase = Phase::Test;
    if let Err(e) = write_state(&s) {
        clear_state();
        text.push_str(&format!("\nCICLU OPRIT: starea nu se poate scrie ({}); testul nu porneste\n", e));
        return text;
    }
    // P6-550: the row asks for the version to RUN, also when it is already on the stick but another one was started.
    if on_trial() || (only_signed && crate::versiune::restart_needed().is_some()) {
        text.push_str(&format!("\nversiunea {} e pe stick; repornesc in ea; testul si raportul vin dupa repornire, in acelasi fisier\n", tag));
        if s.row.is_none() {
            let o = hubcmd::Order { id: String::from(id), command: command_of(&s) };
            let _ = hubcmd::send_answer(&o, &text, None);
        }
        if s.id == BRIDGE_ID {
            crate::net::punte::note_from_list(&format!("actualizeaza {}: pusa pe disc si verificata; repornesc in ea (neconfirmata = revin singur la cea veche)", tag));
        }
        crate::info!("ciclu-test {}: versiunea {} pusa; repornesc", id, tag);
        crate::sched::sleep_ms(1000);
        crate::power::reboot(None);
    }
    text.push_str(&format!("\nstick-ul are deja {}: testul porneste acum\n", tag));
    text.push_str(&test(&mut s));
    text
}

/// P6-549: the end of a queue row that ran without a restart (or of a list found ended at boot): the same as after a
/// restart — the watchdog's feeding stops, the report goes to the hub, then GATA / ESUAT in the queue's state.
pub fn finish_row(id: &str, tag: &str, row: &str, body: &str) {
    let s = State { phase: Phase::TestStarted, id: String::from(id), tag: String::from(tag), i9: String::from(I9_DEFAULT), row: Some(String::from(row)), started: None };
    report(&s, body, None);
}

/// P6-549: whether `need` more board tests fit in this power-on (nothing taken). `Err((why, cold))`: `cold` = the board is
/// stuck, so a restart alone is not known to help.
pub fn slots_for(need: usize) -> Result<(), (String, bool)> {
    use core::sync::atomic::Ordering;
    if need == 0 {
        return Ok(());
    }
    let stuck = BOARD_STUCK.lock().clone();
    slot_decision(BOARD_RUNS.load(Ordering::SeqCst) + need - 1, stuck.as_deref()).map(|_| ()).map_err(|why| (why, stuck.is_some()))
}

/// P6-584: the last line of a cycle's text that says something (its end), cut to one journal line.
pub fn last_line(body: &str) -> String {
    let l = body.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("fara capat");
    l.chars().take(300).map(|c| if c == '\u{b7}' { '-' } else { c }).collect()
}

/// The hub command a cycle answers (the same words Adrian's command had).
fn command_of(s: &State) -> String {
    if s.id == BRIDGE_ID {
        return format!("punte: actualizeaza {}", s.tag);
    }
    if let Some(r) = &s.row {
        return format!("coada {}: {} ({})", s.id, r, s.tag);
    }
    if s.i9 == I9_DEFAULT {
        format!("ciclu-test {}", s.tag)
    } else {
        format!("ciclu-test {} --i9 {}", s.tag, s.i9)
    }
}

/// P6-550 (C-203 point 3): the end of an `actualizare` row: nothing is run, the card is not touched.
fn update_end(s: &State) -> String {
    clear_state();
    match crate::revenire::updated(STICK, &s.tag) {
        Ok(what) => format!("CICLU GATA ({}): {}\n", s.tag, what),
        Err(why) => format!("CICLU ESUAT: actualizarea: {}; nicio scriere in placa\n", why),
    }
}

/// Step 3: the card back to its start state, then the chain without `DA` (both keys were checked when the command came).
fn test(s: &mut State) -> String {
    if s.row.as_deref() == Some(super::coada::UPDATE_ROW) {
        return update_end(s);
    }
    s.phase = Phase::TestStarted;
    if let Err(e) = write_state(s) {
        clear_state();
        return format!("CICLU OPRIT: starea nu se poate scrie ({}); nimic scris in placa\n", e);
    }
    // P6-549 (C-203): a whole list: from here on it is the automatic list's (its own marker, resume and end on the stick).
    if let Some(sha) = s.row.as_deref().and_then(super::coada_lista::stored_word) {
        crate::info!("ciclu-test {}: lista cozii pe {}", s.id, s.tag);
        clear_state();
        return super::coada_lista::run(&s.id, &s.tag, sha);
    }
    // P6-453 (PLAN-OS 3.1): a queue row that is a line of the automatic list runs as the list runs it (no board slot).
    if let Some(r) = s.row.clone() {
        if super::coada::row_kind(&r) == Ok(super::coada::RowKind::List) {
            crate::info!("ciclu-test {}: randul listei pe {}: {}", s.id, s.tag, r);
            let full = match super::coada_lista::with_last_model(&r) {
                Ok(full) => full,
                Err(why) => {
                    clear_state();
                    return format!("CICLU OPRIT: {}; nimic rulat\n", why);
                }
            };
            let (text, ms) = list_row(&full);
            clear_state();
            return format!("{}\nCICLU GATA ({}): randul listei `{}` rulat pana la capat in {} ms (ce a spus e mai sus)\n", text, s.tag, r, ms);
        }
    }
    crate::info!("ciclu-test {}: testul pe placa ({}, I9 {}): gpu recupereaza, apoi lantul (fara DA: cheile ciclului sunt puse)", s.id, s.tag, s.i9);
    let nth = match board_slot() {
        Ok(n) => n,
        Err(why) => {
            clear_state();
            return format!("CICLU OPRIT: {}; nimic scris in placa\n", why);
        }
    };
    // P6-351 step 3: a queue cycle tests its own row (the same rules as `auto/teste.txt`, checked again here).
    let i9 = match &s.row {
        None if s.id.starts_with("Q-") => {
            clear_state();
            return String::from("CICLU OPRIT: ciclul cozii si-a pierdut randul (ciclu.txt); nimic scris in placa\n");
        }
        None => s.i9.clone(),
        Some(r) => match board_command(r) {
            Some(Ok(i9)) => i9,
            _ => {
                clear_state();
                return format!("CICLU OPRIT: randul cozii nu mai trece verificarea ({}); nimic scris in placa\n", r);
            }
        },
    };
    let (text, result) = board_test(&i9, nth);
    board_finished(&result);
    clear_state();
    format!("{}\nCICLU GATA ({}): {}\n", text, s.tag, result)
}

/// P6-453: one allowed line of the automatic list, run and captured as `auto::run_if_present` runs it. (text, ms)
fn list_row(cmd: &str) -> (String, u64) {
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    super::emit_capture_begin();
    super::program_capture_begin();
    super::dispatch(cmd);
    let mut text = super::emit_capture_end();
    text.push_str(&super::program_capture_end());
    let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
    crate::print!("{}", text);
    crate::serial_print!("{}", text);
    (format!("-- {}\n{}", cmd, text), ms)
}

/// P6-96: the board test of a cycle (from the hub or from the automatic list; both keys already checked): `gpu recupereaza`;
/// a cold start is needed when it does not bring the card back (no second try); else the chain with `i9` and — when #513
/// is on the stick — `kronos --gpu --n 16 Buna ziua` at its I14 (one chain). Returns (the whole text, the result line).
/// P6-106 (C-147 point 4): the cycle's `kp toate`, `kc` and `kp ln1` against `os-313` (20 Nov 08:07, no boost:
/// 22 968 us per token, 9 165 MB/s, 2 260 us), from the gpu journal of this test (`PerfGain::compare`).
fn speed_comparison() -> String {
    use nvidia_ga104::kronos_perf::{copy_rows, parse_journal, rows, PerfGain};
    let Some(path) = crate::drivers::gpu_i6::last_journal() else {
        return String::from("\n-- viteza fata de os-313: fara gpu-jurnal\n");
    };
    let now = String::from_utf8_lossy(&fs::read_all(&path).unwrap_or_default()).into_owned();
    let row = |n: &str, v: u32| format!("valoare {} = {:#010x}\n", n, v);
    let os313 = [
        row(rows::TOKENS, 16),
        row(rows::TOTAL, 22_968),
        row("kp ln1 simbol (us)", 2_260),
        row(copy_rows::KIB, 65_536),
        row(copy_rows::COPY_MB, 9_165),
    ]
    .concat();
    let g = PerfGain::compare(&parse_journal(&os313), &parse_journal(&now));
    let f = |what: &str, x: Option<(u32, u32, u32)>| match x {
        Some((b, a, r)) => format!("{}: os-313 {} -> acum {} ({} la mie)\n", what, b, a, r),
        None => format!("{}: necitit (randul lipseste din jurnal)\n", what),
    };
    format!(
        "\n-- viteza fata de os-313 (fara cerere de viteza; jurnalul {})\n{}{}{}",
        path,
        f("timpul placii pe simbol (us, kp toate)", g.token_us),
        f("copierea VRAM (MB/s, kc)", g.copy_mb_s),
        f("ln1 pe simbol (us, legat de ceasuri)", g.ln1_us)
    )
}

/// P6-122 (C-158 point 3, cyber-gpu note C-157_P4): #651's figures from the gpu journal of this test, next to what
/// Cyber-GPU expects (DEDUS): ~5.1-5.6 ms per token without the check (~180-195 tokens/s); far above ~6 ms = something
/// does not scale with the layers as expected.
fn k651_comparison() -> String {
    let Some(path) = crate::drivers::gpu_i6::last_journal() else {
        return String::from("\n-- #651: fara gpu-jurnal\n");
    };
    let now = String::from_utf8_lossy(&fs::read_all(&path).unwrap_or_default()).into_owned();
    k651_block(&path, &now)
}

fn k651_block(path: &str, journal: &str) -> String {
    let v = |n: &str| journal_value(journal, n);
    let token = match v("kt median simbol fara verificare (us)") {
        Some(us) => format!(
            "{} us ({}; asteptat ~5 100-5 600 us)",
            us,
            if us <= 6_000 { "in asteptari" } else { "PESTE ~6 ms -> de vazut de Cyber-GPU" }
        ),
        None => String::from("necitit (randul lipseste din jurnal)"),
    };
    let x100 = |x: u32| format!("{}.{:02}", x / 100, x % 100);
    let host = v("kv simboluri pe secunda x100 (procesor)").map_or(String::from("necitit"), x100);
    let driver = v("kt median driver (us)").map_or(String::from("?"), |w| format!("{}", w));
    let print = v("kt amprenta logit-urilor (FNV-1a, toate pozitiile)").map_or(String::from("?"), |w| format!("{:#010x}", w));
    format!(
        "\n-- Kronos #651 (jurnalul {})\nsimbolul fara verificare (kt median): {}\ndriverul pe simbol (kt median): {} us; simboluri/s cu driverul: {}\namprenta logit-urilor (prima la #651, pentru testele urmatoare): {}\n(asteptat de Cyber-GPU: VRAM ~270 MiB, urcarea in 25 de bucati, 172 de lansari pe simbol cu LayerNorm nou; simbolurile = cele ale procesorului)\n",
        path, token, driver, host, print
    )
}

/// P6-107 (C-154 point 3): the os-322 figures (20 Nov 15:31, `gpu-jurnal-017.txt` + `ciclu-auto-20261120-1531.txt`):
/// kt driver 3 081 us, kt token without the check 5 802 us, 94.84 tokens/s with the driver (`kv … (procesor)`), the
/// worst deviation 1.6212463e-5 (f32 bits 0x37880000) and the 16 tokens.
const OS322_DRIVER_US: u32 = 3_081;
const OS322_TOKEN_US: u32 = 5_802;
const OS322_HOST_X100: u32 = 9_484;
const OS322_WORST_BITS: u32 = 0x3788_0000;
const OS322_TOKENS: &str = "[44, 10, 73, 2524, 10766, 1438, 1505, 1428, 1765, 99, 1547, 3644, 44, 10, 15879, 1505]";

/// P6-107: the block "viteza fata de os-322" from the gpu journal of this test and the cycle's text so far.
fn diet_comparison(text: &str) -> String {
    let Some(path) = crate::drivers::gpu_i6::last_journal() else {
        return String::from("\n-- viteza fata de os-322: fara gpu-jurnal\n");
    };
    let now = String::from_utf8_lossy(&fs::read_all(&path).unwrap_or_default()).into_owned();
    diet_block(&path, &now, text)
}

/// The last value of the journal row `name` (`None`: missing, or u32::MAX = not measured).
fn journal_value(journal: &str, name: &str) -> Option<u32> {
    journal
        .lines()
        .filter_map(nvidia_ga104::kronos_perf::value_row)
        .filter(|(n, _)| *n == name)
        .map(|(_, v)| v)
        .last()
        .filter(|&v| v != u32::MAX)
}

fn diet_block(path: &str, journal: &str, text: &str) -> String {
    let v = |n: &str| journal_value(journal, n);
    let us = |what: &str, before: u32, now: Option<u32>| match now {
        Some(a) => format!("{}: os-322 {} -> acum {} ({} la mie)\n", what, before, a, u64::from(a) * 1000 / u64::from(before.max(1))),
        None => format!("{}: necitit (randul lipseste din jurnal)\n", what),
    };
    let x100 = |x: u32| format!("{}.{:02}", x / 100, x % 100);
    let host = match v("kv simboluri pe secunda x100 (procesor)") {
        Some(a) => format!("simboluri/s cu driverul: os-322 {} -> acum {}\n", x100(OS322_HOST_X100), x100(a)),
        None => String::from("simboluri/s cu driverul: necitit\n"),
    };
    let diet = match v("kt dieta (0/1)") {
        Some(1) => "pornita",
        Some(_) => "OPRITA (testul nu a folosit dieta)",
        None => "necitita (randul lipseste)",
    };
    let words = v("kt cuvinte VRAM pe simbol (median)").map_or(String::from("?"), |w| format!("{}", w));
    let read = v("kt median citirea logit-urilor (us)").map_or(String::from("?"), |w| format!("{}", w));
    let argmax = v("kt median argmax (us)").map_or(String::from("?"), |w| format!("{}", w));
    let tokens = text.lines().find(|l| l.contains("kronos: simboluri generate: ")).and_then(|l| l.split("simboluri generate: ").nth(1)).map(str::trim);
    let same_tokens = tokens == Some(OS322_TOKENS);
    // P6-135 (cyber-gpu note C-157_P2i, point 3): the bit-for-bit question is asked against the reference print of the
    // list that ran last (each kind of list adds in its own order, so os-322's bits are only the plain list's).
    let kind = v(crate::drivers::gpu_i14::KT_LIST);
    let print_now = v("kt amprenta logit-urilor (FNV-1a, toate pozitiile)");
    let list_ref = match kind {
        Some(6) | Some(7) => Some(("lipita-ln-32", REF_PRINT_LN32)),
        Some(3) | Some(4) => Some(("lipita-ln", REF_PRINT_LN_NEW)),
        Some(1) | Some(2) => Some(("lista lipita", REF_PRINT_LN_OLD)),
        _ => None,
    };
    let bits_question = match list_ref {
        Some((name, _)) => format!("cu referinta listei care a rulat ({})", name),
        None => String::from("cu os-322"),
    };
    let bits = match (list_ref, print_now) {
        (Some((_, want)), Some(w)) => format!(
            "{}: amprenta {:#010x}, referinta {:#010x}; simbolurile {} fata de os-322",
            if w == want { "DA" } else { "NU -> de vazut de Cyber-GPU" },
            w,
            want,
            if same_tokens { "aceleasi" } else { "DIFERITE" }
        ),
        (Some(_), None) => String::from("necitit (amprenta lipseste din jurnal)"),
        (None, _) => match v("kt abaterea maxima a logit-urilor (f32, biti)") {
        Some(b) if b == OS322_WORST_BITS && same_tokens => format!(
            "DA, dupa cat se poate vedea: abaterea maxima fata de procesor {:#010x} = exact cea din os-322 si aceleasi 16 simboluri (os-322 nu a scris amprenta tuturor logit-urilor)",
            b
        ),
        Some(b) => format!(
            "NU: abaterea maxima {:#010x} (os-322 {:#010x}), simbolurile {} -> de vazut de Cyber-GPU",
            b,
            OS322_WORST_BITS,
            if same_tokens { "aceleasi" } else { "DIFERITE" }
        ),
        None => String::from("necitit (randul lipseste din jurnal)"),
        },
    };
    // P6-126: without the copy the logits are not read: no deviation, no print (they are in the runs with the copy).
    let top = v(crate::drivers::gpu_i14::KT_TOP_ON) == Some(1);
    let bits = if top { String::from("nu se poate spune: argmax fara copie (logit-urile nu se citesc; simbolurile placii = procesorului, vezi randul kt argmax fara copie)") } else { bits };
    let print_v = if top { None } else { v("kt amprenta logit-urilor (FNV-1a, toate pozitiile)") };
    let print = if top { String::from("- (argmax fara copie)") } else { print_v.map_or(String::from("?"), |w| format!("{:#010x}", w)) };
    // P6-120 (cyber-gpu note C-157_P2d, point 1): the print against the reference of the same kind of LayerNorm (the
    // last run's list: 3 = the old one then the new one, 4 = the new one alone).
    let reference = match v(crate::drivers::gpu_i14::KT_LIST) {
        // P6-124: 5 = the glued list then quarters; quarters have no reference print yet (this is the first).
        Some(5) => {
            let last = if text.contains("kt rularile:") { "ultima rulare = " } else { "" };
            format!("amprenta fata de referinta: {}lista lipita pe sferturi (lipita-32): fara referinta inca (aceasta e prima; abaterea fata de lista lipita e in randul kt sferturi)\n", last)
        }
        Some(_) if top => String::from("amprenta fata de referinta: fara amprenta in aceasta rulare (argmax fara copie: logit-urile raman pe placa)\n"),
        // P6-128: 6 = `lipita-ln` then `lipita-ln-32`; P6-135: 7 = `lipita-ln-32` alone; its reference is the cycle of
        // 22 Nov 10:06 (note C-157_P2i, point 1).
        Some(k) => {
            let (what, want) = match k {
                6 | 7 => ("lipita-ln-32", REF_PRINT_LN32),
                3 | 4 => ("LayerNorm nou", REF_PRINT_LN_NEW),
                _ => ("LayerNorm vechi", REF_PRINT_LN_OLD),
            };
            let last = if text.contains("kt rularile:") { "ultima rulare = " } else { "" };
            match print_v {
                Some(w) => format!("amprenta fata de referinta: {}{} (referinta {:#010x}): {}\n", last, what, want, if w == want { "ACEEASI" } else { "ALTA -> de vazut de Cyber-GPU" }),
                None => format!("amprenta fata de referinta: necitita ({} {:#010x})\n", what, want),
            }
        }
        None => String::from("amprenta fata de referinta: felul listei necitit (randul kt lista lipseste)\n"),
    };
    // P6-120 (note C-157_P2d, point 2): with two runs, which rows cover which.
    let runs_note = if text.contains("kt rularile:") {
        "atentie, doua rulari pe acelasi text: simboluri/s cu driverul = ambele rulari; driverul si simbolul (randurile kt), cuvintele VRAM, citirea, argmax si amprenta = ultima rulare\n"
    } else {
        ""
    };
    format!(
        "\n-- viteza fata de os-322 (dieta driverului {}; jurnalul {})\n{}{}{}cuvinte VRAM pe simbol (median): {}; citirea logit-urilor {} us, argmax {} us (median)\nlogit-urile identice bit cu bit {}? {}\namprenta logit-urilor de acum (pentru testele urmatoare): {}\n{}{}",
        diet,
        path,
        us("driverul pe simbol (us, kt median driver)", OS322_DRIVER_US, v("kt median driver (us)")),
        us("simbolul fara verificare (us, kt)", OS322_TOKEN_US, v("kt median simbol fara verificare (us)")),
        host,
        words,
        read,
        argmax,
        bits_question,
        bits,
        print,
        reference,
        runs_note
    )
}

/// P6-120 (cyber-gpu note C-157_P2d, point 1): #513's logit print on the board with the old LayerNorm (os-328 … os-335)
/// and with the new one (os-331, `layernorm256`).
const REF_PRINT_LN_OLD: u32 = 0xda9a_e084;
const REF_PRINT_LN_NEW: u32 = 0x46a0_7914;
/// P6-135 (cyber-gpu note C-157_P2i, point 1): #513's logit print with `lipita-ln-32` (cycle 22 Nov 10:06, os-346).
const REF_PRINT_LN32: u32 = 0x6c85_01f0;

/// Suffix of the I9 text from `board_command` when the FLR trial is asked (`test-placa … --flr-proba`).
pub const FLR_PROBA: &str = " --flr-proba";

/// P6-105: suffix of the I9 text when the dashboard is asked (`test-placa … --tablou`, always last).
pub const TABLOU: &str = " --tablou";
/// P6-142 (C-157 point 5): in place of `--tablou`: the dashboard started before the max-speed request, read before it,
/// 1 s after it and at the end, every read through the thermal watch.
pub const TABLOU_VITEZA: &str = " --tablou-viteza";
/// P6-251 (C-157, PREDARE Cyber-GPU P2zzm, `b0810e3`): the cycle's max-speed request held for 1 800 s instead of the
/// default 600 (`BoostPlan { duration_s: 1800, .. }`), so the long `--mm-tc-dxdw` probe (~1 150 s) stays inside the
/// window; right after `--tablou` / `--tablou-viteza` or first. Only the duration changes (the same request, cleared at the end).
pub const VITEZA_1800: &str = " --viteza-1800";
/// P6-251: the duration of that longer request (s).
pub const BOOST_LONG_S: u32 = 1800;

/// P6-338 (C-173 3a, cyber-gpu note `C-173_3a_proba-gol.md`, `69c93fe`): suffix of the I9 text when the gap probe runs
/// right after `i10-cost-lansare` — the same `add64` QMD, 4 series × 64 launches in one submission (nothing / the step's
/// full cache invalidation / global data only / nothing), `kl gol …` rows. Nothing new for the board, never in the step;
/// right after `--tablou` / `--tablou-viteza` / `--viteza-1800` or first (`test-placa --tablou-viteza --proba-gol-lansari`).
pub const GAP_PROBE: &str = " --proba-gol-lansari";

/// P6-110: suffix of the I9 text when P3's glued list is asked (`test-placa … --lipit`, always last).
pub const LIPIT: &str = " --lipit";

/// P6-112: suffix of the I9 text when the plain list alone is asked (`test-placa … --simplu`, always last).
pub const SIMPLU: &str = " --simplu";

/// P6-114: suffix of the I9 text when the new LayerNorm is asked (`test-placa … --ln-nou`, always last).
pub const LN_NOU: &str = " --ln-nou";

/// P6-120: suffix of the I9 text when the old LayerNorm alone is asked (`test-placa … --ln-vechi`, as in os-329 … os-335).
pub const LN_VECHI: &str = " --ln-vechi";

/// P6-124 (C-155 point 4): suffix of the I9 text when the race on quarters is asked (`test-placa … --sferturi`, in the
/// place of the other list choices).
pub const SFERTURI: &str = " --sferturi";

/// P6-128 (C-157 point 2, note C-157_P2g): suffix of the I9 text when the chosen list `lipita-ln-32` is asked against
/// `lipita-ln` (`test-placa … --ln-32`, in the place of the other list choices).
pub const LN_32: &str = " --ln-32";

/// P6-135 (note C-157_P2i, point 1): suffix of the I9 text when `lipita-ln` alone is asked (`test-placa … --lipita-ln`,
/// the cycle's default from os-336 to os-349; in the place of the other list choices).
pub const LIPITA_LN: &str = " --lipita-ln";

/// P6-119 (C-157 point 3): suffix of the I9 text when the second diet is asked (`test-placa … --dieta2`, before `--p8`).
pub const DIETA2: &str = " --dieta2";

/// P6-122 (C-158 point 3): suffix of the I9 text when #651 is asked (`test-placa … --k651`, before `--dieta2`).
pub const K651_OPT: &str = " --k651";

/// P6-123 (C-155 point 3): suffix of the I9 text when the argmax on the board is asked (`test-placa … --argmax-placa`,
/// after `--k651`, before `--dieta2`).
pub const ARGMAX_PLACA: &str = " --argmax-placa";

/// P6-126 (C-155 point 4): suffix of the I9 text when the argmax without the copy is asked (`test-placa …
/// --argmax-fara-copie`, in the place of `--argmax-placa`).
pub const ARGMAX_TOP: &str = " --argmax-fara-copie";

/// P6-145 (C-157 point 7): suffix of the I9 text when the batch is asked (`test-placa … --argmax-fara-copie [--dieta2]
/// --lot`, after `--dieta2`, before `--p8`).
pub const LOT: &str = " --lot";

/// P6-240 (cyber-gpu `ce8324a`, note `C-157_P2zz_token32-pe-placa.md`): suffix of the I9 text when the texts run once
/// more with `token32` (`test-placa … --token32`, after `--lot`, before `--p8`).
pub const TOKEN32: &str = " --token32";

/// P6-243 (cyber-gpu `16a0cf5`, note `C-157_P2zzd_token32-v2.md`): suffix of the I9 text when, after `token32`, the
/// texts run once more with `token32_v2` (reads through L1, only the changed words of the list written) —
/// `test-placa … --token32 --token32-v2`, only right after `--token32`.
pub const TOKEN32_V2: &str = " --token32-v2";

/// P6-255 (cyber-gpu `e117394`, note `C-157_P2zzq_token32-v2c-ceas.md`): suffix of the I9 text when, after a
/// `token32_v2` that passed, the texts run once more with `token32_v2c` (v2 + the SM clock around every operation)
/// at G = SMs x 16 only — `test-placa … --token32 --token32-v2 --token32-v2c`, only right after `--token32-v2`.
pub const TOKEN32_V2C: &str = " --token32-v2c";

/// P6-257 (cyber-gpu `b93e876`, note `C-157_P2zzt_token32-v3-ln-lipit.md`): suffix of the I9 text when, after a
/// `token32_v2` that passed, the texts run once more with `token32_v3` (v2 with the layernorms folded into the next
/// product) at G = SMs x 8 then x 16 — `test-placa … --token32 --token32-v2 --token32-v3`, only right after
/// `--token32-v2`.
pub const TOKEN32_V3: &str = " --token32-v3";

/// P6-117 (C-161 point 2): suffix of the I9 text when P8 is asked (`test-placa … --p8`, always last).
pub const P8: &str = " --p8";

/// P6-200 (pista B1, cyber-gpu `ebbb3af`): suffix of the I9 text when the int8 tensor-core probe `mma16_s8` runs after
/// P8 (`test-placa … --p8 --p8-s8`, only right after `--p8`).
pub const P8_S8: &str = " --p8-s8";

/// P6-134 (C-161 point 4): suffix of the I9 text when the `colsum` probe is asked (`test-placa … --colsum`, always last).
pub const COLSUM: &str = " --colsum";

/// P6-218 (cyber-gpu `adc783c`, note `C-157_P2zh_proba-barierei.md`): suffix of the I9 text when the grid-barrier probe
/// runs (`test-placa … --bariera`, after `--p8` / `--p8-s8`, before `--colsum`).
pub const BARIERA: &str = " --bariera";

/// P6-232 (cyber-gpu `6e69f1a`, note `C-157_P2zr_bariera-larga.md`): suffix of the I9 text when the wide grid-barrier
/// probe runs (`test-placa … --bariera-larga`, G = SMs × 8 then × 16; right after `--bariera`, before `--colsum`).
pub const BARIERA_LARGA: &str = " --bariera-larga";

/// P6-136 (C-161 point 4): suffix of the I9 text when the small golden step on the board is asked (`test-placa …
/// --pas-aur`, always last).
pub const PAS_AUR: &str = " --pas-aur";

/// P6-137 (C-161 point 4): suffix of the I9 text when the `mm_tc` probe is asked (`test-placa … --mm-tc`, always last).
pub const MM_TC: &str = " --mm-tc";

/// P6-197 (C-165): suffix of the I9 text when `mm_tc128` runs beside `mm_tc` in its probe (`test-placa … --mm-tc
/// --mm-tc128`, only right after `--mm-tc`).
pub const MM_TC128: &str = " --mm-tc128";

/// P6-207 (C-157 p.2, cyber-gpu `835c6c9`): suffix of the I9 text when `mm_tc_pf` (`mm_tc` with the reads in advance) runs
/// beside `mm_tc` in its probe (`test-placa … --mm-tc --mm-tc-pf`, only right after `--mm-tc`).
pub const MM_TC_PF: &str = " --mm-tc-pf";

/// P6-210 (C-157 p.2, cyber-gpu `273a42b`): suffix of the I9 text when `mm_tc_v4` (`mm_tc_pf` with 128-bit reads) runs
/// beside `mm_tc` in its probe, after `mm_tc_pf` if both (`test-placa … --mm-tc [--mm-tc-pf] --mm-tc-v4`).
pub const MM_TC_V4: &str = " --mm-tc-v4";

/// P6-242 (C-157 p.2, cyber-gpu `2b24cc7`, note P2zzb): suffix of the I9 text when `mm_tc_v5` (`mm_tc_v4` with a 12 KiB
/// block: 4 blocks per SM at the 64 KiB step) runs beside `mm_tc` in its probe, right after `mm_tc_v4`
/// (`test-placa … --mm-tc [--mm-tc-pf] --mm-tc-v4 --mm-tc-v5 [--mm-tc128-v4] [--mm-tc-64k]`).
pub const MM_TC_V5: &str = " --mm-tc-v5";

/// P6-246 (C-157 p.2, cyber-gpu `7f4eca5`, note P2zzg): suffix of the I9 text when `mm_tc_v6` (`mm_tc_v5` with the loop's
/// f16 writes paired into one 64-bit store) runs beside `mm_tc` in its probe, right after `mm_tc_v5`
/// (`test-placa … --mm-tc [--mm-tc-pf] --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 [--mm-tc128-v4] [--mm-tc-64k]`).
pub const MM_TC_V6: &str = " --mm-tc-v6";

/// P6-248 (C-157 p.2, cyber-gpu `8b6c068`, note P2zzi): suffix of the I9 text when `mm_tc_v7` (`mm_tc_v6` with 16 bytes of
/// padding per shared-memory row, 14 336 B) runs beside `mm_tc` in its probe, right after `mm_tc_v6`
/// (`test-placa … --mm-tc [--mm-tc-pf] --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 [--mm-tc128-v4] [--mm-tc-64k [--mm-tc-dxdw]]`).
pub const MM_TC_V7: &str = " --mm-tc-v7";

/// P6-258 (C-168 p.3, cyber-gpu `72ac8eb`, note P3a): suffix of the I9 text when the two v8 programs, `mm_tc_v8` (128×128
/// tiles, 256 threads, 24 576 B) and `mm_tc_v8n` (128×64 tiles, 128 threads, 18 432 B), run beside `mm_tc` in its probe,
/// right after `mm_tc_v7` (`test-placa … --mm-tc [--mm-tc-v5] --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 [--mm-tc128-v4] [--mm-tc-64k [--mm-tc-dxdw]]`).
pub const MM_TC_V8: &str = " --mm-tc-v8";

/// P6-263 (C-168 p.3 follow-up, cyber-gpu `35cdbd3`, note P3d): suffix of the I9 text when `mm_tc_v8r` (v8 with B read first
/// in each slice, 120 registers, same grid / shared memory / bits) runs beside v8 / v8n in the `mm_tc` probe, right after
/// `--mm-tc-v8` (`test-placa … --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r [--mm-tc-64k [--mm-tc-dxdw]]`).
pub const MM_TC_V8R: &str = " --mm-tc-v8r";

/// P6-274 (C-168 p.3, cyber-gpu `5439742`, note P3h): suffix of the I9 text when the six `mm_tc_v9` programs (the transposes
/// fixed in each, 128×128 and 128×64) run beside v8n / v8r in the `mm_tc` probe, right after `--mm-tc-v8r`
/// (`test-placa … --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 [--mm-tc-64k [--mm-tc-dxdw [--mm-tc-doar-64k]]]`).
pub const MM_TC_V9: &str = " --mm-tc-v9";

/// P6-212 (C-157 p.2, cyber-gpu `abb4f73`): suffix of the I9 text when `mm_tc128_v4` (`mm_tc128` with 128-bit reads in
/// advance) runs beside `mm_tc` in its probe, last (`test-placa … --mm-tc [--mm-tc-pf] [--mm-tc-v4] --mm-tc128-v4`).
pub const MM_TC128_V4: &str = " --mm-tc128-v4";

/// P6-214 (C-157 p.2, cyber-gpu note `C-157_P2ze_os436.md` point 1): suffix of the I9 text when `mm_tc` and its companions
/// run once more at the 64 KiB shared-memory step in its probe, last of the `mm_tc` options
/// (`test-placa … --mm-tc [companions] --mm-tc-64k`).
pub const MM_TC_64K: &str = " --mm-tc-64k";

/// P6-247 (C-157 p.2, cyber-gpu `1cb1846`, note P2zzh point 3.2): suffix of the I9 text when the probe also runs
/// `qkv-513-dx` and `qkv-513-dw` (the two backward products of the same qkv, `mm_tc_probe::set(6 / 7)`) after `qkv-513`,
/// with `mm_tc` and every companion, right after `--mm-tc-64k` (`test-placa … --mm-tc-v6 --mm-tc-64k --mm-tc-dxdw`).
pub const MM_TC_DXDW: &str = " --mm-tc-dxdw";

/// P6-277 (C-168 p.3, cyber-gpu `b1dba96`, note `C-168_P3j_treapta-100k.md`): suffix of the I9 text when v8n, v8r and the
/// six `mm_tc_v9` run once more at the 100 KiB shared-memory step (QMD MIN = TARGET = MAX = 26), right after `--mm-tc-64k`
/// and only with `--mm-tc-v9` (`test-placa … --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k`).
pub const MM_TC_100K: &str = " --mm-tc-100k";

/// P6-270 (C-168 p.3, cyber-gpu `92b0017`, note `C-168_P3f_dw-in-fereastra.md`, variant A): suffix of the I9 text when the
/// companions of `mm_tc` run only at the 64 KiB step (no plain run), so the dW sets fit the 1 800 s window; right after
/// `--mm-tc-64k` or `--mm-tc-dxdw` (`test-placa … --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-64k`).
pub const MM_TC_ONLY_64K: &str = " --mm-tc-doar-64k";

/// P6-279 (C-168 p.3, cyber-gpu `0665360`, `docs/C-168_OS521_100K.md` §3.2): suffix of the I9 text when the mm_tc probe
/// keeps only the dW product (`qkv-513-dw`) among the big sets and only the dW programs among the companions (v8n, v8r,
/// `mm_tc_v9_tn`, `mm_tc_v9n_tn`), so every dW time falls inside the 1 800 s window (os-521: 2 610 s, dW outside).
pub const MM_TC_ONLY_DW: &str = " --mm-tc-doar-dw";

/// P6-284 (C-169 I2, Adrian 29 Nov 16:52; cyber-gpu note `B1_mm-s8.md`, `c16f82c`): suffix of the I9 text when the int8
/// matmul `mm_s8` runs right before the `mm_tc` probe — 50 small sets in RAM (T231b / T231c), then qkv-513 / -dx / -dw in
/// VRAM, 5 launches each, judged bit for bit against `mm_s8_ref` — last of the `mm_tc` options, only with `--mm-tc`
/// (`test-placa --tablou-viteza --mm-tc … --mm-tc-s8`).
pub const MM_TC_S8: &str = " --mm-tc-s8";

/// P6-286 (C-169 I3, cyber-gpu note `C-169_I3_mm-s8-v9.md`, `a66d508`): suffix of the I9 text when the int8 matmul on the
/// v9 skeleton runs right before the `mm_tc` probe (after `mm_s8` when that is asked too) — `mm_s8_v9n_nt` (proposed) and
/// `mm_s8_v9_nt` (comparison) on the note's small sets in RAM, then qkv / dX / dW whole in VRAM (narrow and wide @100k,
/// narrow @64k), judged bit for bit against `mm_s8_ref` — last of the `mm_tc` options, only with `--mm-tc`.
pub const MM_TC_S8V9: &str = " --mm-tc-s8-v9";

/// P6-290 (C-168 v10 F2, cyber-gpu note `C-168_V10_F1_mm-tc-f16.md`, `2a20086`): suffix of the I9 text when `mm_tc_v10n_nt`
/// and `mm_tc_v10_nt` (A and B read as f16 copies) run right before the `mm_tc` probe — the note's small sets bit for bit
/// against `mm_tc`, then qkv-513 @100k beside `mm_tc_v9n_nt` / `mm_tc_v9_nt` — last of the `mm_tc` options, only with `--mm-tc`.
pub const MM_TC_F16: &str = " --mm-tc-f16";

/// P6-294 (C-168 v10 F4a, cyber-gpu note `C-168_V10_F4a_dxdw.md`, `34ef008`): suffix of the I9 text when dX
/// (`mm_tc_v10_nn`, `mm_tc_v10n_nn_t2`) and dW (`mm_tc_v10_tn`, `mm_tc_v10n_tn_t2`) with A and B read as f16 copies run
/// right before the `mm_tc` probe — the note's 24 small sets bit for bit against `mm_tc`, then `qkv-513-dx` / `qkv-513-dw`
/// @100k beside the v9 martors (gate G-v10b) — after `--mm-tc-f16`, only with `--mm-tc`.
pub const MM_TC_F16_DXDW: &str = " --mm-tc-f16-dxdw";

/// P6-297 (C-169 S2, cyber-gpu note `C-169_S2_rand-8biti.md`, `997b1cc`): suffix of the I9 text when the short 8-bit row
/// runs right before the `mm_tc` probe — the launch lists of `q8_linear` (fwd / dX / dW, chain and fused) on the note's
/// small sets bit for bit against the oracle, then qkv / fc / proj at lot 6 (fused = chain, the median of every launch)
/// — after `--mm-tc-f16-dxdw`, only with `--mm-tc`.
pub const Q8_S2: &str = " --q8-s2";
/// P6-298 (after os-542): `--q8-s2` with the max-speed request sent again before each large shape (qkv / fc / proj).
pub const Q8_S2_VITEZA: &str = " --q8-s2-viteza";
/// P6-299 (centre 1 Dec 11:30): `--q8-s2` with the large shapes in the order proj -> fc -> qkv (shape or order?).
pub const Q8_S2_INVERS: &str = " --q8-s2-invers";

/// P6-336 (C-169 §63, cyber-gpu note `C-169_S63_mm-s8-desparte.md`, `42ea226`): suffix of the I9 text when the split probe
/// of `mm_s8_v9n_nt_rs` runs right before the `mm_tc` probe — D0 (whole shape), D1 (k = 64) and D2 (`mm_s8_v9n_nt_rs_ns`,
/// k = 64, nothing written) on the 8 shapes of the 8-bit step at lot 6, the median of 20 launches each — last of the
/// `mm_tc` options, only with `--mm-tc` (`test-placa --tablou-viteza --mm-tc --mm-s8-desparte`). Never in the step.
pub const MM_S8_SPLIT: &str = " --mm-s8-desparte";

/// P6-340 (C-169 §70, cyber-gpu `f6c6318`, note `C-169_S70_mm-s8-pp.md`): with [`MM_S8_SPLIT`], D3 too — the persistent
/// `mm_s8_v9n_nt_rs_pp` (at most 144 blocks, `grid_pp` / `cbuf_rs_pp`) on the same 8 shapes, K whole, beside D0; first
/// bit for bit on the small sets (one with 216 tiles). `test-placa --tablou-viteza --mm-tc --mm-s8-desparte --mm-s8-d3`.
pub const MM_S8_D3: &str = " --mm-s8-d3";

/// P6-279 (C-168 p.3, cyber-gpu `0665360`, note `C-168_P3l_diag-timp.md`): suffix of the I9 text when the three diagnostic
/// programs (`mm_tc_d1_l1`, `mm_tc_d2_nosts`, `mm_tc_d3_noldg`) and their martor `mm_tc_v9n_nt` run on qkv-513 with the
/// tiled operands (the first K slice repeated), timed and compared bit for bit with `mm_tc` on the same operands, at the
/// 64 KiB step (and 100 KiB with `--mm-tc-100k`). `test-placa --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k`.
pub const MM_TC_DIAG: &str = " --mm-tc-diag";
/// P6-347 (C-180 step 1, cyber-gpu `df25557`, note `C-180_d3h_proba`): the rate probe with f16 sums — `mm_tc_d3h` and
/// `mm_tc_d3p` beside their baseline `mm_tc_d3_noldg` in the diagnostic part, on the tiled qkv-513 with operands in [0, 1],
/// judged by `mm_tc_diag::loop_ran`. `test-placa --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k --proba-d3h`.
pub const PROBA_D3H: &str = " --proba-d3h";

/// P6-141 (C-161 point 4): suffix of the I9 text when the tiled attention probe is asked (`test-placa … --atentie-placi`,
/// always last).
pub const ATTN_TILE: &str = " --atentie-placi";

/// P6-149 (cyber-gpu note C-157_P2m): suffix of the I9 text when the second generation of the tiled attention runs beside
/// the first (`test-placa … --atentie-placi --atentie2`, always last).
pub const ATTN_TILE2: &str = " --atentie2";

/// P6-160 (cyber-gpu note C-157_P2n, `d885efd`): suffix of the I9 text when the third generation (`attn_*_3`) runs after
/// the second (`test-placa … --atentie-placi --atentie2 --atentie3`, always last).
pub const ATTN_TILE3: &str = " --atentie3";

/// P6-168 (cyber-gpu note C-157_P2q, commit `c5645e9`): suffix of the I9 text when the fourth generation
/// (`attn_fwd_tile3` → `attn_back_tile0_3` → `attn_back_tile_4`) runs after the third (`test-placa … --atentie-placi
/// --atentie2 --atentie3 --atentie4`, only right after `--atentie3`).
pub const ATTN_TILE4: &str = " --atentie4";

/// P6-227 (cyber-gpu note C-157_P2zm, commit `3c6fa3b`): suffix of the I9 text when `attn_back_tile_tc` and
/// `attn_back_tile_tc16` run after the newest tiled chain (`test-placa … --atentie-placi --atentie2 --atentie3
/// [--atentie4] --atentie-tc`, only right after `--atentie3` or `--atentie4`).
pub const ATTN_TC: &str = " --atentie-tc";

/// P6-233 (cyber-gpu note C-157_P2zq, commit `4293b5c`): suffix of the I9 text when `attn_back_tile_tc16_v4` and
/// `_v4pf` run after tc16 in the same probe (`test-placa … --atentie-tc --atentie-tc16-v4`, only right after `--atentie-tc`).
pub const ATTN_TC_V4: &str = " --atentie-tc16-v4";

/// P6-234 (cyber-gpu note C-157_P2zs, commit `f6ce737`): suffix of the I9 text when `attn_back_tile0_tc` (dS with dP on
/// the tensor cores) runs after the tensor-core dQ / dK / dV programs in the same probe (`test-placa … --atentie-tc
/// [--atentie-tc16-v4] --atentie-tc0`).
pub const ATTN_TC0: &str = " --atentie-tc0";

/// P6-235 (cyber-gpu note C-157_P2zt, commit `62197c0`): suffix of the I9 text when `attn_back_tile0_tc_v4` runs after
/// `attn_back_tile0_tc` in the same probe (`test-placa … --atentie-tc0 --atentie-tc0-v4`).
pub const ATTN_TC0_V4: &str = " --atentie-tc0-v4";

/// P6-238 (cyber-gpu note C-157_P2zw, point 3): the tensor-core dQ / dK / dV programs of the probe once more at the
/// 64 KiB shared-memory step (the step of the mixed #513 step), word for word against today's run, with the times
/// (`test-placa … --atentie-tc [--atentie-tc16-v4] [--atentie-tc0 [--atentie-tc0-v4]] --atentie-tc-64k`).
pub const ATTN_TC_64K: &str = " --atentie-tc-64k";

/// P6-262 (C-168 point 4, cyber-gpu note C-168_P4a, commit `b060477`): suffix of the I9 text when `attn_fwd_tc` (the
/// attention forward on the tensor cores) runs beside `attn_fwd_tile3` after the tiled attention probe, on its own aligned
/// sets + `atentie-513-b4` (`test-placa … --atentie-placi --atentie2 --atentie3 [… --atentie-tc-64k] --atentie-fwd-tc`).
pub const ATTN_FWD_TC: &str = " --atentie-fwd-tc";

/// P6-161 (C-157, cyber-gpu `9359f21`): suffix of the I9 text when the RAM ↔ VRAM probe with the copy engine is asked
/// (`test-placa … --ram-vram`, always last).
pub const RAM_VRAM: &str = " --ram-vram";

/// P6-163 (C-157, cyber-gpu `ab9b537`): suffix of the I9 text when the small golden step with AdamW's m, v in host RAM
/// is asked (`test-placa … --ram-vram --adam-ram`, always last, only right after `--ram-vram`).
pub const ADAM_RAM: &str = " --adam-ram";

/// P6-589 (C-210 M-1 p. 2a, cyber-gpu `1599999`): suffix of the I9 text when the state-in-RAM probe is asked (`test-placa
/// … --ram-vram [--adam-ram] --stare-ram`: only right after `--ram-vram` or `--adam-ram`).
pub const STATE_RAM: &str = " --stare-ram";

/// P6-597 (C-210 nota 18:40 p. 4, M-2 "P comun", cyber-gpu `253b531`): suffix of the I9 text when the shared-P probe is
/// asked (`test-placa … --ram-vram [--adam-ram] --p-comun`: only right after `--ram-vram` or `--adam-ram`, never with
/// `--stare-ram`).
pub const P_ONLY: &str = " --p-comun";

/// P6-164 (C-161, command-center note of 23 Nov 18:16): suffix of the I9 text when the whole training step of `antrenare
/// mini` on the board is asked (`test-placa … --antrenare-mini`, always last).
pub const TRAIN_MINI: &str = " --antrenare-mini";

/// P6-167 (command-center note of 23 Nov 23:36; cyber-gpu note C-160_P7f): suffix of the I9 text when `--antrenare-mini`
/// runs as the mixed step (every matmul on `mm_tc`, f16 inputs, f32 sums, loss scale S = 1024): `test-placa …
/// --antrenare-mini --mixt`, always last, only right after `--antrenare-mini`.
pub const TRAIN_MIXED: &str = " --mixt";

/// P6-215 (C-157 p.2, cyber-gpu note `C-157_P2zf_pas-mixt-rapid.md`): suffix of the I9 text when the mixed step of
/// `antrenare mini` puts its products on the fast `mm_tc` programs (`mm_tc_v4` / `mm_tc_pf`, `pack_mixed_fast`):
/// `test-placa … --antrenare-mini --mixt --mixt-rapid`, last, only right after `--mixt`.
pub const TRAIN_MIXED_FAST: &str = " --mixt-rapid";

/// P6-169 (command-center note of 23 Nov 23:36 point 2; cyber-gpu note C-160_P8): suffix of the I9 text when
/// `--antrenare-mini` runs with the resident arena (made once in VRAM): `test-placa … --antrenare-mini --vram`, always
/// last, only right after `--antrenare-mini` (not with `--mixt`).
pub const TRAIN_VRAM: &str = " --vram";

/// P6-175 (cyber-gpu `d3d1ddd` + `f170042`): suffix of the I9 text when the resident run is done twice — without gluing,
/// then with `ln_back_res` + `mm_train_gelu` glued into the step — and compared bit for bit: `test-placa …
/// --antrenare-mini --vram --pas-lipit`, always last, only right after `--vram` (not `--lipit`: that one picks #513's
/// lists).
pub const TRAIN_FUSED: &str = " --pas-lipit";

/// P6-172 (command-center note of 23 Nov 23:36, point 3): suffix of the I9 text when, after the resident run of `antrenare
/// mini` passed, the training step of Kronos #513 runs with its arena in VRAM: `test-placa … --antrenare-mini --vram
/// --antrenare-513`, always last, only right after `--vram`.
pub const TRAIN_513: &str = " --antrenare-513";

/// P6-185 (cyber-gpu `9a71427`, note C-157_P2v): suffix of the I9 text when #513's step is built on the third-generation
/// tiled attention (`Plan::new_tiles3`): `test-placa … --antrenare-mini --vram --antrenare-513 --placi3`, only right
/// after `--antrenare-513`.
pub const TRAIN_513_TILES3: &str = " --placi3";

/// P6-188 (cyber-gpu `4042ce9`, note C-157_P2x step 2): suffix of the I9 text when #513's step (on the tiled attention)
/// also runs its `mm_train` launches on `mm_train_tile` (`Plan::with_mm_tile`):
/// `test-placa … --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi`, only right after `--placi3`.
pub const TRAIN_513_MM_TILE: &str = " --mm-placi";

/// P6-189 (cyber-gpu `ffdb679`, note C-157_P2y): suffix of the I9 text when #513's step (tiled attention, `mm_train_tile`)
/// also splits its `colsum` launches over rows (`Plan::with_colsum_split`):
/// `test-placa … --antrenare-513 --placi3 --mm-placi --colsum-impartit`, only right after `--mm-placi`.
pub const TRAIN_513_COLSUM: &str = " --colsum-impartit";

/// P6-193 (cyber-gpu `2289b2e`, note C-165_mm-tile-gelu): suffix of the I9 text when #513's step (tiled attention,
/// `mm_train_tile`) is also glued (`ln_back_res`, GELU' in "proj-dX") with the glued products on `mm_train_tile_gelu`
/// (`Plan::with_fused_back().with_fused_gelu().with_mm_tile_gelu()`):
/// `test-placa … --antrenare-513 --placi3 --mm-placi --lipit-placi`, only right after `--mm-placi`, last.
pub const TRAIN_513_FUSED_TILE: &str = " --lipit-placi";

/// P6-196 (cyber-gpu `214be67` + `0c74b3c`, note C-165_cursa-mm steps 2-3): suffix of the I9 text when #513's
/// `mm_train` shapes run on the variant the os-416 race picked (`parse_race` -> `MmChoice` -> `Plan::with_mm_choice`;
/// `mm_tv_128x128` on all 15 shapes): `test-placa … --mm-placi [--colsum-impartit] --mm-alegere`, last.
pub const TRAIN_513_MM_CHOICE: &str = " --mm-alegere";

/// P6-205 (cyber-gpu `8b6a72d`, note C-165_treapta-pe-pas): suffix of the I9 text when #513's step (on the race's pick)
/// is packed with one SM shared-memory step for all its launches (`step_best_sm_step` -> `pack_with_sm_step`; 64 KiB on
/// the board): `test-placa … --mm-placi [--colsum-impartit] --mm-alegere --treapta-pas`, last.
pub const TRAIN_513_SM_STEP: &str = " --treapta-pas";

/// P6-213 (cyber-gpu `8fe7637`, note C-165_valuri-alegerea-64k, way 2): suffix of the I9 text when #513's shapes take
/// the waves model's choice at 64 KiB (`wave_model::predicted_choice` -> `Plan::with_mm_choice`) instead of the os-416
/// race: `test-placa … --mm-alegere --treapta-pas --mm-model`, last.
pub const TRAIN_513_MM_MODEL: &str = " --mm-model";

/// P6-208 (centre note 25 Nov 14:40, point 2: the big batch): suffix of the I9 text, followed by a number, when #513's
/// step runs with a batch of N sequences of 512 (default 2): `test-placa … --antrenare-513 … --lot-513 N`, always last.
pub const TRAIN_513_BATCH: &str = " --lot-513";
/// P6-208: the largest batch `--lot-513` accepts (the arena is checked against the free VRAM anyway).
pub const TRAIN_513_BATCH_MAX: usize = 16;

/// P6-409 (C-191 nr. 2, SG-1 b: the long F7 trial, 1 000 steps): suffix of the I9 text, followed by a number, when #513
/// runs N steps instead of 10: `test-placa … --antrenare-513 … [--lot-513 N] --pasi-513 N`, always last.
pub const TRAIN_513_STEPS: &str = " --pasi-513";
/// P6-409: the fewest and the most steps `--pasi-513` accepts. P6-423 (C191-7, step 1 of the longer runs, Adrian
/// 9 Dec 19:04): 4 000 (was 2 000) = ~5 min of board at lot 6 (~70-90 ms per step with the processor's part).
/// P6-425 (C191-7 step 2, 30 min): 26 000 = ~30 min at ~70 ms per step; the batches (~25 KB per step at lot 6, ~640 MB)
/// still sit in RAM (the heap has up to 8 GiB), the list's safety clock is pushed by every step and `--viteza-513` keeps
/// the max-speed window open (one request every 480 s) — see `gpu_i14::HELD_BOOST_EVERY_US`.
/// P6-426 (C191-7 step 3, ~2 h): 100 000 = ~2 h at ~72 ms per step; above `TRAIN_513_STEPS_NO_CKPT_MAX` only with
/// `--punct-513 M` (the checkpoints on the own disk). The batches still sit in RAM (~2.5 GB at lot 6; the heap has up to
/// 8 GiB); drawing them one by one is step 4 (a night).
/// P6-427 (C191-7 step 4, a night): 600 000 = ~11.7 h at ~70 ms per step (a night of 500 000 = ~9.7 h + ~12 min of
/// checkpoints at 10 000); the batches are now read one per step from the disk (`antrenare_mini::Loturi513`), only the
/// positions stay in RAM (~29 MB), and above `TRAIN_513_STEPS_2H` the report keeps a line every 1 000th step.
pub const TRAIN_513_STEPS_MIN: usize = 10;
pub const TRAIN_513_STEPS_MAX: usize = 600_000;
/// P6-427: step 3's most (~2 h); above it a run is a night's and its report is thinned further.
pub const TRAIN_513_STEPS_2H: usize = 100_000;
/// P6-426: the most steps a row may ask without `--punct-513 M` (step 2's 30 min).
pub const TRAIN_513_STEPS_NO_CKPT_MAX: usize = 26_000;
/// P6-426: suffix of the I9 text, after ` --pasi-513 N`: ` --punct-513 M` = #513's checkpoint every M steps.
pub const TRAIN_513_CKPT: &str = " --punct-513";
/// P6-426: the fewest steps between two checkpoints (each writes ~1.1 GB at #513: weights + m + v).
pub const TRAIN_513_CKPT_MIN: usize = 10;
/// P6-435 (C-197, centre note 11 Dec 08:20): suffix of the I9 text, the very last (after ` --pasi-513 N` or
/// ` --punct-513 M`): #513's long run takes its learning rate after the clock of the Kronos recipe
/// (`gpu_i14::PACHET_513_RETETA`) instead of the constant one.
pub const TRAIN_513_LR_KRONOS: &str = " --rata-kronos";
/// P6-435 b (C-197, centre note 11 Dec 10:55 (B)): suffix of the I9 text, the very last (after ` --pasi-513 N`,
/// ` --punct-513 M` or ` --rata-kronos`): #513's long run starts from the Kronos package's `start_f32.kgr`
/// (`antrenare_mini::PACHET_513_DIR`) instead of #513's weights from the stick.
pub const TRAIN_513_START_PACKAGE: &str = " --start-pachet";
/// P6-435 d (C-197, centre note 11 Dec 10:55 (B)): suffix of the I9 text, the very last (after ` --pasi-513 N`,
/// ` --punct-513 M`, ` --rata-kronos` or ` --start-pachet`), only with ` --pas-q8-adunare-2`: the accumulation's two
/// micro-batches are two different batches drawn one after the other (Kronos's lot × adunare 2).
pub const TRAIN_513_MICRO_DISTINCT: &str = " --adunare-loturi";
/// P6-447 (PLAN-OS 1.4, C-198): in the same place as ` --adunare-loturi`: four different micro-batches per optimizer step
/// (lot 6 x 4 = Kronos's 24 windows per step at the memory of lot 6; lot 12 does not fit the board, ~665 MiB short).
pub const TRAIN_513_MICRO_DISTINCT4: &str = " --adunare-loturi-4";
/// P6-602 (C-210, brațul B / DP (a)): eight different batches per step (lot 3 x 8 = Kronos's 24 windows), only with ` --zone-comune`.
pub const TRAIN_513_MICRO_DISTINCT8: &str = " --adunare-loturi-8";
/// P6-458 (PLAN-OS 2.4, C-198; PREDARE Cyber-GPU `5f467b9`, note C-198_2.4): suffix of the I9 text, the very last of all
/// (after ` --pasi-513 N` and whatever may follow it): #513's long run in 8 blocks, A (no load) / B (the screen's load,
/// `gfx::ecran_sarcina`), alternated; one row per block, read by Cyber-GPU's `c198_ecran::judge`.
pub const TRAIN_513_SCREEN_AB: &str = " --ecran-ab";
/// P6-435 c (C-197; Kronos 11 Dec 17:15: W2 = the `CYBERDATE` data): suffix of the I9 text, the very last (after
/// ` --pasi-513 N`, ` --punct-513 M`, ` --rata-kronos`, ` --start-pachet` or ` --adunare-loturi`), not with
/// ` --date-reale`: #513's long run takes its windows from the Kronos package's `ferestre.bin`.
pub const TRAIN_513_WINDOWS_PACKAGE: &str = " --ferestre-pachet";
/// P6-519 step 5 (C-198 step 1.9): suffix of the I9 text, the very last, right after ` --ferestre-pachet`, only with
/// ` --punct-513 M --rata-kronos --start-pachet`: the long run has Kronos's patch phase (K = 4). One run = one phase: the
/// first does the patches up to the recipe's `bucati_secunde`, the same row run again goes on with the tokens. P6-564
/// (Adrian, 21 Dec 08:31: "da" for step 1.9): allowed on the board, its four programs (`emb_fwd_k`, `xent_k`, `emb_back_k`,
/// `xent_ko16`) included; only by this word in the row.
pub const TRAIN_513_PATCH_PHASE: &str = " --faza-bucati";
/// P6-587 (C-210, PROGRAM ×10 §1b step 0): suffix of the I9 text, the very last, right after ` --ferestre-pachet` or
/// ` --faza-bucati`, not with ` --ecran-ab`: the long run writes the loss of every window on the own disk
/// (`shell::pierderi_ferestre`), for Kronos's map of difficulty (E-1). Nothing new for the board.
pub const TRAIN_513_WINDOW_LOSSES: &str = " --pierderi-ferestre";
/// P6-600 (C-210, C-205 zones; PREDAREA Cyber-GPU 05cd07d): the very last word of all, after every word above: the
/// accumulation's micro-batches on one set of chain zones (`Accum::micro_mixed_shared`, `acc = g` after micro-batch 0).
pub const TRAIN_513_SHARED_ZONES: &str = " --zone-comune";
/// P6-600 (VITEZA nr. 4): right after ` --zone-comune`: the weight copies only at micro-batch 0 (`weights_once`).
pub const TRAIN_513_WEIGHTS_ONCE: &str = " --greutati-o-data";
/// P6-613 (C-210 R-3, PREDAREA Cyber-GPU d52979c): right after ` --zone-comune` / ` --greutati-o-data`: `dlogits` and
/// `dwide` out of the arena (`Plan::with_dead_zones_out`), the final list checked before step 1 (`dead_zones::check`).
pub const TRAIN_513_DEAD_ZONES_OUT: &str = " --fara-zone-moarte";
/// P6-622 (C-210 R-8, PREDAREA Cyber-GPU b6f38fa): right after the shared zones' words (and ` --fara-zone-moarte`): P
/// folded (`Plan::with_folded_p`) and the three folded attention programs in every final list (`finish_folded`).
pub const TRAIN_513_P_FOLDED: &str = " --p-impaturit";
/// P6-601 (C-210, the growth path on the board; PREDAREA Cyber-GPU 6fd4dce): the very last word, right after
/// ` --zone-comune` or ` --greutati-o-data`: the package's 12 x 768 grown to 16 layers (`model_mare::grow`, Spread) before
/// the arena, m and v from zero.
pub const TRAIN_513_GROW16: &str = " --mareste-16";
/// C-216 (e25-drum24): in the place of ` --mareste-16`, only on a probe (N at most `TRAIN_513_STEPS_NO_CKPT_MAX`): the
/// package's 12 x 768, or its 16, grown to 24 layers (`model_mare::grow`, Spread) before the arena.
pub const TRAIN_513_GROW24: &str = " --mareste-24";
/// C-210 (centre notes 24 Dec 15:49 / 16:27; PREDAREA Cyber-GPU bed4c46): the very last word of all, on a long run: at a
/// step whose norm is not a number, `g` / `acc` read back and `nefinit::locate`; no checkpoint written, no step sent ahead.
pub const TRAIN_513_NONFINITE_WHERE: &str = " --nefinit-unde";
/// C-210 (centre note 24 Dec 18:01, PREDAREA Cyber-GPU 1951888): followed by S, the very last two words, right after
/// ` --nefinit-unde`: the probe at another loss scale (a power of two, 1 024 … 16 384; today 16 384).
pub const TRAIN_513_SCALE: &str = " --scara-513 ";
/// P6-616 (C-210 notes 07:51 / 10:05): the guard of the loss scale (a step whose norm is not a number redone at S / 2),
/// right before ` --nefinit-unde` / ` --rata-pe-pas` (or last).
pub const TRAIN_513_SCALE_GUARD: &str = " --garda-scara";
/// P6-633: `--garda-creste N`, right after `--garda-scara` (N good steps before S doubles back; 2 000 without it).
pub const TRAIN_513_GUARD_GROW: &str = " --garda-creste";
/// P6-633: the N `--garda-creste` takes (Cyber-GPU 521: between 100 and 2 000).
pub const GUARD_GROW_RANGE: core::ops::RangeInclusive<u32> = 100..=2000;
/// P6-634 (C-210 note 26 Dec 20:52 (ii)): followed by N, the very last two words, right after ` --nefinit-unde`: the
/// probe resumes from the copy `antrenare punct-deoparte` put aside after step N (`deoparte/punct-513-pas<N>.ck`), only
/// read, instead of `punct.ck` (only read too).
pub const TRAIN_513_FROM_ASIDE: &str = " --din-deoparte ";
/// P6-634: the N `--din-deoparte` takes (a step of a run: 1 ... 600 000, the most `--pasi-513` takes).
pub const FROM_ASIDE_RANGE: core::ops::RangeInclusive<usize> = 1..=600_000;
/// P6-612 (C-210, centre notes 24 Dec 22:05 (a) / 22:39 (1)): the very last word of all, with ` --rata-kronos` and without
/// ` --punct-513` / ` --nefinit-unde`: the recipe's rate on a clock of steps (`LR_STEP_S_513` per step), not the wall clock.
pub const TRAIN_513_LR_PER_STEP: &str = " --rata-pe-pas";
/// P6-657 (C-210 note 28 Dec 14:58 (1), PF-4; PREDAREA Cyber-GPU 535 `a0abccf`): followed by S, the very last two words of
/// all, only on a probe (`--pasi-513 N`, N at most `TRAIN_513_STEPS_NO_CKPT_MAX`) of the `--faza-bucati` row: the end of
/// the patch phase moved to S seconds of the recipe's clock (the recipe's own end stays when it is earlier); the budget and
/// the rate's curve stay the recipe's. Probe word only: its checkpoints stay in `punct-proba.ck`, signed with S.
pub const TRAIN_513_PATCH_END_PROBE: &str = " --trecere-proba ";
/// P6-663 (C-216 E, PREDAREA Cyber-GPU 540; nota V5): the very last word of all, in a long row with `--adunare-loturi-N` and
/// `--zone-comune`, without `--faza-bucati` / `--nefinit-unde`: the accumulation without the `acc` area (`g` holds the sum,
/// `grad_accum::NoG` + `q8_train::finish_no_g` / `check_no_g`); signed in the checkpoint (`; fara acc`).
pub const TRAIN_513_NO_ACC: &str = " --adunare-fara-acc";
/// P6-670 (C-216 E b, PREDAREA Cyber-GPU R-4 pasul 2): right before ` --adunare-fara-acc` (or the very last word), only on
/// the token phase of a long row over the shared zones: one `act` zone for all layers (`Plan::with_act_recompute`), every
/// layer but the last rebuilding its own on the way back with `gelu_tr` mode 0; signed in the checkpoint (`; act comun`).
pub const TRAIN_513_ACT_SHARED: &str = " --act-comun";
/// P6-670 (R-4 pasul 3): after ` --act-comun` (or in its place): one `h1` and one `h2` zone for all layers
/// (`Plan::with_ln_recompute`), rebuilt on the way back with `ln_fwd`; signed in the checkpoint (`; ln comun`).
pub const TRAIN_513_LN_SHARED: &str = " --ln-comun";
/// P6-657: the S `--trecere-proba` takes (seconds of the recipe's clock: 60 ... 7 200, under the recipe's ~7 296).
pub const PATCH_END_PROBE_RANGE: core::ops::RangeInclusive<u32> = 60..=7200;

/// P6-426: splits ` --punct-513 M` off the end of an I9 text -> (the rest, M).
pub fn split_ckpt_513(i9: &str) -> (&str, Option<usize>) {
    match i9.rsplit_once(TRAIN_513_CKPT) {
        Some((rest, tail)) => match tail.strip_prefix(' ').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).map(str::parse::<usize>) {
            Some(Ok(m)) if m >= TRAIN_513_CKPT_MIN => (rest, Some(m)),
            _ => (i9, None),
        },
        _ => (i9, None),
    }
}
/// P6-425: above this many steps the long run is "held" (C191-7 step 2+): `pas-lung` rows every 10th step only.
pub const TRAIN_513_STEPS_SHORT: usize = 4000;

/// P6-410 (C191-2b, SG-1 a: the F7 cause probe, note Cyber-GPU C-192_F7_pachet): suffix of the I9 text, after
/// ` --pasi-513 N`, when #513's gradient norm on each of its 75 groups is read at steps 1-10 (the processor reads the
/// gradient buffer back with the copy engine between steps; nothing new for the board).
pub const TRAIN_513_GROUP_NORMS: &str = " --norme-grupuri";

/// P6-409: splits ` --pasi-513 N` off the end of an I9 text -> (the rest, N).
pub fn split_steps_513(i9: &str) -> (&str, Option<usize>) {
    match i9.rsplit_once(TRAIN_513_STEPS) {
        Some((rest, tail)) => match tail.strip_prefix(' ').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).map(str::parse::<usize>) {
            Some(Ok(n)) if (TRAIN_513_STEPS_MIN..=TRAIN_513_STEPS_MAX).contains(&n) => (rest, Some(n)),
            _ => (i9, None),
        },
        _ => (i9, None),
    }
}

/// P6-208: splits ` --lot-513 N` off the end of an I9 text -> (the rest, N).
pub fn split_batch_513(i9: &str) -> (&str, Option<usize>) {
    match i9.rsplit_once(TRAIN_513_BATCH) {
        Some((rest, tail)) => match tail.strip_prefix(' ').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).map(str::parse::<usize>) {
            Some(Ok(n)) if (1..=TRAIN_513_BATCH_MAX).contains(&n) => (rest, Some(n)),
            _ => (i9, None),
        },
        _ => (i9, None),
    }
}

/// P6-198 (cyber-gpu `1617228`, note C-165_pas-mixt-513): suffix of the I9 text when #513's step is the mixed one (every
/// product of the model on `mm_tc`, S = `LOSS_SCALE_513`): `test-placa … --mm-placi [--colsum-impartit] --mixt-513`, last.
pub const TRAIN_513_MIXED: &str = " --mixt-513";

/// P6-215 (C-157 p.2, cyber-gpu note `C-157_P2zf_pas-mixt-rapid.md`): suffix of the I9 text when #513's mixed step puts its
/// products on the fast `mm_tc` programs and every launch at the 64 KiB step (`pack_mixed_fast(…, Some(64 KiB), …)`):
/// `test-placa … --mixt-513 --mixt-513-rapid`, last, only right after `--mixt-513`.
pub const TRAIN_513_MIXED_FAST: &str = " --mixt-513-rapid";

/// P6-216 (C-157, cyber-gpu `1ddf092`, note `C-157_P2zg_lot-prin-ram-mixt.md`, step 1): suffix of the I9 text when #513's
/// fast mixed step takes its batch from pinned RAM and leaves its losses + norm there (the copy program in the step's own
/// submission, `batch_ram::pack_mixed_fast_via_ram`) instead of the VRAM window:
/// `test-placa … --mixt-513 --mixt-513-rapid --lot-prin-ram`, last, only right after `--mixt-513-rapid`.
pub const TRAIN_513_VIA_RAM: &str = " --lot-prin-ram";

/// P6-217 (C-157, cyber-gpu `1ddf092`, note `C-157_P2zg_lot-prin-ram-mixt.md`, step 2): suffix of the I9 text when #513's
/// steps through pinned RAM use two batch slots, the next step prepared while the board runs the current one:
/// `test-placa … --mixt-513-rapid --lot-prin-ram --doua-locuri`, last, only right after `--lot-prin-ram`.
pub const TRAIN_513_SLOTS: &str = " --doua-locuri";

/// P6-231 (C-157, cyber-gpu `3c6fa3b` / `250c9b8`, notes C-157_P2zm step 2 and C-157_P2zp): suffix of the I9 text when
/// #513's fast mixed step runs dQ, dK, dV of the attention on `attn_back_tile_tc16` (f16 tensor cores) instead of
/// `attn_back_tile_3`: `test-placa … --mixt-513-rapid [--lot-prin-ram [--doua-locuri]] --atentie-tc16`, last.
pub const TRAIN_513_ATTN_TC16: &str = " --atentie-tc16";

/// P6-237 (C-157, cyber-gpu `6e8b29a`, note C-157_P2zv, after os-465: v4 = tc16 on 4 / 4 aligned sets, 0,52 ms against
/// 0,87 ms): suffix of the I9 text when, in #513's fast mixed step with `--atentie-tc16`, every aligned dQ / dK / dV
/// launch goes to `attn_back_tile_tc16_v4` (the winner of P2zq; tc16 for the rest) — `pack_mixed_fast_attn4`:
/// `test-placa … --atentie-tc16 --atentie-v4`, last, only right after `--atentie-tc16`.
pub const TRAIN_513_ATTN_V4: &str = " --atentie-v4";

/// P6-241 (C-157, cyber-gpu `9b11018` / `5c83a80`, note C-157_P2zu, only after `attn_back_tile0_tc` passes on the board):
/// suffix of the I9 text when, in #513's fast mixed step with `--atentie-tc16`, the 12 dS launches (`attn_back_tile0_3`)
/// go to `attn_back_tile0_tc_v4` where the shape is aligned and to `attn_back_tile0_tc` for the rest
/// (`attn0_tc_list` + `pack_mixed_fast_attn4`): `test-placa … --atentie-tc16 [--atentie-v4] --atentie-ds`, last.
pub const TRAIN_513_ATTN_DS: &str = " --atentie-ds";

/// P6-245 (C-157, cyber-gpu `34961eb`, note C-157_P2zzf, after os-476: `mm_tc_v5` = the same bits as `mm_tc`, x1,41 over
/// v4 at 64 KiB): suffix of the I9 text when, in #513's fast mixed step with `--atentie-tc16`, every aligned product
/// goes to `mm_tc_v5` (`pack_mixed_fast_attn5`): `test-placa … --atentie-tc16 [--atentie-v4] [--atentie-ds] --pas-v5`,
/// last, only right after `--atentie-tc16`, `--atentie-v4` or `--atentie-ds`.
pub const TRAIN_513_MM_V5: &str = " --pas-v5";

/// P6-247 (C-157, cyber-gpu `1cb1846`, note C-157_P2zzh): suffix of the I9 text when, in #513's fast mixed step, every
/// aligned product goes to `mm_tc_v6` first (`pack_mixed_fast_attn6`, `mm_tc_v5` loaded beside it):
/// `test-placa … --pas-v5 --pas-v6`, last, only right after `--pas-v5`.
pub const TRAIN_513_MM_V6: &str = " --pas-v6";

/// P6-254 (C-157, cyber-gpu `3206d58`, note C-157_P2zzr): suffix of the I9 text when, in #513's fast mixed step, every
/// aligned product goes to `mm_tc_v7` first (`pack_mixed_fast_attn7`, `mm_tc_v5` / `mm_tc_v6` loaded beside it):
/// `test-placa … --pas-v5 --pas-v6 --pas-v7`, last, only right after `--pas-v6`.
pub const TRAIN_513_MM_V7: &str = " --pas-v7";

/// P6-259 (C-168 p.3 G7, cyber-gpu `c74237a`, note C-168_P3b): suffix of the I9 text when, in #513's fast mixed step,
/// every aligned product goes to the program `mm_tc_v8::pick` gives by waves among `mm_tc_v7`, `mm_tc_v8` and
/// `mm_tc_v8n` (`pack_mixed_fast_attn8`): `test-placa … --pas-v6 --pas-v7 --pas-v8`, last, only right after `--pas-v7`.
/// The note: not on the board before the `--mm-tc-v8` probe (os-500) has passed (it did; P6-260 uses its measured rates).
pub const TRAIN_513_MM_V8: &str = " --pas-v8";

/// P6-264 (C-168 p.3, cyber-gpu `9805b5c`, note C-168_P3e): suffix of the I9 text when, in #513's fast mixed step picked
/// by `--pas-v8`, every aligned product with a sum of k >= `mm_tc_v8::LONG_K_OS503` (8 192; in #513 only the head's dX)
/// goes back to `mm_tc_v7` (`pack_mixed_fast_attn8k`): `test-placa … --pas-v7 --pas-v8 --pas-v8-garda`, only right after
/// `--pas-v8`.
pub const TRAIN_513_MM_V8_LONG_K: &str = " --pas-v8-garda";

/// P6-265 (C-168 p.4 step 4, cyber-gpu `9428d34`, note C-168_P4b): suffix of the I9 text when, in #513's fast mixed
/// step, every aligned `attn_fwd_tile3` launch goes to `attn_fwd_tc` (`attn_fwd_tc_list` + `pack_mixed_fast_attn9`):
/// `test-placa … --pas-v8 [--pas-v8-garda] --pas-atentie-fwd-tc`, only right after `--pas-v8` or `--pas-v8-garda`.
pub const TRAIN_513_ATTN_FWD_TC: &str = " --pas-atentie-fwd-tc";

/// P6-266 (C-168 p.5 P5a, cyber-gpu `e127322`, note C-168_P5a): suffix of the I9 text when #513's fast mixed step runs
/// with the residual backward glued (`Plan::with_fused_back`: per layer `ln_back_res` instead of `ln_back` + `vadd` at
/// "ln2" and "ln1", 24 launches fewer): `test-placa … --pas-v8 [--pas-v8-garda] [--pas-atentie-fwd-tc]
/// --pas-rezidual-lipit`, only right after one of those three.
pub const TRAIN_513_FUSED_BACK: &str = " --pas-rezidual-lipit";

/// P6-268 (C-168 p.5 P5b, cyber-gpu `ea9bfd9`, note C-168_P5b): suffix of the I9 text when, over P5a, #513's fast mixed
/// step also glues GELU's backward into "proj-dX" (`Plan::with_fused_gelu`, the GELU' variants `mm_tc_v7_gelu` /
/// `mm_tc_v8_gelu` / `mm_tc_v8n_gelu`, `pack_mixed_fast_attn10`; 12 launches fewer at #513):
/// `test-placa … --pas-rezidual-lipit --pas-gelu-lipit`, only right after `--pas-rezidual-lipit`.
pub const TRAIN_513_FUSED_GELU_FAST: &str = " --pas-gelu-lipit";

/// P6-269 (C-168 p.3 P3g, cyber-gpu `d6e4c7c`, note C-168_P3g): suffix of the I9 text when #513's fast mixed step puts
/// every product the wave rule gives `mm_tc_v8` on `mm_tc_v8r` (`pack_mixed_fast_attn11`): `test-placa … --pas-v8 …
/// --pas-v8r`, right after `--pas-v8` or one of the step options after it, last.
pub const TRAIN_513_MM_V8R: &str = " --pas-v8r";

/// P6-271 (C-168 p.5 P5c, cyber-gpu `835e36b`, note C-168_P5c): suffix of the I9 text when, over P5b, #513's fast mixed
/// step also glues GELU's forward into "fc" (`Plan::with_fused_gelu_fwd`, `mm_tc_v7_geluf` / `mm_tc_v8_geluf` /
/// `mm_tc_v8n_geluf`, `pack_mixed_fast_attn12`; 12 launches fewer at #513): `test-placa … --pas-gelu-lipit [--pas-v8r]
/// --pas-gelu-inainte-lipit`.
pub const TRAIN_513_FUSED_GELU_FWD: &str = " --pas-gelu-inainte-lipit";

/// P6-272 (C-168 p.5 P5d, cyber-gpu `85e2fc7`, note C-168_P5d): suffix of the I9 text when, over P5b, #513's fast mixed
/// step also adds the forward residual in the tail of "out" / "proj" (`Plan::with_fused_res_fwd`, `mm_tc_v7_res` /
/// `mm_tc_v8_res` / `mm_tc_v8n_res` / `mm_tc_v8r_res`, `pack_mixed_fast_attn13`; 24 launches fewer at #513):
/// `test-placa … --pas-gelu-lipit [--pas-v8r] [--pas-gelu-inainte-lipit] --pas-rezidual-inainte-lipit`.
pub const TRAIN_513_FUSED_RES_FWD: &str = " --pas-rezidual-inainte-lipit";

/// P6-273 (C-168 p.5 P5e, cyber-gpu `8216512`, note C-168_P5e): suffix of the I9 text when, over P5b, #513's fast mixed
/// step loads the `_pf` programs (tail reads issued one fragment ahead) into the `_gelu` slots and, with P5d, into the
/// `_res` slots: `test-placa … --pas-gelu-lipit [--pas-v8r] [--pas-gelu-inainte-lipit] [--pas-rezidual-inainte-lipit]
/// --pas-coada-pf`. Same launches, same QMDs; only the program bytes (and their SHA-256) differ.
pub const TRAIN_513_TAIL_PF: &str = " --pas-coada-pf";

/// P6-275 (C-168 p.3 P3i, cyber-gpu `157c397`, note C-168_P3i): suffix of the I9 text when #513's fast mixed step loads
/// the three 128×64 `mm_tc_v9n` programs and moves every plain product the rule gives `mm_tc_v8n` to them
/// (`pack_mixed_fast_attn14`): `test-placa … --pas-rezidual-inainte-lipit [--pas-coada-pf] --pas-v9`, last.
pub const TRAIN_513_MM_V9: &str = " --pas-v9";

/// P6-278 (C-168 p.3 P3k, cyber-gpu `d67e181`, note C-168_P3k): suffix of the I9 text when #513's whole fast mixed step
/// goes out at the 100 KiB shared-memory step (`pack_mixed_fast_attn14_ga10x`; with `--pas-v9`, `mm_tc_v9n_nn` / `_nt`):
/// `test-placa … --pas-rezidual-inainte-lipit [--pas-coada-pf] [--pas-v9] --pas-100k`, last.
pub const TRAIN_513_STEP_100K: &str = " --pas-100k";

/// P6-280 (C-168 p.3 P3m, cyber-gpu `5aef559`, note C-168_P3m): suffix of the I9 text when #513's fast mixed step takes
/// the shared-memory step per launch (`pack_mixed_fast_attn14_tiered`, `V9Tier { step: PerLaunch, wide_nt: true }`):
/// 100 KiB only on the v9 launches, 64 KiB on the rest, and `mm_tc_v9_nt` (128x128) where the wave rule wins (the head):
/// `test-placa … --pas-v9 --pas-100k --pas-treapta`, last.
pub const TRAIN_513_TIER: &str = " --pas-treapta";

/// P6-280: the same with `wide_nt: false` (no wide head): `test-placa … --pas-v9 --pas-100k --pas-treapta-ingust`, last.
pub const TRAIN_513_TIER_NARROW: &str = " --pas-treapta-ingust";

/// P6-281 (C-168 p.3 P3n, cyber-gpu `be1c428`, note C-168_P3n): suffix of the I9 text when, over `--pas-treapta`, dW
/// goes on `mm_tc_v9n_tn` in #513's fast mixed step (os-523 short dW row: v9n_tn @100k 1.442 ms vs v8n @64k 1.464 ms):
/// `test-placa … --pas-v9 --pas-100k --pas-treapta --pas-dw-v9`, last.
pub const TRAIN_513_DW_V9: &str = " --pas-dw-v9";

/// P6-281: the same plus the wide `mm_tc_v9_tn` where the wave rule wins (the head's dW; `V9TierWide { wide_tn: true }`):
/// `test-placa … --pas-v9 --pas-100k --pas-treapta --pas-dw-lat`, last.
pub const TRAIN_513_DW_WIDE: &str = " --pas-dw-lat";

/// P6-282 (C-168 p.3 P3o, cyber-gpu `f1f8992`, note C-168_P3o, replaces P3n's rule): suffix of the I9 text when, over
/// `--pas-treapta`, dW goes on v9 and #513's fast mixed step is packed with the "after filling" wave rule
/// (`pack_mixed_fast_attn14_tiered_filled`, `V9TierWide { PerLaunch, wide_nt: true, wide_tn: true }`): all narrow v9
/// launches go wide (os-523: `v9_tn` @100k 1.371 ms, the fastest dW). `test-placa … --pas-treapta --pas-v9-plin`, last.
pub const TRAIN_513_DW_FILLED: &str = " --pas-v9-plin";

/// P6-285 (C-168 p.3 P3p, cyber-gpu `caa02a9`, note C-168_P3p, replaces P3o): suffix of the I9 text when, over
/// `--pas-treapta`, #513's fast mixed step is packed with `pack_mixed_fast_attn14_tiered_nt_filled`
/// (`V9TierWide { PerLaunch, wide_nt: true, wide_tn: true }`): the qkv `_nt` launches with the "after filling" rule
/// (13 wide, as P3o) and dW with the old whole-wave rule (only the head on the wide `_tn`, as P3n).
/// `test-placa … --pas-treapta --pas-v9-nt-plin`, last.
pub const TRAIN_513_NT_FILLED: &str = " --pas-v9-nt-plin";

/// P6-293 (C-168 v10 F3b, cyber-gpu `43a11d3`, note C-168_V10_F3b): suffix of the I9 text when P3p's zone is finished by
/// `v10_step::{plan, finish}` (the 13 `_nt` on `mm_tc_v10*` reading f16 copies written in the step by `ln_fwd_h16` and
/// `f16_copy`). `test-placa … --pas-treapta --pas-v9-nt-plin --pas-v10`, last.
pub const TRAIN_513_V10: &str = " --pas-v10";

/// P6-308 (C-168 v10 F4c-a, cyber-gpu `4f6aba9`, note C-168_V10_F4c_cap): with [`TRAIN_513_V10`], the tied head's
/// backward on the F4a programs (`v10_head::{plan, finish}` after `v10_step::finish`): cap-dW on `mm_tc_v10_tn`, cap-dX on
/// `mm_tc_v10n_nn_t2`, one `f16_copy` of `dlogits` after xent. `… --pas-v9-nt-plin --pas-v10 --pas-v10-cap`.
pub const TRAIN_513_V10_CAP: &str = " --pas-v10-cap";

/// P6-308: as [`TRAIN_513_V10_CAP`] with only cap-dW moved (`dx = false`, cap-dX stays on `mm_tc_v7`).
/// `… --pas-v10 --pas-v10-cap-dw`.
pub const TRAIN_513_V10_CAP_DW: &str = " --pas-v10-cap-dw";

/// P6-309 (C-168 v10 F4d, cyber-gpu `52f81ea`, note C-168_V10_F4d_xent-h16): with [`TRAIN_513_V10_CAP`], `eroarea` on
/// `xent_h16` (it writes the f16 copy of dY), the head's `f16_copy` out of the step. `… --pas-v10 --pas-v10-cap
/// --pas-v10-cap-x16`.
pub const TRAIN_513_V10_CAP_X16: &str = " --pas-v10-cap-x16";

/// P6-310 (C-168 v10 F4e, cyber-gpu `91ae844`, note C-168_V10_F4e_xent-o16): with [`TRAIN_513_V10_CAP_X16`], `eroarea`
/// on `xent_o16` (only the f16 copy of dY; dY f32 no longer written). `… --pas-v10-cap --pas-v10-cap-x16
/// --pas-v10-cap-o16`.
pub const TRAIN_513_V10_CAP_O16: &str = " --pas-v10-cap-o16";

/// P6-315 (C-168 v10 F4f, cyber-gpu `d53c018`, note C-168_V10_F4f_xent-r): with [`TRAIN_513_V10_CAP_O16`], `eroarea`
/// on `xent_r` (each row of logits read once, in registers; same bits as `xent_o16`). `… --pas-v10 --pas-v10-cap-r`
/// (the f16 head comes by default) or `… --pas-v10-cap-o16 --pas-v10-cap-r`.
pub const TRAIN_513_V10_CAP_R: &str = " --pas-v10-cap-r";

/// P6-323 (C-168 v10 F4h, cyber-gpu `7f03562`, note C-168_V10_F4h_xent-r3): [`TRAIN_513_V10_CAP_R`] with `eroarea` on
/// `xent_r3` (no per-element masks for rows of 16 384, 79 registers instead of 199; same bits as `xent_r`), in its place.
/// `… --pas-v10 --pas-v10-cap-r3` (the f16 head and `-opt2` come by default) or `… --pas-v10-cap-o16 --pas-v10-cap-r3`.
/// P6-330 (cyber-gpu `dbbee86`, note C-157_OS567_r3-dy): a bare `--pas-v10` gets this by default; `--pas-v10
/// --pas-v10-cap-r` is the witness.
pub const TRAIN_513_V10_CAP_R3: &str = " --pas-v10-cap-r3";

/// P6-313 (cyber-gpu `1b14bc1`, note C-157_OS553_cap-f16): right after [`TRAIN_513_V10`], the old witness: the v10 step
/// without the f16 head (as os-553's `--pas-v10`). Without any head choice the row gets the whole f16 head by default.
pub const TRAIN_513_V10_NO_CAP: &str = " --pas-v10-fara-cap";

/// P6-313 (note C-157_OS553_q8-v2-f3d): right after [`TRAIN_513_Q8`], the old witness with `q8_cols_t` v1. Without it
/// (and without [`TRAIN_513_Q8_V2`]) the row gets `--pas-q8-v2` by default.
pub const TRAIN_513_Q8_V1: &str = " --pas-q8-v1";

/// P6-412 (C191-3): `--baza` as the first option -> [`BASE_CHAIN`], then the rest of the row; any other row unchanged
/// (a `--baza` anywhere else is not an option, so the order check refuses it).
fn expand_base<'a>(flags: &[&'a str]) -> Vec<&'a str> {
    let mut v = Vec::with_capacity(flags.len() + BASE_CHAIN.len());
    match flags.split_first() {
        Some((first, rest)) if *first == BASE_WORD => {
            v.extend(BASE_CHAIN.iter().map(|x| x.trim()));
            v.extend_from_slice(rest);
        }
        _ => v.extend_from_slice(flags),
    }
    v
}

/// P6-313: the row's options with the defaults written in: after a bare `--pas-v10` (no head choice next) the whole f16
/// head (F4c + F4d + F4e; os-553: same numbers, −2,82 ms per step), after a bare `--pas-q8` (no `-v1` / `-v2` next)
/// `--pas-q8-v2`. Explicit rows stay as they are. (`tools/verifica-rand.py` copies this function too.)
fn expand_defaults<'a>(flags: &[&'a str]) -> Vec<&'a str> {
    let mut v = Vec::with_capacity(flags.len() + 3);
    let mut bare_v10 = false;
    for (i, f) in flags.iter().enumerate() {
        v.push(*f);
        let next = flags.get(i + 1).copied().unwrap_or("");
        if *f == TRAIN_513_V10.trim()
            && ![TRAIN_513_V10_NO_CAP, TRAIN_513_V10_CAP, TRAIN_513_V10_CAP_DW].iter().any(|x| x.trim() == next)
        {
            v.extend([TRAIN_513_V10_CAP, TRAIN_513_V10_CAP_X16, TRAIN_513_V10_CAP_O16].iter().map(|x| x.trim()));
            bare_v10 = true;
            // P6-320 (cyber-gpu `229e821`, note C-157_OS557_xent-r): `xent_r` too (os-557: −0,42 ms, same numbers), unless
            // the row names it; the witness is the long row `--pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16`.
            // P6-323: `--pas-v10-cap-r3` named in its place keeps `xent_r` out.
            // P6-330 (cyber-gpu `dbbee86`, note C-157_OS567_r3-dy): the default is now `xent_r3` (os-566 (c): −0,314 ms,
            // same numbers); the witness `--pas-v10 --pas-v10-cap-r` keeps `xent_r`.
            if next != TRAIN_513_V10_CAP_R.trim() && next != TRAIN_513_V10_CAP_R3.trim() {
                v.push(TRAIN_513_V10_CAP_R3.trim());
            }
        }
        // P6-316 (cyber-gpu `cafb234`, note C-157_OS554): `--pas-q8-v10` comes with `--pas-q8-v2` (explicit or by
        // default) unless the row names it or the old witness `--pas-q8-fara-v10`; the v1 witness keeps no default.
        let no_head_choice = ![TRAIN_513_Q8_V10, TRAIN_513_Q8_NO_V10].iter().any(|x| x.trim() == next);
        // P6-319 (cyber-gpu `6d10368`, note C-157_OS558_q8-cap): the f16 head `--pas-q8-cap` comes with every
        // `--pas-q8-v10` over `-v2` / `-v3` (explicit or by default) unless the row names it or the witness
        // `--pas-q8-fara-cap`; the v1 witness keeps no default.
        let no_cap_choice = ![TRAIN_513_Q8_CAP, TRAIN_513_Q8_NO_CAP].iter().any(|x| x.trim() == next);
        // P6-320 (cyber-gpu `c65a349`, note C-157_OS561_q8-v3): a bare `--pas-q8` gets `--pas-q8-v3` (os-561: −3,39 ms,
        // same numbers) in place of `-v2`; `--pas-q8-v2` stays as the witness.
        if *f == TRAIN_513_Q8.trim() && ![TRAIN_513_Q8_V1, TRAIN_513_Q8_V2, TRAIN_513_Q8_V3].iter().any(|x| x.trim() == next) {
            // The old witness `--pas-q8 --pas-q8-fara-v10` (as os-555) stays on `-v2`.
            v.push(if next == TRAIN_513_Q8_NO_V10.trim() { TRAIN_513_Q8_V2.trim() } else { TRAIN_513_Q8_V3.trim() });
            if no_head_choice {
                v.push(TRAIN_513_Q8_V10.trim());
                if no_cap_choice {
                    v.push(TRAIN_513_Q8_CAP.trim());
                }
            }
        }
        if *f == TRAIN_513_Q8_V2.trim() && no_head_choice {
            v.push(TRAIN_513_Q8_V10.trim());
            if no_cap_choice {
                v.push(TRAIN_513_Q8_CAP.trim());
            }
        }
        // P6-317: `--pas-q8-v3` (in place of `-v2`) keeps the head on v10 by default too.
        if *f == TRAIN_513_Q8_V3.trim() && next != TRAIN_513_Q8_V10.trim() {
            v.push(TRAIN_513_Q8_V10.trim());
            if no_cap_choice {
                v.push(TRAIN_513_Q8_CAP.trim());
            }
        }
        if *f == TRAIN_513_Q8_V10.trim()
            && no_cap_choice
            && v.len() >= 2
            && [TRAIN_513_Q8_V2, TRAIN_513_Q8_V3].iter().any(|x| x.trim() == v[v.len() - 2])
        {
            v.push(TRAIN_513_Q8_CAP.trim());
        }
    }
    // P6-322 (cyber-gpu `ace3000`, note C-157_OS561_opt2): a bare `--pas-v10` gets `--pas-v10-opt2` too (os-561: −0,30 ms,
    // same numbers), right after its head (`--pas-v10-cap-r`), unless the row names `-opt`, `-opt2` or the witness
    // `--pas-v10-fara-opt2`.
    if bare_v10 && ![TRAIN_513_V10_OPT, TRAIN_513_V10_OPT2, TRAIN_513_V10_NO_OPT2].iter().any(|x| v.contains(&x.trim())) {
        if let Some(k) = v.iter().position(|x| *x == TRAIN_513_V10_CAP_R.trim() || *x == TRAIN_513_V10_CAP_R3.trim()) {
            v.insert(k + 1, TRAIN_513_V10_OPT2.trim());
        }
    }
    let has = |v: &[&str], x: &str| v.contains(&x.trim());
    // P6-335 (cyber-gpu `dee88b2`, note C-157_OS571_q8-wq): a `--pas-q8` over `-v2` / `-v3` gets `--pas-q8-wq` (os-571:
    // −2,06 ms, same numbers) right after its head option, unless the row names `-wq`, the witness `--pas-q8-fara-wq`,
    // or `-rcm` / `-dy` (never with `-wq`).
    if has(&v, TRAIN_513_Q8)
        && (has(&v, TRAIN_513_Q8_V2) || has(&v, TRAIN_513_Q8_V3))
        && ![TRAIN_513_Q8_WQ, TRAIN_513_Q8_NO_WQ, TRAIN_513_Q8_RCM, TRAIN_513_Q8_DY].iter().any(|x| has(&v, x))
    {
        if let Some(k) = v.iter().position(|x| *x == TRAIN_513_Q8_CAP.trim() || *x == TRAIN_513_Q8_NO_CAP.trim()) {
            v.insert(k + 1, TRAIN_513_Q8_WQ.trim());
        }
    }
    // P6-341 (C-173 1a, centre 4 dec 14:25: os-579 −2,62 ms, same numbers): a row with `--pas-q8-wq` (explicit or by
    // default) gets `--pas-q8-wqa` right after it, unless the row names `-wqa` or the witness `--pas-q8-fara-wqa`.
    if has(&v, TRAIN_513_Q8_WQ) && ![TRAIN_513_Q8_WQA, TRAIN_513_Q8_NO_WQA].iter().any(|x| has(&v, x)) {
        if let Some(k) = v.iter().position(|x| *x == TRAIN_513_Q8_WQ.trim()) {
            v.insert(k + 1, TRAIN_513_Q8_WQA.trim());
        }
    }
    // P6-344 (cyber-gpu `7c7f7cc`, note C-157_OS588: os-588 −1,39 ms, same numbers; the centre's rule ≥ 0,8 ms): a row
    // with `--pas-q8-wqa` (explicit or by default) gets `--pas-q8-cst` right after it, unless the row names `-cst` or the
    // witness `--pas-q8-fara-cst`.
    if has(&v, TRAIN_513_Q8_WQA) && ![TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST].iter().any(|x| has(&v, x)) {
        if let Some(k) = v.iter().position(|x| *x == TRAIN_513_Q8_WQA.trim()) {
            v.insert(k + 1, TRAIN_513_Q8_CST.trim());
        }
    }
    // P6-353 (cyber-gpu `4cf8145`, note C-157_OS595_pmax-implicit: os-595 −1,36 ms, same losses; the rule ≥ 0,8 ms): a row
    // with `--pas-q8-wqa` (explicit or by default) gets `--pas-q8-pmax` at its place (right after the last of `-wqa`,
    // `-cst` / its witness, `-lns`, `-pp`), unless the row names `-pmax`, `-pmax2`, the witness `--pas-q8-fara-pmax`, or an
    // option the driver never mixes with it (`-wsf`, `-csw`, `-pf`): then the step stays as before.
    if has(&v, TRAIN_513_Q8_WQA)
        && ![TRAIN_513_Q8_PMAX, TRAIN_513_Q8_PMAX2, TRAIN_513_Q8_NO_PMAX, TRAIN_513_Q8_WSF, TRAIN_513_Q8_CSW, TRAIN_513_Q8_PF].iter().any(|x| has(&v, x))
    {
        let at = [TRAIN_513_Q8_WQA, TRAIN_513_Q8_CST, TRAIN_513_Q8_NO_CST, TRAIN_513_Q8_LNS, TRAIN_513_Q8_PP]
            .iter()
            .filter_map(|x| v.iter().position(|y| *y == x.trim()))
            .max();
        if let Some(k) = at {
            v.insert(k + 1, TRAIN_513_Q8_PMAX.trim());
        }
    }
    // P6-335 (cyber-gpu `466d31c`, note C-157_OS576_attn-v5): a `--pas-q8` / `--pas-v10` row with `--atentie-ds` gets
    // `--pas-atentie-v5` (os-576: −0,31 ms, same numbers) at its place, unless the row names `-v5`, `-v6` or the witness
    // `--pas-atentie-fara-v5`.
    if (has(&v, TRAIN_513_Q8) || has(&v, TRAIN_513_V10))
        && has(&v, TRAIN_513_ATTN_DS)
        && ![TRAIN_513_ATTN_V5, TRAIN_513_ATTN_V6, TRAIN_513_ATTN_NO_V5].iter().any(|x| has(&v, x))
    {
        let rank = |x: &str| BOARD_OPTIONS.iter().position(|y| y.trim() == x);
        let r5 = rank(TRAIN_513_ATTN_V5.trim());
        let k = v.iter().position(|x| rank(x).is_some_and(|r| Some(r) > r5)).unwrap_or(v.len());
        v.insert(k, TRAIN_513_ATTN_V5.trim());
    }
    v
}

/// P6-309 (C-168 v10 F3d, cyber-gpu `52f81ea`, note C-168_V10_F3d_opt-h16): over [`TRAIN_513_V10`] (and the head),
/// `opt:pas` on `opt_step_h16` (it writes the f16 weight copies), the 13 weight `f16_copy` once before step 1.
/// `… --pas-v10 [--pas-v10-cap [--pas-v10-cap-x16] | --pas-v10-cap-dw] --pas-v10-opt`.
pub const TRAIN_513_V10_OPT: &str = " --pas-v10-opt";

/// P6-318 (C-168 v10 F3e, cyber-gpu `4f764a4`, note C-168_V10_F3e_opt-h16-v2): [`TRAIN_513_V10_OPT`] with `opt:pas` on
/// `opt_step_h16_v2` (`v10_opt::finish_v2`: the table read once per warp, a vote, 4 shuffles; same bits), in its place.
/// `… --pas-v10 [--pas-v10-cap …] --pas-v10-opt2`.
pub const TRAIN_513_V10_OPT2: &str = " --pas-v10-opt2";

/// P6-322 (cyber-gpu `ace3000`, note C-157_OS561_opt2): the witness without `opt_step_h16_v2` — a bare `--pas-v10` gets
/// [`TRAIN_513_V10_OPT2`] by default (os-561: −0,30 ms, same numbers); this keeps `opt:pas` on `opt_step` as before.
/// At the same place as `--pas-v10-opt` / `--pas-v10-opt2`: `… --pas-v10 --pas-v10-fara-opt2`.
pub const TRAIN_513_V10_NO_OPT2: &str = " --pas-v10-fara-opt2";

/// P6-301 (C-169 S4d, cyber-gpu `7a61c9e`, note C-169_S4d_pas-q8): suffix of the I9 text when P3p's zone is finished by
/// `q8_train::{plan, finish}` (the 48 Linear of #513 on int8, as Kronos's Q3). `test-placa … --pas-v9-nt-plin --pas-q8`.
pub const TRAIN_513_Q8: &str = " --pas-q8";

/// P6-301 (C-169 S2b, same note §5): with [`TRAIN_513_Q8`], `q8_cols_t` on `q8_cols_t_v2`. `… --pas-q8 --pas-q8-v2`.
pub const TRAIN_513_Q8_V2: &str = " --pas-q8-v2";

/// P6-317 (C-169 S2c, cyber-gpu `cc7cbd5`, note C-169_S2c_q8-cols-t-v3): with [`TRAIN_513_Q8`], `q8_cols_t` on
/// `q8_cols_t_v3` (the column maximum on all 256 threads; same bits as v2) in place of v2. `… --pas-q8 --pas-q8-v3`.
pub const TRAIN_513_Q8_V3: &str = " --pas-q8-v3";

/// P6-302 (C-169 S4e, cyber-gpu `2ffe510`, note C-169_S4e_pas-q8-v10): with [`TRAIN_513_Q8`], the tied head on
/// `mm_tc_v10_nt` (`q8_train::plan_v10_head`, v10's finish first). `… --pas-q8 [--pas-q8-v2] --pas-q8-v10`.
pub const TRAIN_513_Q8_V10: &str = " --pas-q8-v10";

/// P6-316 (cyber-gpu `cafb234`, note C-157_OS554): right after [`TRAIN_513_Q8_V2`], the old witness: the 8-bit step without
/// the head on v10 (as os-555's `--pas-q8`). Without it `--pas-q8 [--pas-q8-v2]` gets `--pas-q8-v10` by default.
pub const TRAIN_513_Q8_NO_V10: &str = " --pas-q8-fara-v10";

/// P6-316 (C-169 F4q, cyber-gpu `f4a9de2`, note C-169_F4q_pas-q8-cap-f16): with [`TRAIN_513_Q8_V10`], the f16 head of the
/// f16 path over the 8-bit step (cap-dW / cap-dX on v10, `eroarea` on `xent_o16`), before `q8_train::finish`.
/// `… --pas-q8 --pas-q8-cap` (v2 and v10 by default) or `… --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap`.
pub const TRAIN_513_Q8_CAP: &str = " --pas-q8-cap";

/// P6-319 (cyber-gpu `6d10368`, note C-157_OS558_q8-cap): right after [`TRAIN_513_Q8_V10`], the witness without the f16
/// head (as os-560's `--pas-q8`). Without it `--pas-q8 [--pas-q8-v2 | --pas-q8-v3] [--pas-q8-v10]` gets `--pas-q8-cap`.
pub const TRAIN_513_Q8_NO_CAP: &str = " --pas-q8-fara-cap";

/// P6-320 (C-169 S5-B, cyber-gpu `c65a349`, note C-169_S5B_q8-rows-cm): with [`TRAIN_513_Q8`] over `-v2` / `-v3`, the
/// weight copies on `q8_rows_cm` (`q8_rows` + `q8_colmax` in one pass, 96 launches in place of 144; same bits in
/// SIMULARE) through `q8_train::finish_rows_cm`. Last of the 8-bit group: right after `--pas-q8-cap` or
/// `--pas-q8-fara-cap`. `… --pas-q8 --pas-q8-rcm` (v3, v10 and the head by default).
pub const TRAIN_513_Q8_RCM: &str = " --pas-q8-rcm";

/// P6-326 (C-169 S6, cyber-gpu `502ee0d`, note C-169_S6_q8-dy-cm): with [`TRAIN_513_Q8`] over `-v2` / `-v3`, the dY of every
/// dX / dW pair read once through `q8_train::finish_dy_cm` (`q8_rows_cm` in the dX job, no `q8_colmax(dY)` in the dW job:
/// 48 launches fewer per step at #513, the same bits in SIMULARE). Last of the 8-bit group: right after `--pas-q8-cap`,
/// `--pas-q8-fara-cap` or `--pas-q8-rcm` (then the weight copies stay on `q8_rows_cm` too). `… --pas-q8 --pas-q8-dy`.
pub const TRAIN_513_Q8_DY: &str = " --pas-q8-dy";

/// P6-327 (C-169 S7, cyber-gpu `34e9463`, note C-169_S7_mm-s8-pf): with [`TRAIN_513_Q8`], the four 8-bit products on their
/// `_pf` twins (`mm_s8_v9::PF_PROGRAMS`: the ending's reads one piece ahead; the same QMD fields, the same bits in
/// SIMULARE). Last of the 8-bit group, right after any of its options. `… --pas-q8 [--pas-q8-rcm] [--pas-q8-dy] --pas-q8-pf`.
pub const TRAIN_513_Q8_PF: &str = " --pas-q8-pf";

/// P6-329 (C-173 1b, cyber-gpu `c8a8915`, note C-173_1b_q8-wq): with [`TRAIN_513_Q8`] over `-v2` / `-v3`, the int8 copies
/// of all the weight matrices in 3 launches (`q8_wmax`, `q8_wscale`, `q8_wq` over one 3 KiB table; `q8_train::finish_wq`)
/// in place of 144; the same bits in SIMULARE. At the place of `--pas-q8-rcm` (right after `--pas-q8-cap` /
/// `--pas-q8-fara-cap`), so never with `-rcm` / `-dy`; `--pas-q8-pf` may follow. `… --pas-q8 --pas-q8-wq [--pas-q8-pf]`.
pub const TRAIN_513_Q8_WQ: &str = " --pas-q8-wq";

/// P6-334 (C-173 1a step 1, cyber-gpu `85f11f3`, note C-173_1a_q8-wqa): with [`TRAIN_513_Q8_WQ`], dY and X of every dX / dW
/// pair rounded on the same three programs (`q8_train::finish_wq_dyx`, a 2-entry table per pair): 7 -> 5 launches per pair,
/// the same bits in SIMULARE. Right after `--pas-q8-wq`; `--pas-q8-pf` may follow. `… --pas-q8-wq --pas-q8-wqa [--pas-q8-pf]`.
pub const TRAIN_513_Q8_WQA: &str = " --pas-q8-wqa";

/// P6-341 (C-173 1a, os-579: −2,62 ms, same numbers): a row with [`TRAIN_513_Q8_WQ`] (explicit or by default) gets
/// [`TRAIN_513_Q8_WQA`] by default; this witness at its place keeps the pairs on the old rounding: `… --pas-q8-wq
/// --pas-q8-fara-wqa` (or `… --pas-q8 --pas-q8-fara-wqa`, `-wq` by default).
pub const TRAIN_513_Q8_NO_WQA: &str = " --pas-q8-fara-wqa";

/// P6-335 (cyber-gpu `dee88b2`, note C-157_OS571_q8-wq): a bare `--pas-q8` gets [`TRAIN_513_Q8_WQ`] by default (os-571:
/// −2,06 ms, same numbers); this witness at its place keeps the old weight copies: `… --pas-q8 --pas-q8-fara-wq`.
pub const TRAIN_513_Q8_NO_WQ: &str = " --pas-q8-fara-wq";

/// P6-335 (C-173 1a step 2, cyber-gpu `c1aac27`, note C-173_1a2_q8-cst): over the 8-bit step, the second pass of every
/// split column sum (98 `colsum` launches at #513) in one `colsum_tab` launch right before the first `gnorm`
/// (`q8_train::finish_cst`), the same bits in SIMULARE. In the 8-bit group, after `-wq` / `-wqa`, before `-pf`:
/// `… --pas-q8 [--pas-q8-wqa] --pas-q8-cst [--pas-q8-pf]`.
pub const TRAIN_513_Q8_CST: &str = " --pas-q8-cst";

/// P6-344 (cyber-gpu `7c7f7cc`, note C-157_OS588: os-588 −1,39 ms, same numbers; the centre's rule ≥ 0,8 ms): a row with
/// [`TRAIN_513_Q8_WQA`] (explicit or by default) gets [`TRAIN_513_Q8_CST`] right after it by default; this witness at its
/// place keeps the column sums' second pass as before: `… --pas-q8 --pas-q8-fara-cst` (`-wq -wqa` by default).
pub const TRAIN_513_Q8_NO_CST: &str = " --pas-q8-fara-cst";

/// P6-337 (C-169 §65, cyber-gpu `1421e46`, note C-169_S65_q8-csw): over `-wqa` and `-cst`, the bias column sums of the
/// dX / dW pairs made by the pair's own `q8_wmax_cs` (48 `colsum_part` out at #513), the same bits in SIMULARE.
/// `… --pas-q8-wqa --pas-q8-cst --pas-q8-csw [--pas-q8-lns] [--pas-q8-pf]`.
pub const TRAIN_513_Q8_CSW: &str = " --pas-q8-csw";

/// P6-337 (C-169 §67, cyber-gpu `0ff732d`, note C-169_S67_q8-lns): over `-cst` (with or without `-csw`), the 24
/// `ln_back_res` on `ln_back_res_cs`, which also makes dgamma / dbeta (24 `colsum_part` out at #513), the same bits in
/// SIMULARE. `… --pas-q8-cst [--pas-q8-csw] --pas-q8-lns [--pas-q8-pf]`.
pub const TRAIN_513_Q8_LNS: &str = " --pas-q8-lns";

/// P6-340 (C-169 §70, cyber-gpu `f6c6318`, note C-169_S70_mm-s8-pp): the last rewrite of the 8-bit step — every product
/// still on plain `mm_s8_v9n_nt_rs` (96 at #513) on the persistent `mm_s8_v9n_nt_rs_pp` (`q8_train::finish_pp`: in the
/// QMD only the program address, the registers and the grid; two words in the cbuf), the same bits in SIMULARE. Right
/// after any 8-bit option, never with `-pf`: `… --pas-q8-wqa --pas-q8-cst [--pas-q8-csw] [--pas-q8-lns] --pas-q8-pp`.
pub const TRAIN_513_Q8_PP: &str = " --pas-q8-pp";

/// P6-342 (C-169 §72 (U), cyber-gpu `84380c2`, note C-169_S72_q8-wsu): every `q8_wscale` launch of the 8-bit step on
/// `q8_wscale_u` (8 reads in flight, the same scales; `q8_train::finish_wsu`, the last rewrite: in the QMD only the
/// address and the registers, the list unchanged), the same bits in SIMULARE. Over `-wqa`, right after `-cst` / `-csw` /
/// `-lns` / `-pp`, never with `-wsf` or `-pf`: `… --pas-q8-wqa --pas-q8-cst --pas-q8-wsu`.
pub const TRAIN_513_Q8_WSU: &str = " --pas-q8-wsu";

/// P6-342 (C-169 §72 (F), cyber-gpu `74edfa0`, note C-169_S72_q8-wsf): every `q8_wmax` + `q8_wscale` pair of the same
/// table in one `q8_wmax_sc` launch (atomic strip tickets; the last block of a strip makes its scales; `finish_wsf`,
/// the last rewrite; 591 -> 542 launches at #513 over `-wqa`), the same bits in SIMULARE. At the place of `-wsu`
/// (never both), never with `-pf`: `… --pas-q8-wqa --pas-q8-cst --pas-q8-wsf`.
pub const TRAIN_513_Q8_WSF: &str = " --pas-q8-wsf";

/// P6-343 (C-169 §75, cyber-gpu `d1c50c6`, note C-169_S75_q8-rw): every `ln_fwd_q8` launch on `ln_fwd_q8_w` and every
/// `q8_rows` rounding on `q8_rows_w` (one warp per row, blocks of 32, no barrier, no shared memory; `finish_rows_w`, the
/// very last rewrite; grid, cbuf and list unchanged), the same bits in SIMULARE. Right after any 8-bit option, last:
/// `… --pas-q8 [--pas-q8-cst …] --pas-q8-rw`.
pub const TRAIN_513_Q8_RW: &str = " --pas-q8-rw";

/// P6-345 (C-169 §77 / §80, cyber-gpu `a0abc4a`, note C-169_S77_q8-pmax): the 24 producers of the `-wqa` pairs' dY / X on
/// their `_pm` twins (`mm_s8_v9n_nt_rs_gelu_pm` / `_geluf_pm`, which also write the partial maxima) and the pairs on a new
/// table (`q8_wmax` with fewer blocks, `q8_wscale` -> `q8_wscale_g`; `finish_pmax`; list unchanged), the same bits in
/// SIMULARE. Over `-wqa`, after `-cst` / `-pp`, before `-wsu` / `-rw`; never with `-csw`, `-wsf`, `-pf`:
/// `… --pas-q8 --pas-q8-pmax` (`-wq -wqa -cst` by default).
pub const TRAIN_513_Q8_PMAX: &str = " --pas-q8-pmax";

/// P6-346 (C-169 §81 / §83, cyber-gpu `ae0ea92`, note C-169_S81_q8-pmax2): [`TRAIN_513_Q8_PMAX`] plus the 24 attention
/// launches that write a pair's X / dY on their `_pm` twins (`attn_fwd_tc_pm`, `attn_back_tile_tc16_v4_pm`;
/// `finish_pmax_attn`; list unchanged), the same bits as `-pmax` in SIMULARE. At the place of `-pmax`, never with it; its
/// witness is `-pmax`: `… --pas-q8 --pas-q8-pmax2`.
pub const TRAIN_513_Q8_PMAX2: &str = " --pas-q8-pmax2";

/// P6-353 (cyber-gpu `4cf8145`, note C-157_OS595_pmax-implicit: os-595 −1,36 ms, same losses; the rule ≥ 0,8 ms): a row
/// with [`TRAIN_513_Q8_WQA`] gets [`TRAIN_513_Q8_PMAX`] by default; this witness at its place keeps the pairs' maxima as
/// before os-595: `… --pas-q8 --pas-q8-fara-pmax` (`-wq -wqa -cst` by default). `-wsu`, `-wsf`, `-rw`, `-pf` may follow.
pub const TRAIN_513_Q8_NO_PMAX: &str = " --pas-q8-fara-pmax";

/// P6-331 (C-173 (2) step A1, cyber-gpu `c2755d5`, note C-173_A1_attn0-v5): with [`TRAIN_513_ATTN_DS`], the step's 12 dS
/// launches on `attn_back_tile0_tc_v5` in place of `attn_back_tile0_tc_v4` (no zeros right of the diagonal tile; same
/// numbers in SIMULARE). After the whole step group: `… --atentie-ds … [--pas-q8 … | --pas-v10 …] --pas-atentie-v5`.
pub const TRAIN_513_ATTN_V5: &str = " --pas-atentie-v5";

/// P6-333 (C-173 (2) step A2, cyber-gpu `61ffcc8`, note C-173_A2_attn0-v6): with [`TRAIN_513_ATTN_DS`], the step's 12 dS
/// launches on `attn_back_tile0_tc_v6` (v5 without dP in memory; same numbers in SIMULARE). At the place of
/// `--pas-atentie-v5`, never with it: `… --atentie-ds … [--pas-q8 … | --pas-v10 …] --pas-atentie-v6`.
pub const TRAIN_513_ATTN_V6: &str = " --pas-atentie-v6";

/// P6-335 (cyber-gpu `466d31c`, note C-157_OS576_attn-v5): a `--pas-q8` / `--pas-v10` row with `--atentie-ds` gets
/// [`TRAIN_513_ATTN_V5`] by default (os-576: −0,31 ms, same numbers); this witness at its place keeps dS on v4.
pub const TRAIN_513_ATTN_NO_V5: &str = " --pas-atentie-fara-v5";

/// P6-398 (C-173 p.3 step F1, cyber-gpu `cc77361`, note C-173_F1_attn-fwd-f1): the step's forward attention on
/// `attn_fwd_tc_f1` in `attn_fwd_tc`'s slot (S kept from pass 1, one product fewer per key tile; the same bits in
/// SIMULARE; `_f1_pm` with `--pas-q8-pmax2`). After the dS choice, in a row with `--pas-atentie-fwd-tc`:
/// `… --pas-q8 … [--pas-atentie-v5] --pas-atentie-f1 --date-reale --lot-513 6`.
pub const TRAIN_513_ATTN_F1: &str = " --pas-atentie-f1";

/// P6-398 (C-173 p.3 step D1, cyber-gpu `ff742c6`, note C-173_D1_attn-ds-f16): dS written directly in f16 half-rows
/// (`attn_back_tile0_tc_h16`, in place of v4 / v5) and dQ / dK / dV reading them (`attn_back_tile_tc16_h16`, in
/// `tc16_v4`'s slot; `_h16_pm` with `--pas-q8-pmax2`) — both at once, only with `--atentie-v4` and `--atentie-ds` and T a
/// multiple of 64. Never with `-v6` or the witness: `… --pas-q8 … [--pas-atentie-v5] [--pas-atentie-f1] --pas-atentie-h16 …`.
pub const TRAIN_513_ATTN_H16: &str = " --pas-atentie-h16";

/// P6-405 (C-173 F step F-e, cyber-gpu `7501050`, note C-173_Fe_pas-atentie-fa): the step's attention on FlashAttention
/// F7 (`attn_fwd_fa`, `attn_dsum`, `attn_back_kv_fa`, `attn_back_tile_tc16_h16_dq`; P is no longer kept, the row
/// log-sum-exp in its place, arena lot 6 4 689 -> 3 827 MiB, +12 launches per step). Only in a `--pas-q8` row with the
/// whole attention on the f16 circuits (`--atentie-tc16 --atentie-v4 --atentie-ds --pas-atentie-fwd-tc`), at the end of
/// the step group (after the dS choice); never with `-f1`, `-h16`, `-v6`, `--pas-q8-pmax2` or `--pas-q8-adunare-2`:
/// `… --pas-q8 … [--pas-atentie-v5] --pas-atentie-fa [--date-reale] --lot-513 N`.
pub const TRAIN_513_ATTN_FA: &str = " --pas-atentie-fa";

/// P6-366 (C-170 G3 b steps 2c + 2d, cyber-gpu `2fbd9e4`, note C-170_G3_adunarea-cu-capul-v10): the batch accumulation N = 2
/// on the `--pas-q8` step (the head on v10 included): every step is an N = 2 step on the same batch twice (chain A on
/// `g = acc` up to the optimizer, chain G up to it, `g = acc + g`, the optimizer on S·2); the witness is the same row
/// without it (the rows alternate in one start: same losses, the norm res[0] exactly 2 ×). After the 8-bit group and the attention's dS choice, in a row with
/// `--doua-locuri`: `… --pas-q8 … [--pas-atentie-v5] --pas-q8-adunare-2 --date-reale --lot-513 6`.
pub const TRAIN_513_Q8_ACCUM2: &str = " --pas-q8-adunare-2";

/// P6-190 (C-165, cyber-gpu `a98298e`, note C-165_cursa-mm): suffix of the I9 text when, after #513's steps, the night
/// race of `mm_train_tile`'s variants runs on every `mm_train` shape of the step:
/// `test-placa … --antrenare-513 --placi3 --mm-placi [--colsum-impartit] --cursa-mm`, last.
pub const TRAIN_513_RACE: &str = " --cursa-mm";

/// P6-195 (cyber-gpu `edc3ae3`, note C-165_os413_64x64k8, proposal 3): suffix of the I9 text when, instead of the big
/// race, only `mm_tv_64x64k8` runs beside the witness on the qkv shape, mapped with the tail page (did os-413's hang come
/// from the instruction prefetch past the end of the code?):
/// `test-placa … --mm-placi [--colsum-impartit] --cursa-mm --proba-64k8`, last.
pub const TRAIN_513_PROBE_64K8: &str = " --proba-64k8";

/// P6-201 (cyber-gpu `54f5ab8`, note C-165_proba-ocuparii): suffix of the I9 text when, instead of the big race, the
/// occupancy probe runs on the qkv shape (the QMD's SM shared-memory step 8/16/32/64 KiB, `occupancy::PROBE`):
/// `test-placa … --mm-placi [--colsum-impartit] --cursa-mm --ocupare`, last.
pub const TRAIN_513_OCCUPANCY: &str = " --ocupare";

/// P6-178 (cyber-gpu `d173a59`, note C-157_P2s): suffix of the I9 text when the resident run is done twice — the batch
/// and the results through the VRAM window, then through pinned RAM (7 copies in the step's list) — and compared bit for
/// bit: `test-placa … --antrenare-mini --vram --lot-ram`, always last, only right after `--vram`.
pub const TRAIN_RAM: &str = " --lot-ram";

/// P6-261 (C-168 p.2, Adrian 27 Nov): suffix of the I9 text when #513's step runs on Kronos's real data — #513's own start
/// weights from the stick (`/usb/antrenare/pas_de_aur_513`, SHA-256 checked), the batches of oracle S141 (seed 1134, the
/// positions of steps 1 and 10 checked against `loturi.i64`), AdamW lr 5e-5 — and is judged against S141 on steps 1–10:
/// `test-placa … --antrenare-513 … --date-reale [--lot-513 6]`, last (only batch 2 or 6 were measured by Kronos).
pub const DATE_REALE: &str = " --date-reale";

/// P6-291 (C-170 U1 a, Adrian 30 Nov 14:39 `viteza maxima continua aprobata`): suffix of the I9 text when the max-speed
/// request is sent again in the middle of #513's steps (after half of them), so the same steps run outside the window
/// and inside it in one power-on: `test-placa --tablou-viteza … --antrenare-513 … [--date-reale] --viteza-513 [--lot-513 N]`,
/// last. Only with that decision line in DECIZII.md (without it the request is not sent again and the report says so).
pub const VITEZA_513: &str = " --viteza-513";

/// P6-291: the words of Adrian's decision line (DECIZII.md, 30 Nov 14:39) that let the request be sent again in a chain.
pub const PHRASE_CONTINUOUS: &str = "viteza maxima continua aprobata";

/// P6-425: the same decision as it reads in DECIZII.md's „În vigoare acum” since the cleanup of 8 Dec (point 14,
/// with diacritics: „viteza maximă continuă doar cu ceasul termic pornit (30 nov 14:39)”), compared without diacritics.
pub const PHRASE_CONTINUOUS_NOW: &str = "viteza maxima continua doar cu ceasul termic pornit";

/// P6-425: a line with the Romanian diacritics folded (ă/â → a, î → i, ș/ş → s, ț/ţ → t; upper case too).
fn fold_ro(l: &str) -> String {
    l.chars()
        .map(|c| match c {
            'ă' | 'â' => 'a',
            'Ă' | 'Â' => 'A',
            'î' => 'i',
            'Î' => 'I',
            'ș' | 'ş' => 's',
            'Ș' | 'Ş' => 'S',
            'ț' | 'ţ' => 't',
            'Ț' | 'Ţ' => 'T',
            c => c,
        })
        .collect()
}

/// P6-291: a decision line (a list item) of DECIZII.md with [`PHRASE_CONTINUOUS`] (a heading or a quote does not count).
/// P6-425: the 8 Dec cleanup rewrote the decision as a numbered item of „În vigoare acum” (point 14, with diacritics), so
/// the old phrase was no longer in the file and every renewed request stayed off without anyone deciding so; a numbered
/// item (`14. `) counts as a list item too, and [`PHRASE_CONTINUOUS_NOW`] (the decision as written today) as the phrase.
pub fn continuous_boost_found(text: &str) -> bool {
    text.lines().any(|l| {
        let t = l.trim_start();
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        let item = t.starts_with("- ") || (digits > 0 && t[digits..].starts_with(". "));
        let f = fold_ro(l);
        item && (f.contains(PHRASE_CONTINUOUS) || f.contains(PHRASE_CONTINUOUS_NOW))
    })
}

/// P6-139 (C-158 point 5): at most this many board tests in one power-on (the list, the live mode and the hub cycle
/// together). The first one starts with `gpu recupereaza`; the next ones with the reset from inside (FLR) at the start of
/// their chain, the path that passed on the board in os-323 (21 Nov 08:32).
pub const MAX_BOARD_TESTS: usize = 4;
/// P6-139: board tests started in this power-on.
static BOARD_RUNS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// P6-139: set when a test left the board where no other test may start (a cold start is needed): why.
static BOARD_STUCK: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);

/// P6-139: may another board test start, after `done` in this power-on (`stuck` = why the board cannot go on)? `Ok(n)` =
/// it is the n-th (1 = `gpu recupereaza` first, 2.. = the reset from inside); `Err` = why not (nothing touched).
pub fn slot_decision(done: usize, stuck: Option<&str>) -> Result<usize, String> {
    if let Some(why) = stuck {
        return Err(format!(
            "placa nu a revenit dupa un test de mai devreme din aceasta pornire ({}); restul testelor pe placa nu ruleaza, fara alta incercare (trebuie pornire rece)",
            why
        ));
    }
    if done >= MAX_BOARD_TESTS {
        return Err(format!("cel mult {} teste pe placa intr-o pornire (C-158 punctul 5); acesta ar fi al {}-lea", MAX_BOARD_TESTS, done + 1));
    }
    Ok(done + 1)
}

/// P6-139: takes the next board-test slot of this power-on (see [`slot_decision`]).
pub fn board_slot() -> Result<usize, String> {
    use core::sync::atomic::Ordering;
    let stuck = BOARD_STUCK.lock().clone();
    let n = slot_decision(BOARD_RUNS.load(Ordering::SeqCst), stuck.as_deref())?;
    BOARD_RUNS.store(n, Ordering::SeqCst);
    Ok(n)
}

/// P6-139: does this result line leave the board where no other test may start? `Some(why)`.
pub fn stuck_after(result: &str) -> Option<&'static str> {
    if result.contains("trebuie pornire rece") {
        Some("gpu recupereaza nu a adus placa la starea de pornire")
    } else if result.contains("oprit la resetul din interior") {
        Some("resetul din interior nu a coborat WPR2")
    } else {
        None
    }
}

/// P6-413 (C191-4): the line in the test's text before the second run of a row stopped by E10.
pub const E10_RETRY_LINE: &str =
    "E10 la i7-citit (P6-413): o singura reincercare a randului: resetul din interior (FLR), apoi lantul din nou; fara a treia";

/// P6-413 (C191-4): is this first result an E10 stop (the chain recognized GSP-RM halting by itself at `i7-citit`)?
/// Only then is the row run once more. A Booter refusal, any other stop, or a second run: no.
pub fn e10_retry(result: &str) -> bool {
    result.contains("oprit la i7-citit") && result.contains(crate::drivers::gpu_i7::E10_MARK) && !result.contains("E10 la prima incercare")
}

/// P6-413: the result of a row run twice because of E10: the second run's result first (what the row measured).
pub fn e10_retried(first: &str, second: &str) -> String {
    format!("{} (E10 la prima incercare, reincercat o data: {})", second, first.trim())
}

/// P6-139: after a board test: remember when the board cannot go on.
pub fn board_finished(result: &str) {
    if let Some(why) = stuck_after(result) {
        crate::warn!("ciclu: dupa testul pe placa: {}; restul testelor din aceasta pornire se refuza", why);
        *BOARD_STUCK.lock() = Some(String::from(why));
    }
}

/// P6-139: the board tests of this power-on so far.
pub fn board_runs() -> usize {
    BOARD_RUNS.load(core::sync::atomic::Ordering::SeqCst)
}

/// `nth` (P6-139) = which board test of this power-on this is (1 = the first: `gpu recupereaza`; 2.. = the reset from
/// inside at the start of the chain instead).
pub fn board_test(i9: &str, nth: usize) -> (String, String) {
    // P6-663: `--adunare-fara-acc` is the very last word of all, so it is stripped before everything.
    let (i9, no_acc) = match i9.strip_suffix(TRAIN_513_NO_ACC) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-670 (R-4): `--ln-comun` / `--act-comun` come right before it, so they are stripped next.
    let (i9, ln_shared) = match i9.strip_suffix(TRAIN_513_LN_SHARED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, act_shared) = match i9.strip_suffix(TRAIN_513_ACT_SHARED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-657: `--trecere-proba S` is the very last two words of all, so it is stripped before everything.
    let (i9, patch_end_probe) = match i9.rsplit_once(TRAIN_513_PATCH_END_PROBE) {
        Some((head, v)) => match v.parse::<u32>() {
            Ok(x) if PATCH_END_PROBE_RANGE.contains(&x) => (head, x),
            _ => (i9, 0),
        },
        None => (i9, 0),
    };
    // P6-612: `--rata-pe-pas` is the very last word of all, so it is stripped before everything.
    let (i9, lr_per_step) = match i9.strip_suffix(TRAIN_513_LR_PER_STEP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-634: `--din-deoparte N` comes right after `--nefinit-unde`, so it is stripped first of all.
    let (i9, from_aside) = match i9.rsplit_once(TRAIN_513_FROM_ASIDE) {
        Some((head, v)) if head.ends_with(TRAIN_513_NONFINITE_WHERE) => match v.parse::<usize>() {
            Ok(x) if FROM_ASIDE_RANGE.contains(&x) => (head, x),
            _ => (i9, 0),
        },
        _ => (i9, 0),
    };
    // C-210 (18:01): `--scara-513 S` comes after `--nefinit-unde`, so it is stripped first of all.
    let (i9, scale_s) = match i9.rsplit_once(TRAIN_513_SCALE) {
        Some((head, v)) => match v.parse::<u32>() {
            Ok(x) => (head, x),
            Err(_) => (i9, 0),
        },
        None => (i9, 0),
    };
    // C-210 (15:49 / 16:27): `--nefinit-unde` is the very last word of all, so it is stripped before everything.
    let (i9, nf_where) = match i9.strip_suffix(TRAIN_513_NONFINITE_WHERE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-633: `--garda-creste N` comes right after `--garda-scara`, so it is stripped first.
    let (i9, guard_grow) = match i9.rsplit_once(TRAIN_513_GUARD_GROW) {
        Some((head, v)) if head.ends_with(TRAIN_513_SCALE_GUARD) => match v.trim_start().parse::<u32>() {
            Ok(x) if v.starts_with(' ') && GUARD_GROW_RANGE.contains(&x) => (head, x),
            _ => (i9, 0),
        },
        _ => (i9, 0),
    };
    // P6-616: `--garda-scara` comes right before `--nefinit-unde` / `--rata-pe-pas`, so it is stripped right after them.
    let (i9, scale_guard) = match i9.strip_suffix(TRAIN_513_SCALE_GUARD) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-601: `--mareste-16` is the very last word of all (after the shared zones), so it is stripped first.
    // C-216: or `--mareste-24` in its place (never both).
    let (i9, grow16, grow24) = match (i9.strip_suffix(TRAIN_513_GROW16), i9.strip_suffix(TRAIN_513_GROW24)) {
        (Some(x), _) => (x, true, false),
        (None, Some(x)) => (x, false, true),
        (None, None) => (i9, false, false),
    };
    // P6-622: `--p-impaturit` comes right after the zone words (and `--fara-zone-moarte`), so it is stripped before them.
    let (i9, p_fold) = match i9.strip_suffix(TRAIN_513_P_FOLDED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-613: `--fara-zone-moarte` comes right after the shared zones' words, so it is stripped before them.
    let (i9, dead_out) = match i9.strip_suffix(TRAIN_513_DEAD_ZONES_OUT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-600: `--zone-comune [--greutati-o-data]` are the very last words of all, so they are stripped first.
    let (i9, weights_once) = match i9.strip_suffix(TRAIN_513_WEIGHTS_ONCE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, shared_zones) = match i9.strip_suffix(TRAIN_513_SHARED_ZONES) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-587: `--pierderi-ferestre` is the very last word of all (never with `--ecran-ab`), so it is stripped first.
    let (i9, window_losses) = match i9.strip_suffix(TRAIN_513_WINDOW_LOSSES) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-458: `--ecran-ab` is the very last word of all, so it is stripped before everything.
    let (i9, screen_ab) = match i9.strip_suffix(TRAIN_513_SCREEN_AB) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, patch_phase) = match i9.strip_suffix(TRAIN_513_PATCH_PHASE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-435 c: `--ferestre-pachet` is the very last word (before `--ecran-ab`), so it is stripped next.
    let (i9, pkg_windows) = match i9.strip_suffix(TRAIN_513_WINDOWS_PACKAGE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-435 d: `--adunare-loturi` is the last word before it.
    // P6-447: or `--adunare-loturi-4` (four batches per step).
    // P6-602: or `--adunare-loturi-8` (eight batches per step, only with the shared zones).
    let (i9, micro_distinct, micro_n) = match (i9.strip_suffix(TRAIN_513_MICRO_DISTINCT), i9.strip_suffix(TRAIN_513_MICRO_DISTINCT4), i9.strip_suffix(TRAIN_513_MICRO_DISTINCT8)) {
        (Some(x), _, _) => (x, true, 2),
        (None, Some(x), _) => (x, true, 4),
        (None, None, Some(x)) => (x, true, 8),
        (None, None, None) => (i9, false, 2),
    };
    // P6-435 b: `--start-pachet` is the last word before it.
    let (i9, start_pkg) = match i9.strip_suffix(TRAIN_513_START_PACKAGE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-435: `--rata-kronos` is the last word before it, so it is stripped before everything else.
    let (i9, lr_kronos) = match i9.strip_suffix(TRAIN_513_LR_KRONOS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-426: `--punct-513 M` is the very last (after `--pasi-513 N`), so it is split first.
    let (i9, ckpt_513) = split_ckpt_513(i9);
    // P6-410: `--norme-grupuri` is the very last (after `--pasi-513 N`), so it is stripped first.
    let (i9, group_norms) = match i9.strip_suffix(TRAIN_513_GROUP_NORMS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-409: `--pasi-513 N` is the very last (after `--lot-513 N`), so it is split first.
    let (i9, steps_513) = split_steps_513(i9);
    let (i9, batch_513) = split_batch_513(i9);
    // P6-291: `--viteza-513` is the last option (before `--lot-513 N`), so it is stripped first.
    let (i9, viteza_513) = match i9.strip_suffix(VITEZA_513) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-261: `--date-reale` comes right before it.
    let (i9, date_reale) = match i9.strip_suffix(DATE_REALE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_ram) = match i9.strip_suffix(TRAIN_RAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_occupancy) = match i9.strip_suffix(TRAIN_513_OCCUPANCY) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_probe64) = match i9.strip_suffix(TRAIN_513_PROBE_64K8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_race) = match i9.strip_suffix(TRAIN_513_RACE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_model) = match i9.strip_suffix(TRAIN_513_MM_MODEL) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_sm_step) = match i9.strip_suffix(TRAIN_513_SM_STEP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_choice) = match i9.strip_suffix(TRAIN_513_MM_CHOICE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_accum2) = match i9.strip_suffix(TRAIN_513_Q8_ACCUM2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_fa) = match i9.strip_suffix(TRAIN_513_ATTN_FA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_h16) = match i9.strip_suffix(TRAIN_513_ATTN_H16) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_f1) = match i9.strip_suffix(TRAIN_513_ATTN_F1) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_no_v5) = match i9.strip_suffix(TRAIN_513_ATTN_NO_V5) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_v6) = match i9.strip_suffix(TRAIN_513_ATTN_V6) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_v5) = match i9.strip_suffix(TRAIN_513_ATTN_V5) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_rw) = match i9.strip_suffix(TRAIN_513_Q8_RW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_pf) = match i9.strip_suffix(TRAIN_513_Q8_PF) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_wsf) = match i9.strip_suffix(TRAIN_513_Q8_WSF) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_wsu) = match i9.strip_suffix(TRAIN_513_Q8_WSU) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_pmax2) = match i9.strip_suffix(TRAIN_513_Q8_PMAX2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_pmax) = match i9.strip_suffix(TRAIN_513_Q8_NO_PMAX) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_pmax) = match i9.strip_suffix(TRAIN_513_Q8_PMAX) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_pp) = match i9.strip_suffix(TRAIN_513_Q8_PP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_lns) = match i9.strip_suffix(TRAIN_513_Q8_LNS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_csw) = match i9.strip_suffix(TRAIN_513_Q8_CSW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_cst) = match i9.strip_suffix(TRAIN_513_Q8_NO_CST) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_cst) = match i9.strip_suffix(TRAIN_513_Q8_CST) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_wqa) = match i9.strip_suffix(TRAIN_513_Q8_NO_WQA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_wqa) = match i9.strip_suffix(TRAIN_513_Q8_WQA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_wq) = match i9.strip_suffix(TRAIN_513_Q8_NO_WQ) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_wq) = match i9.strip_suffix(TRAIN_513_Q8_WQ) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_dy) = match i9.strip_suffix(TRAIN_513_Q8_DY) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_rcm) = match i9.strip_suffix(TRAIN_513_Q8_RCM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_cap) = match i9.strip_suffix(TRAIN_513_Q8_NO_CAP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_cap) = match i9.strip_suffix(TRAIN_513_Q8_CAP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_no_v10) = match i9.strip_suffix(TRAIN_513_Q8_NO_V10) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_v10) = match i9.strip_suffix(TRAIN_513_Q8_V10) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_v3) = match i9.strip_suffix(TRAIN_513_Q8_V3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_v2) = match i9.strip_suffix(TRAIN_513_Q8_V2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8_v1) = match i9.strip_suffix(TRAIN_513_Q8_V1) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_q8) = match i9.strip_suffix(TRAIN_513_Q8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_no_opt2) = match i9.strip_suffix(TRAIN_513_V10_NO_OPT2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_opt2) = match i9.strip_suffix(TRAIN_513_V10_OPT2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_opt) = match i9.strip_suffix(TRAIN_513_V10_OPT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_xr3) = match i9.strip_suffix(TRAIN_513_V10_CAP_R3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_xr) = match i9.strip_suffix(TRAIN_513_V10_CAP_R) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_o16) = match i9.strip_suffix(TRAIN_513_V10_CAP_O16) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_x16) = match i9.strip_suffix(TRAIN_513_V10_CAP_X16) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_cap_dw) = match i9.strip_suffix(TRAIN_513_V10_CAP_DW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_cap) = match i9.strip_suffix(TRAIN_513_V10_CAP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10_no_cap) = match i9.strip_suffix(TRAIN_513_V10_NO_CAP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_v10) = match i9.strip_suffix(TRAIN_513_V10) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_nt_filled) = match i9.strip_suffix(TRAIN_513_NT_FILLED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_dw_filled) = match i9.strip_suffix(TRAIN_513_DW_FILLED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_dw_wide) = match i9.strip_suffix(TRAIN_513_DW_WIDE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_dw_v9) = match i9.strip_suffix(TRAIN_513_DW_V9) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_tier_narrow) = match i9.strip_suffix(TRAIN_513_TIER_NARROW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_tier) = match i9.strip_suffix(TRAIN_513_TIER) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_step_100k) = match i9.strip_suffix(TRAIN_513_STEP_100K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v9) = match i9.strip_suffix(TRAIN_513_MM_V9) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_tail_pf) = match i9.strip_suffix(TRAIN_513_TAIL_PF) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_fused_res_fwd) = match i9.strip_suffix(TRAIN_513_FUSED_RES_FWD) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_fused_gelu_fwd) = match i9.strip_suffix(TRAIN_513_FUSED_GELU_FWD) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v8r) = match i9.strip_suffix(TRAIN_513_MM_V8R) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_fused_gelu_fast) = match i9.strip_suffix(TRAIN_513_FUSED_GELU_FAST) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_fused_back) = match i9.strip_suffix(TRAIN_513_FUSED_BACK) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_fwd_tc) = match i9.strip_suffix(TRAIN_513_ATTN_FWD_TC) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v8_long_k) = match i9.strip_suffix(TRAIN_513_MM_V8_LONG_K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v8) = match i9.strip_suffix(TRAIN_513_MM_V8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v7) = match i9.strip_suffix(TRAIN_513_MM_V7) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v6) = match i9.strip_suffix(TRAIN_513_MM_V6) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_v5) = match i9.strip_suffix(TRAIN_513_MM_V5) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_ds) = match i9.strip_suffix(TRAIN_513_ATTN_DS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_v4) = match i9.strip_suffix(TRAIN_513_ATTN_V4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_attn_tc16) = match i9.strip_suffix(TRAIN_513_ATTN_TC16) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_slots) = match i9.strip_suffix(TRAIN_513_SLOTS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_via_ram) = match i9.strip_suffix(TRAIN_513_VIA_RAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mixed_fast) = match i9.strip_suffix(TRAIN_513_MIXED_FAST) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mixed) = match i9.strip_suffix(TRAIN_513_MIXED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_colsum) = match i9.strip_suffix(TRAIN_513_COLSUM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_fused_tile) = match i9.strip_suffix(TRAIN_513_FUSED_TILE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_mm_tile) = match i9.strip_suffix(TRAIN_513_MM_TILE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513_tiles3) = match i9.strip_suffix(TRAIN_513_TILES3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_513) = match i9.strip_suffix(TRAIN_513) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_fused) = match i9.strip_suffix(TRAIN_FUSED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_vram) = match i9.strip_suffix(TRAIN_VRAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_mixed_fast) = match i9.strip_suffix(TRAIN_MIXED_FAST) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_mixed) = match i9.strip_suffix(TRAIN_MIXED) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, train_mini) = match i9.strip_suffix(TRAIN_MINI) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, p_only) = match i9.strip_suffix(P_ONLY) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, state_ram) = match i9.strip_suffix(STATE_RAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, adam_ram) = match i9.strip_suffix(ADAM_RAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, ram_vram) = match i9.strip_suffix(RAM_VRAM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_fwd_tc) = match i9.strip_suffix(ATTN_FWD_TC) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tc_64k) = match i9.strip_suffix(ATTN_TC_64K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tc0_v4) = match i9.strip_suffix(ATTN_TC0_V4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tc0) = match i9.strip_suffix(ATTN_TC0) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tc_v4) = match i9.strip_suffix(ATTN_TC_V4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tc) = match i9.strip_suffix(ATTN_TC) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tile4) = match i9.strip_suffix(ATTN_TILE4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tile3) = match i9.strip_suffix(ATTN_TILE3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tile2) = match i9.strip_suffix(ATTN_TILE2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, attn_tile) = match i9.strip_suffix(ATTN_TILE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-336: `--mm-s8-desparte` comes after the 8-bit row's options, so it is stripped first.
    // P6-340: `--mm-s8-d3` right after `--mm-s8-desparte`, so it is stripped before it.
    let (i9, mm_s8_d3) = match i9.strip_suffix(MM_S8_D3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_s8_split) = match i9.strip_suffix(MM_S8_SPLIT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-299: `--q8-s2-invers` comes last of the 8-bit options, so it is stripped first.
    let (i9, q8_s2_invers) = match i9.strip_suffix(Q8_S2_INVERS) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-298: `--q8-s2-viteza` comes right after `--q8-s2`, so it is stripped first.
    let (i9, q8_s2_viteza) = match i9.strip_suffix(Q8_S2_VITEZA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-297: `--q8-s2` comes after `--mm-tc-f16-dxdw`, so it is stripped first.
    let (i9, q8_s2) = match i9.strip_suffix(Q8_S2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-294: `--mm-tc-f16-dxdw` comes after `--mm-tc-f16`, so it is stripped first.
    let (i9, mm_tc_f16_dxdw) = match i9.strip_suffix(MM_TC_F16_DXDW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-290: `--mm-tc-f16` comes after `--mm-tc-s8-v9`, so it is stripped first.
    let (i9, mm_tc_f16) = match i9.strip_suffix(MM_TC_F16) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-286: `--mm-tc-s8-v9` comes after `--mm-tc-s8`, so it is stripped first.
    let (i9, mm_tc_s8v9) = match i9.strip_suffix(MM_TC_S8V9) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-284: `--mm-tc-s8` is the last of the probe's suffixes.
    let (i9, mm_tc_s8) = match i9.strip_suffix(MM_TC_S8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-279: `--mm-tc-doar-dw` comes right before it.
    let (i9, mm_tc_only_dw) = match i9.strip_suffix(MM_TC_ONLY_DW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-270: `--mm-tc-doar-64k` sits after `--mm-tc-64k` / `--mm-tc-dxdw`, so it is stripped first.
    let (i9, mm_tc_only_64k) = match i9.strip_suffix(MM_TC_ONLY_64K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_dxdw) = match i9.strip_suffix(MM_TC_DXDW) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-347: `--proba-d3h` sits right after `--mm-tc-64k` / `--mm-tc-100k`, so it is stripped before them.
    let (i9, proba_d3h) = match i9.strip_suffix(PROBA_D3H) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-277: `--mm-tc-100k` sits right after `--mm-tc-64k`, so it is stripped first.
    let (i9, mm_tc_100k) = match i9.strip_suffix(MM_TC_100K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_64k) = match i9.strip_suffix(MM_TC_64K) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-279: `--mm-tc-diag` sits right before `--mm-tc-64k`.
    let (i9, mm_tc_diag) = match i9.strip_suffix(MM_TC_DIAG) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc128_v4) = match i9.strip_suffix(MM_TC128_V4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-274: `--mm-tc-v9` sits right after `--mm-tc-v8r`, so it is stripped first.
    let (i9, mm_tc_v9) = match i9.strip_suffix(MM_TC_V9) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    // P6-263: `--mm-tc-v8r` sits right after `--mm-tc-v8`, so it is stripped first.
    let (i9, mm_tc_v8r) = match i9.strip_suffix(MM_TC_V8R) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_v8) = match i9.strip_suffix(MM_TC_V8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_v7) = match i9.strip_suffix(MM_TC_V7) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_v6) = match i9.strip_suffix(MM_TC_V6) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_v5) = match i9.strip_suffix(MM_TC_V5) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_v4) = match i9.strip_suffix(MM_TC_V4) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc_pf) = match i9.strip_suffix(MM_TC_PF) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc128) = match i9.strip_suffix(MM_TC128) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, mm_tc) = match i9.strip_suffix(MM_TC) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, golden) = match i9.strip_suffix(PAS_AUR) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, colsum) = match i9.strip_suffix(COLSUM) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, barrier_wide) = match i9.strip_suffix(BARIERA_LARGA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, barrier) = match i9.strip_suffix(BARIERA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, p8_s8) = match i9.strip_suffix(P8_S8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, p8) = match i9.strip_suffix(P8) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, token32_v3) = match i9.strip_suffix(TOKEN32_V3) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, token32_v2c) = match i9.strip_suffix(TOKEN32_V2C) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, token32_v2) = match i9.strip_suffix(TOKEN32_V2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, token32) = match i9.strip_suffix(TOKEN32) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, batch) = match i9.strip_suffix(LOT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, diet2) = match i9.strip_suffix(DIETA2) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, argmax_top) = match i9.strip_suffix(ARGMAX_TOP) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, argmax) = match i9.strip_suffix(ARGMAX_PLACA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, k651) = match i9.strip_suffix(K651_OPT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, ln32) = match i9.strip_suffix(LN_32) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, quarters) = match i9.strip_suffix(SFERTURI) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, lipita_ln) = match i9.strip_suffix(LIPITA_LN) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, ln_old) = match i9.strip_suffix(LN_VECHI) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, ln_new) = match i9.strip_suffix(LN_NOU) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, plain) = match i9.strip_suffix(SIMPLU) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, fused) = match i9.strip_suffix(LIPIT) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, gap_probe) = match i9.strip_suffix(GAP_PROBE) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, boost_long) = match i9.strip_suffix(VITEZA_1800) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, dashboard_early) = match i9.strip_suffix(TABLOU_VITEZA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let (i9, dashboard) = match i9.strip_suffix(TABLOU) {
        Some(x) => (x, true),
        None => (i9, dashboard_early),
    };
    let (i9, flr_trial) = match i9.strip_suffix(FLR_PROBA) {
        Some(x) => (x, true),
        None => (i9, false),
    };
    let choice = crate::drivers::gpu_golden::i9_option(i9).unwrap_or(crate::drivers::gpu_golden::I9Choice::C135);
    // P6-100 (C-148 point 5): the disks the OS sees on this computer (reads only), before anything else.
    let mut text = String::from("\n-- discurile vazute de OS (doar citire)\n");
    for row in crate::block::inventory() {
        text.push_str(&row);
        text.push('\n');
    }
    // P6-104 (C-152 point 4): the processor's temperature; at or above TjMax - 10 the test does not start.
    text.push_str(&format!("{}\n", crate::hw::temp::line()));
    // P6-103 (C-152 point 3) / P6-351 step 6: the chipset's watchdog; armed on a real computer only with Adrian's key.
    text.push_str(&format!("{}\n", crate::hw::tco::for_cycle()));
    // P6-438 (C-197, note 11 Dec 15:30): the thermal watch's 0x20 rule; the C-197 one with Adrian's key, and (P6-441,
    // note 11 Dec 21:30 after his "da" at 21:25) by default on a long run (`--pasi-513 N` above 4 000 steps).
    let c197_key = crate::fs::kind(crate::drivers::gpu_golden::C197_KEY).is_ok();
    let c197 = crate::drivers::gpu_golden::c197_on(c197_key, steps_513);
    crate::drivers::gpu_golden::C197_ON.store(c197, core::sync::atomic::Ordering::Release);
    text.push_str(&format!("{}\n", crate::drivers::gpu_golden::c197_line_for(c197_key, steps_513)));
    if let Some(why) = crate::hw::temp::too_hot() {
        let why = format!("CICLU OPRIT: {}; testul pe placa nu porneste", why);
        crate::warn!("ciclu: {}", why);
        text.push_str(&format!("\n{}\n", why));
        return (text, why);
    }
    // P6-139 (C-158 point 5): the first test of the power-on brings the card back with `gpu recupereaza` (as before); the
    // next ones do not (Booter Unload over a running GSP never ran on the board) but arm the reset from inside for their
    // chain (os-323: WPR2 down in 0.13 s, the second chain passed whole). WPR2 already down = nothing written for it.
    let again = nth > 1;
    let rec = if again {
        text.push_str(&format!(
            "\n-- testul pe placa nr. {} in aceasta pornire: gpu recupereaza SARIT; resetul din interior (FLR, ca in proba os-323) la inceputul lantului\n",
            nth
        ));
        Vec::new()
    } else {
        text.push_str("\n-- gpu recupereaza\n");
        crate::drivers::gpu_rec::recover()
    };
    for l in &rec {
        text.push_str(l);
        text.push('\n');
    }
    if !again && !recovery_passed(&rec) {
        let why = String::from(
            "CICLU OPRIT: trebuie pornire rece (Adrian): gpu recupereaza nu a adus placa la starea de pornire (pregatirea I6 nu trece); lantul nu a pornit, nicio alta incercare",
        );
        crate::warn!("ciclu: {}", why);
        text.push_str(&format!("\n{}\n", why));
        return (text, why);
    }
    // P6-106 (C-148 completion 1): only the cycle's test asks the board for its maximum speed (not the FLR trial's chain).
    crate::drivers::gpu_tur::BOOST_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
    // P6-251 (P2zzm): the request held 1 800 s instead of 600 only when the list asked for it AND Adrian's decision line
    // is in the DECIZII.md the keys just fetched (his "da" of 19 Nov 23:25 names 600 s; without a new one, 600 s stays).
    let boost_long_ok = boost_long && mm_tc_dxdw && long_boost_found(&String::from_utf8_lossy(&fs::read_all(&format!("{}/decizii.md", hubcmd::dir())).unwrap_or_default()));
    crate::drivers::gpu_golden::BOOST_DURATION_S.store(if boost_long_ok { BOOST_LONG_S } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    if boost_long_ok {
        text.push_str("\n(cererea de viteza maxima tinuta 1 800 s in loc de 600: cerut de lista (--viteza-1800; C-157, PREDARE Cyber-GPU P2zzm, b0810e3) si aprobat in DECIZII.md, ca proba lunga --mm-tc-dxdw (~1 150 s) sa ramana toata in fereastra; aceeasi cerere, stearsa la final; nou pentru placa: nimic)\n");
    } else if boost_long {
        text.push_str(&format!("\n(--viteza-1800 cerut de lista, dar in DECIZII.md nu e decizia lui Adrian cu `{}` (decizia din 19 nov 23:25 spune 600 s): cererea ramane 600 s)\n", PHRASE_1800));
    }
    // P6-107 (C-154): the driver's diet, likewise only for the cycle's ordinary test.
    crate::drivers::gpu_tur::DIET_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
    // P6-105: the dashboard only when the list asked for it, and only for this chain (not the FLR trial's second one).
    crate::drivers::gpu_tur::RUSD_ARMED.store(dashboard, core::sync::atomic::Ordering::SeqCst);
    // P6-142: the dashboard before the max-speed request, kept on (the thermal watch).
    crate::drivers::gpu_tur::RUSD_EARLY.store(dashboard_early, core::sync::atomic::Ordering::SeqCst);
    if dashboard_early {
        text.push_str("\n(tabloul de bord al placii: cerut de lista, pornit INAINTE de cererea de viteza maxima, citit inainte / dupa 1 s / la final, cu ceasul termic 80/85/70 grade C)\n");
    } else if dashboard {
        text.push_str("\n(tabloul de bord al placii: cerut de lista, la sfarsitul lantului, dupa randurile ks)\n");
    }
    // P6-110 (C-155 point 1): P3 only when the list asked for it, only for this chain's #513.
    crate::drivers::gpu_tur::FUSED_IN_CYCLE.store(fused, core::sync::atomic::Ordering::SeqCst);
    // P6-112 (center's note 21 Nov 13:00): otherwise the glued list alone, unless the list says `--simplu`.
    // P6-120 (center's proposal 21 Nov 19:25): the glued list with the old LayerNorm alone only with `--ln-vechi`;
    // without any list option, the new LayerNorm alone (it passed on the board in os-331 and os-332).
    crate::drivers::gpu_tur::FUSED_ONLY_IN_CYCLE.store(ln_old, core::sync::atomic::Ordering::SeqCst);
    // P6-135 (note C-157_P2i, point 1): the new LayerNorm alone only with `--lipita-ln`; without any list option,
    // `lipita-ln-32` alone (it passed on the board twice: 22 Nov 05:06 and 10:06).
    crate::drivers::gpu_tur::LN_ONLY_IN_CYCLE.store(lipita_ln, core::sync::atomic::Ordering::SeqCst);
    let default_list = !fused && !plain && !ln_new && !ln_old && !lipita_ln && !quarters && !ln32;
    crate::drivers::gpu_tur::LN32_ONLY_IN_CYCLE.store(default_list, core::sync::atomic::Ordering::SeqCst);
    // P6-124 (C-155 point 4): the race on quarters only when the list asked for it, only for this chain's model.
    crate::drivers::gpu_tur::QUARTERS_IN_CYCLE.store(quarters, core::sync::atomic::Ordering::SeqCst);
    // P6-128 (C-157 point 2): `lipita-ln` then `lipita-ln-32` only when the list asked for it.
    crate::drivers::gpu_tur::LN32_IN_CYCLE.store(ln32, core::sync::atomic::Ordering::SeqCst);
    // P6-114 (C-155 point 2): the new LayerNorm only when the list asked for it, only for this chain's #513.
    crate::drivers::gpu_tur::LN_NEW_IN_CYCLE.store(ln_new, core::sync::atomic::Ordering::SeqCst);
    // P6-117 (C-161 point 2): P8 only when the list asked for it, only after this chain's #513 texts.
    crate::drivers::gpu_tur::P8_IN_CYCLE.store(p8, core::sync::atomic::Ordering::SeqCst);
    // P6-200: `mma16_s8` after it only when the list asked for it.
    crate::drivers::gpu_tur::P8_S8_IN_CYCLE.store(p8 && p8_s8, core::sync::atomic::Ordering::SeqCst);
    // P6-218: the grid-barrier probe only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::BARRIER_IN_CYCLE.store(barrier, core::sync::atomic::Ordering::SeqCst);
    // P6-232: the wide barrier probe (G = SMs × 8 / × 16) only when the list asked for it.
    crate::drivers::gpu_tur::BARRIER_WIDE_IN_CYCLE.store(barrier_wide, core::sync::atomic::Ordering::SeqCst);
    // P6-134 (C-161 point 4): the `colsum` probe only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::COLSUM_IN_CYCLE.store(colsum, core::sync::atomic::Ordering::SeqCst);
    // P6-136 (C-161 point 4): the small golden step only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::GOLDEN_IN_CYCLE.store(golden, core::sync::atomic::Ordering::SeqCst);
    // P6-137 (C-161 point 4): the `mm_tc` probe only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(mm_tc, core::sync::atomic::Ordering::SeqCst);
    // P6-197: `mm_tc128` beside it only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC128_IN_CYCLE.store(mm_tc && mm_tc128, core::sync::atomic::Ordering::SeqCst);
    // P6-207: `mm_tc_pf` beside it only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_PF_IN_CYCLE.store(mm_tc && mm_tc_pf, core::sync::atomic::Ordering::SeqCst);
    // P6-210: `mm_tc_v4` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(mm_tc && mm_tc_v4, core::sync::atomic::Ordering::SeqCst);
    // P6-242: `mm_tc_v5` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(mm_tc && mm_tc_v5, core::sync::atomic::Ordering::SeqCst);
    // P6-246: `mm_tc_v6` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(mm_tc && mm_tc_v6, core::sync::atomic::Ordering::SeqCst);
    // P6-248: `mm_tc_v7` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(mm_tc && mm_tc_v7, core::sync::atomic::Ordering::SeqCst);
    // P6-258: `mm_tc_v8` + `mm_tc_v8n` too, only when the list asked for them.
    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(mm_tc && mm_tc_v8, core::sync::atomic::Ordering::SeqCst);
    // P6-263: `mm_tc_v8r` too, only when the list asked for it (the form allows it only right after `--mm-tc-v8`).
    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(mm_tc && mm_tc_v8 && mm_tc_v8r, core::sync::atomic::Ordering::SeqCst);
    // P6-274: the six `mm_tc_v9` programs too, only when the list asked for them (the form allows it only after `--mm-tc-v8r`).
    crate::drivers::gpu_tur::MM_TC_V9_IN_CYCLE.store(mm_tc && mm_tc_v8 && mm_tc_v8r && mm_tc_v9, core::sync::atomic::Ordering::SeqCst);
    // P6-212: `mm_tc128_v4` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC128_V4_IN_CYCLE.store(mm_tc && mm_tc128_v4, core::sync::atomic::Ordering::SeqCst);
    // P6-214: the 64 KiB step too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(mm_tc && mm_tc_64k, core::sync::atomic::Ordering::SeqCst);
    // P6-247: the backward qkv sets only with the 64 KiB step.
    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_dxdw, core::sync::atomic::Ordering::SeqCst);
    // P6-270: the companions only at 64 KiB, only with the 64 KiB step.
    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_only_64k, core::sync::atomic::Ordering::SeqCst);
    // P6-277: v8n / v8r / v9 at 100 KiB too, only with the 64 KiB step and the v9 companions.
    // P6-279: or with the diagnostic programs (they run at 100 KiB too; with no v8 / v9 companion only they do).
    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_100k && ((mm_tc_v8 && mm_tc_v8r && mm_tc_v9) || mm_tc_diag), core::sync::atomic::Ordering::SeqCst);
    // P6-279: the short dW row (only with the dW set and v8r) and the diagnostic programs (only with the 64 KiB step).
    crate::drivers::gpu_tur::MM_TC_ONLY_DW_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_dxdw && mm_tc_v8r && mm_tc_only_dw, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_DIAG_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_diag, core::sync::atomic::Ordering::SeqCst);
    // P6-347: the f16-sum programs only with the diagnostic part (their baseline d3 runs there).
    crate::drivers::gpu_tur::PROBA_D3H_IN_CYCLE.store(mm_tc && mm_tc_64k && mm_tc_diag && proba_d3h, core::sync::atomic::Ordering::SeqCst);
    // P6-284: the int8 matmul `mm_s8` before the `mm_tc` probe, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_S8_IN_CYCLE.store(mm_tc && mm_tc_s8, core::sync::atomic::Ordering::SeqCst);
    // P6-286: the int8 matmul on the v9 skeleton too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_S8V9_IN_CYCLE.store(mm_tc && mm_tc_s8v9, core::sync::atomic::Ordering::SeqCst);
    // P6-290: the f16-operand matmul (v10) too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_F16_IN_CYCLE.store(mm_tc && mm_tc_f16, core::sync::atomic::Ordering::SeqCst);
    // P6-294: the f16-operand dX / dW too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_TC_F16_DXDW_IN_CYCLE.store(mm_tc && mm_tc_f16_dxdw, core::sync::atomic::Ordering::SeqCst);
    // P6-297: the short 8-bit row too, only when the list asked for it.
    crate::drivers::gpu_tur::Q8_S2_IN_CYCLE.store(mm_tc && q8_s2, core::sync::atomic::Ordering::SeqCst);
    // P6-336: the split probe of `mm_s8_v9n_nt_rs` too, only when the list asked for it.
    crate::drivers::gpu_tur::MM_S8_SPLIT_IN_CYCLE.store(mm_tc && mm_s8_split, core::sync::atomic::Ordering::SeqCst);
    // P6-340: D3 (the persistent program) in the split probe, only when the list asked for it.
    crate::drivers::gpu_tur::MM_S8_D3_IN_CYCLE.store(mm_tc && mm_s8_split && mm_s8_d3, core::sync::atomic::Ordering::SeqCst);
    // P6-338 (C-173 3a): the gap probe after the cost of an empty launch, only when the list asked for it.
    crate::drivers::gpu_tur::GAP_PROBE_IN_CYCLE.store(gap_probe, core::sync::atomic::Ordering::SeqCst);
    // P6-141 (C-161 point 4): the tiled attention probe only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::ATTN_TILE_IN_CYCLE.store(attn_tile, core::sync::atomic::Ordering::SeqCst);
    // P6-149: the second generation beside the first only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TILE2_IN_CYCLE.store(attn_tile && attn_tile2, core::sync::atomic::Ordering::SeqCst);
    // P6-160: the third generation after the second only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TILE3_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3, core::sync::atomic::Ordering::SeqCst);
    // P6-168: the fourth generation after the third only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TILE4_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tile4, core::sync::atomic::Ordering::SeqCst);
    // P6-227: the tensor-core programs after the newest chain only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tc, core::sync::atomic::Ordering::SeqCst);
    // P6-233: v4 / v4pf after tc16 only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TC_V4_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tc && attn_tc_v4, core::sync::atomic::Ordering::SeqCst);
    // P6-234: dS on the tensor cores after them only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TC0_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tc && attn_tc0, core::sync::atomic::Ordering::SeqCst);
    // P6-235: v4 of it only when the list asked for it.
    crate::drivers::gpu_tur::ATTN_TC0_V4_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tc && attn_tc0 && attn_tc0_v4, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC_64K_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_tc && attn_tc_64k, core::sync::atomic::Ordering::SeqCst);
    // P6-262: `attn_fwd_tc` beside `attn_fwd_tile3` only when the list asked for it (with the third generation).
    crate::drivers::gpu_tur::ATTN_FWD_TC_IN_CYCLE.store(attn_tile && attn_tile2 && attn_tile3 && attn_fwd_tc, core::sync::atomic::Ordering::SeqCst);
    // P6-161 (C-157): the copy object (right after I9) and the RAM ↔ VRAM probe only when the list asked for it.
    crate::drivers::gpu_tur::RAM_VRAM_IN_CYCLE.store(ram_vram, core::sync::atomic::Ordering::SeqCst);
    // P6-163 (C-157): the golden step with m, v in RAM only when the list asked for it (and only after `--ram-vram`).
    crate::drivers::gpu_tur::ADAM_RAM_IN_CYCLE.store(ram_vram && adam_ram, core::sync::atomic::Ordering::SeqCst);
    // P6-589 (C-210 M-1 p. 2a): the state-in-RAM probe only when the list asked for it (and only after `--ram-vram`).
    crate::drivers::gpu_tur::STATE_RAM_IN_CYCLE.store(ram_vram && state_ram, core::sync::atomic::Ordering::SeqCst);
    // P6-597 (C-210 M-2): the shared-P probe only when the list asked for it (and only after `--ram-vram`).
    crate::drivers::gpu_tur::P_ONLY_IN_CYCLE.store(ram_vram && p_only, core::sync::atomic::Ordering::SeqCst);
    // P6-164: the whole step of `antrenare mini` on the board only when the list asked for it, last.
    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(train_mini, core::sync::atomic::Ordering::SeqCst);
    // P6-167: as the mixed step (every matmul on `mm_tc`) only when the list asked for it, right after it.
    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(train_mini && train_mixed, core::sync::atomic::Ordering::SeqCst);
    // P6-169: with the resident arena (in VRAM) only when the list asked for it, right after it.
    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(train_mini && train_vram, core::sync::atomic::Ordering::SeqCst);
    // P6-175: the resident run twice (plain, then glued) only when the list asked for it, right after `--vram`.
    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(train_mini && train_vram && train_fused, core::sync::atomic::Ordering::SeqCst);
    // P6-172: #513's step after the resident run only when the list asked for it, right after `--vram`.
    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(train_mini && train_vram && train_513, core::sync::atomic::Ordering::SeqCst);
    // P6-208: #513's batch only when the list asked for it (0 = the default 2).
    crate::drivers::gpu_tur::TRAIN_513_BATCH.store(if train_mini && train_vram && train_513 { batch_513.unwrap_or(0) } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // P6-409: #513's number of steps only when the list asked for it (0 = the default 10).
    crate::drivers::gpu_tur::TRAIN_513_STEPS.store(if train_mini && train_vram && train_513 { steps_513.unwrap_or(0) } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // P6-410: the group norms at steps 1-10 only when the list asked for them (after `--pasi-513 N`).
    crate::drivers::gpu_tur::TRAIN_513_GROUP_NORMS.store(train_mini && train_vram && train_513 && steps_513.is_some() && group_norms, core::sync::atomic::Ordering::SeqCst);
    // P6-426: the checkpoints every M steps only when the list asked for them (after `--pasi-513 N`); never a cut.
    crate::drivers::gpu_tur::TRAIN_513_CKPT_EVERY.store(if train_mini && train_vram && train_513 && steps_513.is_some() { ckpt_513.unwrap_or(0) } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_CKPT_CUT.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_CKPT_FAIL.store(0, core::sync::atomic::Ordering::SeqCst);
    // P6-435: the recipe's clock for the rate only when the list asked for it (after `--pasi-513 N`).
    crate::drivers::gpu_tur::TRAIN_513_LR_KRONOS.store(train_mini && train_vram && train_513 && steps_513.is_some() && lr_kronos, core::sync::atomic::Ordering::SeqCst);
    // P6-435 b: the package's start only when the list asked for it (after `--pasi-513 N`).
    crate::drivers::gpu_tur::TRAIN_513_START_PACKAGE.store(train_mini && train_vram && train_513 && steps_513.is_some() && start_pkg, core::sync::atomic::Ordering::SeqCst);
    // P6-435 d: two different batches per step only when the list asked for it (with the accumulation, after `--pasi-513 N`).
    crate::drivers::gpu_tur::TRAIN_513_MICRO_DISTINCT.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && micro_distinct, core::sync::atomic::Ordering::SeqCst);
    // P6-447: how many batches per step (2, or 4 with `--adunare-loturi-4`).
    crate::drivers::gpu_tur::TRAIN_513_MICRO_N.store(micro_n, core::sync::atomic::Ordering::SeqCst);
    // P6-458: the A / B blocks of the screen's load only when the list asked for them (after `--pasi-513 N`).
    crate::drivers::gpu_tur::TRAIN_513_SCREEN_AB.store(train_mini && train_vram && train_513 && steps_513.is_some() && screen_ab, core::sync::atomic::Ordering::SeqCst);
    // P6-435 c: the package's windows only when the list asked for it (after `--pasi-513 N`, without `--date-reale`).
    crate::drivers::gpu_tur::TRAIN_513_WINDOWS_PACKAGE.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && pkg_windows, core::sync::atomic::Ordering::SeqCst);
    // P6-519 step 5: the patch phase only when the list asked for it (right after `--ferestre-pachet`).
    crate::drivers::gpu_tur::TRAIN_513_PATCH_ROW.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && pkg_windows && patch_phase, core::sync::atomic::Ordering::SeqCst);
    // P6-657: the moved end of the patch phase, only on the `--faza-bucati` row (0 = the recipe's end, as today).
    // P6-663: "no acc" only on a long #513 row (the run checks the rest: accumulation, shared zones, token phase).
    crate::drivers::gpu_tur::TRAIN_513_NO_ACC.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && no_acc, core::sync::atomic::Ordering::SeqCst);
    // P6-670 (R-4): the shared `act` / `h1` `h2` only on a long #513 row (the run checks the rest: shared zones, token phase).
    crate::drivers::gpu_tur::TRAIN_513_ACT_SHARED.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && act_shared, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_LN_SHARED.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && ln_shared, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_PATCH_END_PROBE_S.store(if train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && pkg_windows && patch_phase { patch_end_probe } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // P6-587: the windows' losses only when the list asked for them (right after the package's windows).
    crate::drivers::gpu_tur::TRAIN_513_WINDOW_LOSSES.store(train_mini && train_vram && train_513 && steps_513.is_some() && !date_reale && pkg_windows && window_losses, core::sync::atomic::Ordering::SeqCst);
    // P6-600: the shared zones / the weights once only when the list asked for them (with the accumulation).
    crate::drivers::gpu_tur::TRAIN_513_SHARED_ZONES.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_WEIGHTS_ONCE.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones && weights_once, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DEAD_ZONES_OUT.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones && dead_out, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_P_FOLDED.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones && p_fold, core::sync::atomic::Ordering::SeqCst);
    // P6-601: the grown model only when the list asked for it (over the shared zones, from the package's start).
    crate::drivers::gpu_tur::TRAIN_513_GROW16.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones && start_pkg && grow16, core::sync::atomic::Ordering::SeqCst);
    // C-216: the growth to 24 layers the same way; the driver takes it only on a probe.
    crate::drivers::gpu_tur::TRAIN_513_GROW24.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && shared_zones && start_pkg && grow24, core::sync::atomic::Ordering::SeqCst);
    // C-210 (15:49 / 16:27): where the first non-finite value is, only when the list asked for it (a long run).
    crate::drivers::gpu_tur::TRAIN_513_NONFINITE_WHERE.store(train_mini && train_vram && train_513 && steps_513.is_some() && nf_where, core::sync::atomic::Ordering::SeqCst);
    // P6-616: the guard of the loss scale, only when the list asked for it (a long run with the accumulation).
    crate::drivers::gpu_tur::TRAIN_513_SCALE_GUARD.store(train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && scale_guard, core::sync::atomic::Ordering::SeqCst);
    // P6-633: the guard's N good steps before S doubles back (0 = `GROW_AFTER` 2 000, as today), only with the guard.
    crate::drivers::gpu_tur::TRAIN_513_GUARD_GROW_AFTER.store(if train_mini && train_vram && train_513 && steps_513.is_some() && train_513_q8_accum2 && scale_guard { guard_grow } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // C-210 (18:01): the probe's loss scale, only with `--nefinit-unde` on a long run (0 = today's S).
    crate::drivers::gpu_tur::TRAIN_513_SCALE.store(if train_mini && train_vram && train_513 && steps_513.is_some() && nf_where { scale_s } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // P6-634: the copy put aside the probe resumes from, only with `--nefinit-unde` on a long run (0 = punct.ck).
    crate::drivers::gpu_tur::TRAIN_513_FROM_ASIDE.store(if train_mini && train_vram && train_513 && steps_513.is_some() && nf_where { from_aside } else { 0 }, core::sync::atomic::Ordering::SeqCst);
    // P6-612: the rate on a clock of steps, only when the list asked for it (with `--rata-kronos`, no checkpoints).
    crate::drivers::gpu_tur::TRAIN_513_LR_PER_STEP.store(train_mini && train_vram && train_513 && steps_513.is_some() && lr_kronos && lr_per_step, core::sync::atomic::Ordering::SeqCst);
    // P6-261: #513's step on the real data (weights + S141's batches + lr 5e-5), only when the list asked for it.
    crate::drivers::gpu_tur::TRAIN_513_REAL_DATA_IN_CYCLE.store(train_mini && train_vram && train_513 && date_reale, core::sync::atomic::Ordering::SeqCst);
    // P6-291 (C-170 U1 a): the request sent again in #513's steps, only when the list asked for it AND Adrian's decision
    // line is in the DECIZII.md the keys just fetched.
    let step_boost_ok = train_mini && train_vram && train_513 && viteza_513 && continuous_boost_found(&String::from_utf8_lossy(&fs::read_all(&format!("{}/decizii.md", hubcmd::dir())).unwrap_or_default()));
    crate::drivers::gpu_tur::STEP_BOOST_IN_CYCLE.store(step_boost_ok, core::sync::atomic::Ordering::SeqCst);
    // P6-298: the request sent again before each large shape of `--q8-s2`, with the same decision line.
    let q8_boost_ok = mm_tc && q8_s2 && q8_s2_viteza && continuous_boost_found(&String::from_utf8_lossy(&fs::read_all(&format!("{}/decizii.md", hubcmd::dir())).unwrap_or_default()));
    crate::drivers::gpu_tur::Q8_S2_BOOST_IN_CYCLE.store(q8_boost_ok, core::sync::atomic::Ordering::SeqCst);
    // P6-299: the large shapes in the reverse order.
    crate::drivers::gpu_tur::Q8_S2_REVERSE_IN_CYCLE.store(mm_tc && q8_s2 && q8_s2_invers, core::sync::atomic::Ordering::SeqCst);
    if mm_tc && q8_s2 && q8_s2_invers {
        text.push_str("\n(formele mari ale probei q8_s2 in ordinea inversa proj -> fc -> qkv, cerut de lista (--q8-s2-invers; P6-299, cererea centrului 1 dec 11:30 dupa a doua rulare --q8-s2 identica la microsecunda): aceleasi forme, aceleasi date, aceleasi programe, doar ordinea; randul de urcare arata si adresa blocului din VRAM; nou pentru placa: nimic; ce desparte: daca qkv ramane ~1 ms pe Linear lipit, incetinirea tine de forma (randuri de 3072); daca qkv devine lent, tine de ordine / de blocurile din VRAM luate mai tarziu)\n");
    }
    if q8_boost_ok {
        text.push_str("\n(cererea de viteza maxima trimisa din nou inaintea fiecarei forme mari a probei q8_s2, cerut de lista (--q8-s2-viteza; P6-298, dupa os-542: fc si proj au rulat in afara ferestrei de 600 s) si aprobat in DECIZII.md (viteza maxima continua aprobata, Adrian 30 nov 14:39): dupa urcarea intrarilor si inainte de prima lansare a formelor qkv, fc si proj, aceeasi comanda ca la inceputul lantului (ks), prin aceleasi cozi GSP-RM, cu ceasul termic pornit; randul `kt q8 <forma> cererea de viteza din nou`; nou pentru placa: doar momentele cererii (aceeasi comanda, niciun program, niciun registru); prezis (DEDUS din os-542, 80 % sigur): fara randuri `IN AFARA FERESTREI` la q8_s2, fc si proj pe Linear intreg lipit intre 1,0 si 1,8 ms, `q8_colmax` pe X 3072 x 768 la fc dW sub 100 us, ca la qkv)\n");
    } else if mm_tc && q8_s2 && q8_s2_viteza {
        text.push_str(&format!("\n(--q8-s2-viteza cerut de lista, dar in DECIZII.md nu e decizia lui Adrian cu `{}`: cererea NU se trimite din nou)\n", PHRASE_CONTINUOUS));
    }
    if step_boost_ok && steps_513.is_some() {
        text.push_str("\n(cererea de viteza maxima tinuta cat merg pasii #513, cerut de lista (--viteza-513 cu --pasi-513; C191-7 treapta 2, P6-425) si aprobat in DECIZII.md (viteza maxima continua, Adrian 30 nov 14:39: cererea poate fi reinnoita cat tine un lant de antrenare, cu ceasul termic 80 / 85 / 70 C pornit): dupa pasul 1, apoi la fiecare 480 s (fereastra e de 600 s), aceeasi comanda ca la inceputul lantului (ks), prin aceleasi cozi GSP-RM; ceasul termic citeste dupa fiecare pas si opreste pasii la prag; randul `viteza tinuta` = cate cereri, dupa ce pasi, cate acceptate; nou pentru placa: doar momentele cererii (aceeasi comanda, niciun program, niciun registru))\n");
    } else if step_boost_ok {
        text.push_str("\n(cererea de viteza maxima trimisa din nou in mijlocul pasilor #513, cerut de lista (--viteza-513; C-170 U1 a, P6-291) si aprobat in DECIZII.md (viteza maxima continua aprobata, Adrian 30 nov 14:39): dupa jumatate din pasi (pasul 5 din 10) aceeasi comanda ca la inceputul lantului (ks), prin aceleasi cozi GSP-RM, cu ceasul termic 80 / 85 / 70 C pornit; randul `aceiasi pasi inainte si dupa cererea de viteza din nou` = placa median pe pasii 1-5 (in afara ferestrei) fata de pasii 7-10 (in fereastra), pasul 6 la granita; nou pentru placa: doar momentul cererii (aceeasi comanda, niciun program, niciun registru); prezis (DEDUS din os-534: ceasul sub sarcina 1 905 MHz si in afara ferestrei, 35 % sigur): dupa / inainte intre 970 si 1 000 promile)\n");
    } else if train_mini && train_vram && train_513 && viteza_513 {
        text.push_str(&format!("\n(--viteza-513 cerut de lista, dar in DECIZII.md nu e decizia lui Adrian cu `{}`: cererea NU se trimite din nou)\n", PHRASE_CONTINUOUS));
    }
    // P6-185: #513's step on the third-generation tiled attention only when the list asked for it, right after it.
    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3, core::sync::atomic::Ordering::SeqCst);
    // P6-188: #513's products on `mm_train_tile` only when the list asked for it, right after `--placi3`.
    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile, core::sync::atomic::Ordering::SeqCst);
    // P6-193: #513's glued step on the 64x64 tiles only when the list asked for it, right after `--mm-placi`.
    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_fused_tile, core::sync::atomic::Ordering::SeqCst);
    // P6-189: #513's `colsum` split over rows only when the list asked for it, right after `--mm-placi`.
    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_colsum, core::sync::atomic::Ordering::SeqCst);
    // P6-196: #513's products on the os-416 race's pick only when the list asked for it, last.
    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice, core::sync::atomic::Ordering::SeqCst);
    // P6-205: one SM shared-memory step on all of #513's step only when the list asked for it, after `--mm-alegere`.
    crate::drivers::gpu_tur::TRAIN_513_SM_STEP_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice && train_513_sm_step, core::sync::atomic::Ordering::SeqCst);
    // P6-213: the waves model's choice only when the list asked for it, after `--treapta-pas`.
    crate::drivers::gpu_tur::TRAIN_513_MM_MODEL_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice && train_513_sm_step && train_513_mm_model, core::sync::atomic::Ordering::SeqCst);
    // P6-198: #513's mixed step only when the list asked for it, last.
    crate::drivers::gpu_tur::TRAIN_513_MIXED_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed, core::sync::atomic::Ordering::SeqCst);
    // P6-215: the fast `mm_tc` programs in a mixed step only when the list asked for it, right after its `--mixt*`.
    crate::drivers::gpu_tur::TRAIN_MIXED_FAST_IN_CYCLE.store((train_mini && train_mixed && train_mixed_fast) || (train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast), core::sync::atomic::Ordering::SeqCst);
    // P6-216: #513's batch through pinned RAM only when the list asked for it, right after `--mixt-513-rapid`.
    crate::drivers::gpu_tur::TRAIN_513_VIA_RAM_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_via_ram, core::sync::atomic::Ordering::SeqCst);
    // P6-217: two batch slots only when the list asked for it, right after `--lot-prin-ram`.
    crate::drivers::gpu_tur::TRAIN_513_SLOTS_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_via_ram && train_513_slots, core::sync::atomic::Ordering::SeqCst);
    // P6-231: dQ / dK / dV on `attn_back_tile_tc16` only when the list asked for it, after `--mixt-513-rapid`.
    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16, core::sync::atomic::Ordering::SeqCst);
    // P6-237: the aligned dQ / dK / dV launches on `attn_back_tile_tc16_v4` only when the list asked for it, after `--atentie-tc16`.
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_v4, core::sync::atomic::Ordering::SeqCst);
    // P6-241: the dS launches on `attn_back_tile0_tc` / `_v4` only when the list asked for it, after `--atentie-tc16` / `--atentie-v4`.
    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds, core::sync::atomic::Ordering::SeqCst);
    // P6-331: dS on v5 (`--pas-atentie-v5`) only with dS on the f16 circuits.
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds && train_513_attn_v5, core::sync::atomic::Ordering::SeqCst);
    // P6-333: dS on v6 (`--pas-atentie-v6`) only with dS on the f16 circuits.
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds && train_513_attn_v6, core::sync::atomic::Ordering::SeqCst);
    // P6-398: F1 (`attn_fwd_tc`'s slot) and D1 (dS + dQKV slots); the driver checks the slots exist (and refuses D1 without
    // both or with T not a multiple of 64).
    crate::drivers::gpu_tur::TRAIN_513_ATTN_F1_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_mixed_fast && train_513_attn_f1, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_H16_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds && train_513_attn_h16, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_FA_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds && train_513_attn_fa, core::sync::atomic::Ordering::SeqCst);
    // P6-245: the aligned products on `mm_tc_v5` only when the list asked for it, after `--atentie-tc16` / `-v4` / `-ds`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V5_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5, core::sync::atomic::Ordering::SeqCst);
    // P6-247: `mm_tc_v6` first in the step only after `--pas-v5`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V6_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6, core::sync::atomic::Ordering::SeqCst);
    // P6-254: `mm_tc_v7` first in the step only after `--pas-v6`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V7_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7, core::sync::atomic::Ordering::SeqCst);
    // P6-260: the board cycle's training runs keep the synthetic batches (their verdicts are measured on them).
    crate::drivers::gpu_tur::BOARD_SYNTH_BATCHES_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
    // P6-259: v7 / v8 / v8n picked by shape in the step only after `--pas-v7`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V8_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8, core::sync::atomic::Ordering::SeqCst);
    // P6-264: the long-sum guard only after `--pas-v8`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V8_LONG_K_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_mm_v8_long_k, core::sync::atomic::Ordering::SeqCst);
    // P6-265: `attn_fwd_tc` in the step only after `--pas-v8` (or `--pas-v8-garda`).
    crate::drivers::gpu_tur::TRAIN_513_ATTN_FWD_TC_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_attn_fwd_tc, core::sync::atomic::Ordering::SeqCst);
    // P6-266: `ln_back_res` in the fast step only after `--pas-v8` (or `--pas-v8-garda` / `--pas-atentie-fwd-tc`).
    crate::drivers::gpu_tur::TRAIN_513_FUSED_BACK_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back, core::sync::atomic::Ordering::SeqCst);
    // P6-268: GELU' in the fast products' tail only over `--pas-rezidual-lipit`.
    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FAST_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast, core::sync::atomic::Ordering::SeqCst);
    // P6-271: GELU forward in the tail of "fc" only over `--pas-gelu-lipit`.
    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FWD_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_gelu_fwd, core::sync::atomic::Ordering::SeqCst);
    // P6-272: the forward residual in the tail of "out" / "proj" only over `--pas-gelu-lipit`.
    crate::drivers::gpu_tur::TRAIN_513_FUSED_RES_FWD_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd, core::sync::atomic::Ordering::SeqCst);
    // P6-273: the `_pf` programs in the `_gelu` / `_res` slots only over `--pas-gelu-lipit`.
    crate::drivers::gpu_tur::TRAIN_513_TAIL_PF_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_tail_pf, core::sync::atomic::Ordering::SeqCst);
    // P6-275: `mm_tc_v9n` in the step only over `--pas-rezidual-inainte-lipit` (the form checks it; here: over `--pas-v8`).
    crate::drivers::gpu_tur::TRAIN_513_MM_V9_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_mm_v9, core::sync::atomic::Ordering::SeqCst);
    // P6-278: the whole step at 100 KiB only over `--pas-rezidual-inainte-lipit` (the form checks it).
    crate::drivers::gpu_tur::TRAIN_513_STEP_100K_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k, core::sync::atomic::Ordering::SeqCst);
    // P6-280: the step per launch only over `--pas-v9 --pas-100k` (the form checks it).
    crate::drivers::gpu_tur::TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && (train_513_tier || train_513_tier_narrow), core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_TIER_WIDE_NT_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier, core::sync::atomic::Ordering::SeqCst);
    // P6-281: dW on v9 only over `--pas-treapta` (the form checks it).
    crate::drivers::gpu_tur::TRAIN_513_DW_V9_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && (train_513_dw_v9 || train_513_dw_wide || train_513_dw_filled || train_513_nt_filled), core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DW_WIDE_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && (train_513_dw_wide || train_513_dw_filled || train_513_nt_filled), core::sync::atomic::Ordering::SeqCst);
    // P6-282: the "after filling" rule (`--pas-v9-plin`, both wide).
    crate::drivers::gpu_tur::TRAIN_513_DW_FILLED_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_dw_filled, core::sync::atomic::Ordering::SeqCst);
    // P6-285: P3p (`--pas-v9-nt-plin`): `_nt` after filling, dW on the old rule.
    crate::drivers::gpu_tur::TRAIN_513_NT_FILLED_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled, core::sync::atomic::Ordering::SeqCst);
    // P6-293: v10 F3b (`--pas-v10`) only over P3p.
    crate::drivers::gpu_tur::TRAIN_513_V10_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10, core::sync::atomic::Ordering::SeqCst);
    // P6-308: the head's backward on v10 (`--pas-v10-cap` / `--pas-v10-cap-dw`) only over `--pas-v10`.
    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && (train_513_v10_cap || train_513_v10_cap_dw), core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_DW_ONLY_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_cap_dw, core::sync::atomic::Ordering::SeqCst);
    // P6-309: F4d (`--pas-v10-cap-x16`) only over the head on v10; F3d (`--pas-v10-opt`) only over `--pas-v10`.
    crate::drivers::gpu_tur::TRAIN_513_V10_X16_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_cap && train_513_v10_x16, core::sync::atomic::Ordering::SeqCst);
    // P6-310: F4e (`--pas-v10-cap-o16`) only over F4d.
    crate::drivers::gpu_tur::TRAIN_513_V10_O16_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16, core::sync::atomic::Ordering::SeqCst);
    // P6-315: F4f (`--pas-v10-cap-r`) only over F4e.
    crate::drivers::gpu_tur::TRAIN_513_V10_XR_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 && train_513_v10_xr, core::sync::atomic::Ordering::SeqCst);
    // P6-323: F4h (`--pas-v10-cap-r3`) only over F4e, in place of F4f.
    crate::drivers::gpu_tur::TRAIN_513_V10_XR3_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 && train_513_v10_xr3, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && (train_513_v10_opt || train_513_v10_opt2), core::sync::atomic::Ordering::SeqCst);
    // P6-318: F3e (`--pas-v10-opt2`) = F3d with `opt_step_h16_v2`.
    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_V2_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_v10 && train_513_v10_opt2, core::sync::atomic::Ordering::SeqCst);
    // P6-301: the 8-bit step (`--pas-q8`) only over P3p; `--pas-q8-v2` only with it.
    crate::drivers::gpu_tur::TRAIN_513_Q8_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_V2_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_v2, core::sync::atomic::Ordering::SeqCst);
    // P6-317: `q8_cols_t` v3 (`--pas-q8-v3`) only with the 8-bit step.
    crate::drivers::gpu_tur::TRAIN_513_Q8_V3_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_v3, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_v10, core::sync::atomic::Ordering::SeqCst);
    // P6-316: F4q (`--pas-q8-cap`) only over `--pas-q8-v10`.
    crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_v10 && train_513_q8_cap, core::sync::atomic::Ordering::SeqCst);
    // P6-320: `q8_rows_cm` (`--pas-q8-rcm`) only with the 8-bit step over `q8_cols_t` v2 / v3.
    crate::drivers::gpu_tur::TRAIN_513_Q8_RCM_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_rcm, core::sync::atomic::Ordering::SeqCst);
    // P6-326: dY read once (`--pas-q8-dy`) only with the 8-bit step over `q8_cols_t` v2 / v3.
    crate::drivers::gpu_tur::TRAIN_513_Q8_DY_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_dy, core::sync::atomic::Ordering::SeqCst);
    // P6-327: the `_pf` products (`--pas-q8-pf`) only with the 8-bit step.
    crate::drivers::gpu_tur::TRAIN_513_Q8_PF_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_pf, core::sync::atomic::Ordering::SeqCst);
    // P6-329: all the weight copies in 3 launches (`--pas-q8-wq`) only with the 8-bit step over v2 / v3.
    crate::drivers::gpu_tur::TRAIN_513_Q8_WQ_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_wq, core::sync::atomic::Ordering::SeqCst);
    // P6-334: the dX / dW pairs on `q8_wq` (`--pas-q8-wqa`) only over `--pas-q8-wq`.
    crate::drivers::gpu_tur::TRAIN_513_Q8_WQA_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_wq && train_513_q8_wqa, core::sync::atomic::Ordering::SeqCst);
    // P6-335: the column sums' second pass on `colsum_tab` (`--pas-q8-cst`) only with the 8-bit step.
    crate::drivers::gpu_tur::TRAIN_513_Q8_CST_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_cst, core::sync::atomic::Ordering::SeqCst);
    // P6-337: the bias sums in `q8_wmax_cs` (`--pas-q8-csw`, over `-wqa` and `-cst`) and the LayerNorm sums on `ln_back_res_cs`
    // (`--pas-q8-lns`, over `-cst`) only with the 8-bit step.
    crate::drivers::gpu_tur::TRAIN_513_Q8_CSW_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_cst && train_513_q8_wqa && train_513_q8_csw, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_LNS_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_cst && train_513_q8_lns, core::sync::atomic::Ordering::SeqCst);
    // P6-340: the products on the persistent `mm_s8_v9n_nt_rs_pp` (`--pas-q8-pp`) only with the 8-bit step, never with `-pf`.
    crate::drivers::gpu_tur::TRAIN_513_Q8_PP_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_pp && !train_513_q8_pf, core::sync::atomic::Ordering::SeqCst);
    // P6-343: `ln_fwd_q8_w` / `q8_rows_w` (`--pas-q8-rw`) only with the 8-bit step (the line puts it last).
    crate::drivers::gpu_tur::TRAIN_513_Q8_RW_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_rw, core::sync::atomic::Ordering::SeqCst);
    // P6-366: the accumulation N = 2 on every step (the witness = the same row without it).
    crate::drivers::gpu_tur::TRAIN_513_Q8_ACCUM2_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_via_ram && train_513_slots && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_accum2, core::sync::atomic::Ordering::SeqCst);
    // P6-345: the producers' partial maxima (`--pas-q8-pmax`) only with the 8-bit step (the line wants `-wqa`).
    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_pmax, core::sync::atomic::Ordering::SeqCst);
    // P6-346: `-pmax` plus the attention producers (`--pas-q8-pmax2`), only with the 8-bit step.
    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX2_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && train_513_q8_pmax2, core::sync::atomic::Ordering::SeqCst);
    // P6-342: the scales on `q8_wscale_u` (`--pas-q8-wsu`) or inside `q8_wmax_sc` (`--pas-q8-wsf`), only with the 8-bit
    // step, never both, never with `-pf` (the line refuses them; the driver also needs `-wqa`).
    crate::drivers::gpu_tur::TRAIN_513_Q8_WSU_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_wsu && !train_513_q8_wsf && !train_513_q8_pf, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_WSF_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_fused_back && train_513_fused_gelu_fast && train_513_fused_res_fwd && train_513_step_100k && train_513_mm_v9 && train_513_tier && train_513_nt_filled && train_513_q8 && (train_513_q8_v2 || train_513_q8_v3) && train_513_q8_wsf && !train_513_q8_wsu && !train_513_q8_pf, core::sync::atomic::Ordering::SeqCst);
    // P6-269: `mm_tc_v8r` in the step only with `--pas-v8`.
    crate::drivers::gpu_tur::TRAIN_513_MM_V8R_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 && train_513_mm_v6 && train_513_mm_v7 && train_513_mm_v8 && train_513_mm_v8r, core::sync::atomic::Ordering::SeqCst);
    // P6-190: the night race only when the list asked for it, last, after `--mm-placi`.
    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race, core::sync::atomic::Ordering::SeqCst);
    // P6-195: the lone `mm_tv_64x64k8` probe only when the list asked for it, right after `--cursa-mm`.
    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race && train_513_probe64, core::sync::atomic::Ordering::SeqCst);
    // P6-201: the occupancy probe only when the list asked for it, right after `--cursa-mm`.
    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race && train_513_occupancy, core::sync::atomic::Ordering::SeqCst);
    // P6-178: the resident run twice (window, then RAM) only when the list asked for it, right after `--vram`.
    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(train_mini && train_vram && train_ram, core::sync::atomic::Ordering::SeqCst);
    // P6-119 (C-157 point 3): the second diet only when the list asked for it, only for this chain's #513.
    crate::drivers::gpu_tur::DIET2_IN_CYCLE.store(diet2, core::sync::atomic::Ordering::SeqCst);
    // P6-123 (C-155 point 3): the argmax on the board only when the list asked for it, only for this chain's model.
    crate::drivers::gpu_tur::ARGMAX_IN_CYCLE.store(argmax, core::sync::atomic::Ordering::SeqCst);
    // P6-126 (C-155 point 4): the argmax without the copy likewise only when the list asked for it.
    crate::drivers::gpu_tur::ARGMAX_TOP_IN_CYCLE.store(argmax_top, core::sync::atomic::Ordering::SeqCst);
    // P6-145 (C-157 point 7): the batch only when the list asked for it (the parser lets it only with the argmax without
    // the copy and the default list).
    let batch = batch && argmax_top;
    crate::drivers::gpu_tur::BATCH_IN_CYCLE.store(batch, core::sync::atomic::Ordering::SeqCst);
    // P6-240: `token32` only when the list asked for it, only after this chain's texts.
    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(token32, core::sync::atomic::Ordering::SeqCst);
    // P6-243: `token32_v2` after it, only when the list asked for it.
    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(token32 && token32_v2, core::sync::atomic::Ordering::SeqCst);
    // P6-255: `token32_v2c` after it, only when the list asked for it.
    crate::drivers::gpu_tur::TOKEN32_V2C_IN_CYCLE.store(token32 && token32_v2 && token32_v2c, core::sync::atomic::Ordering::SeqCst);
    // P6-257: `token32_v3` after it, only when the list asked for it.
    crate::drivers::gpu_tur::TOKEN32_V3_IN_CYCLE.store(token32 && token32_v2 && token32_v3, core::sync::atomic::Ordering::SeqCst);
    if token32 {
        text.push_str("\n(token32: cerut de lista (--token32); dupa textele lui #513, aceleasi texte inca o data cu programul nou `token32` (92 registre, 2176 B partajati, blocuri de 32): tot simbolul intr-o singura lansare, G grupuri care se intalnesc la o bariera pe toata placa intre operatii; intai G = SM-uri x 8 (384, treapta 32 KiB), apoi doar daca a trecut G = SM-uri x 16 (768, treapta 64 KiB); limita 100 ms pe lansare; trece = aceleasi simboluri si aceeasi amprenta a logit-urilor ca rularea obisnuita, contorul barierei (n - 1) x G la fiecare simbol; o lansare care nu se termina = oprire, nimic altceva trimis cu token32; prezis Cyber-GPU: aceleasi simboluri, la 384 ~1,26 ms pe simbol, la 768 ~1,0 ms)\n");
    }
    if token32 && token32_v2 {
        text.push_str("\n(token32_v2: cerut de lista (--token32-v2); dupa token32, aceleasi texte inca o data cu programul token32_v2 (acelasi cod ca token32, aceleasi 92 registre si 2176 B partajati; doar 173 de citiri trec prin L1 in loc de L2) si cu lista de lucru scrisa doar unde se schimba fata de simbolul dinainte (work_list_changes, ~38 de cuvinte din 5632); aceleasi G si aceeasi limita; trece = aceleasi simboluri si aceeasi amprenta ca rularea obisnuita, contorul barierei (n - 1) x G; daca amprenta difera, token32_v2 se opreste; nu porneste daca token32 s-a oprit; prezis Cyber-GPU: placa la 384 0,9-1,75 ms pe simbol, la 768 0,95-2,1 ms (token32 a avut 3,86 ms, lista obisnuita 1,07), partea driverului ~0,9-1,2 ms in loc de 4,6)\n");
    }
    if token32 && token32_v2 && token32_v2c {
        text.push_str("\n(token32_v2c: cerut de lista (--token32-v2c); dupa un token32_v2 care a trecut, aceleasi texte inca o data cu programul de masurat token32_v2c (aceeasi aritmetica ca token32_v2, 99 registre, QMD-ul lui propriu) doar la G = SM-uri x 16 (768): la inceputul si la sfarsitul fiecarei operatii citeste ceasul SM-ului si scrie intr-o zona separata din memoria placii (~267 KiB), citita la sfarsitul fiecarui text; in jurnal randurile `kc` ale ultimului simbol (sumar + 3 pe fiecare fel de operatie); trece = aceleasi simboluri si aceeasi amprenta ca rularea obisnuita, contorul barierei (n - 1) x G; nimic nou scris in registrele placii; prezis Cyber-GPU: placa cel mult +3 % fata de token32_v2, ceasul SM dedus 1 400-2 000 MHz, bariera dupa cel mai lent 0,14-0,40 ms)\n");
    }
    if token32 && token32_v2 && token32_v3 {
        text.push_str("\n(token32_v3: cerut de lista (--token32-v3); dupa un token32_v2 care a trecut, aceleasi texte inca o data cu programul token32_v3 (aritmetica lui token32_v2, 97 registre, QMD-ul lui propriu): cele 25 de LayerNorm sunt calculate de fiecare grup al inmultirii care le citeste iesirea (qkv, fc, logit-uri), deci lista are 63 de operatii pe simbol in loc de 88 (token_ln::work_list_ln) si 25 de bariere mai putin; G = SM-uri x 8 apoi x 16; trece = aceleasi simboluri si aceeasi amprenta ca rularea obisnuita, contorul barierei (n - 1) x G cu n = operatiile listei lipite; daca amprenta difera, token32_v3 se opreste; nimic nou scris in registrele placii; prezis Cyber-GPU: aceiasi biti, placa la G = 768 1,18-1,38 ms pe simbol (token32_v2: 1,666), ~505-560 simb/s cu driverul)\n");
    }
    if batch {
        text.push_str("\n(lotul, simbolul ales ramane pe placa: cerut de lista (--lot); dupa textele cu argmax fara copie, aceeasi generare inca o data pe loturi: programul nou `embed_dev` (19 registre, blocuri de 256) citeste simbolul din rezultatul argmax al pozitiei de dinainte, deci mai multe pozitii (88 de lansari fiecare, invalidare inaintea fiecarei lansari) intra intr-o singura trimitere si o singura sonerie; intai loturi de 4, apoi tot textul (sau cat incape in zona de comenzi); trece = aceleasi simboluri si aceleasi 4 cuvinte argmax pe fiecare pozitie ca rularea cu o pozitie pe trimitere; Cyber-GPU estimeaza ~710-800 simb/s)\n");
    }
    if argmax_top {
        text.push_str("\n(argmax fara copie: cerut de lista (--argmax-fara-copie); fiecare simbol se termina doar cu programul `argmax` (ca in os-340, fara copierea logit-urilor); OS-ul citeste cei 16 octeti si ia simbolul de acolo; dupa placa, procesorul calculeaza simbolul fiecarei pozitii: trebuie sa fie acelasi; logit-urile nu se mai citesc, deci fara amprenta si fara abaterea lor)\n");
    }
    if argmax {
        text.push_str("\n(argmax pe placa: cerut de lista (--argmax-placa); program nou `argmax` (256 de fire, o bariera, 16 octeti scrisi in RAM) dupa copierea logit-urilor, in acelasi simbol; la fiecare pozitie cele 4 cuvinte = argmax_result al logit-urilor copiate, prag 0; simbolul ales tot pe procesor)\n");
    }
    if diet2 && argmax_top {
        text.push_str("\n(dieta 2 a driverului: ceruta de lista (--dieta2), cu argmax fara copie: doar bucatile A+B (doua inregistrari citite pe cele mai multe pozitii, asteptarea planificata); nimic nou pentru placa; aceleasi simboluri, fara amprenta; Cyber-GPU asteapta driverul ~410-460 us in loc de ~608)\n");
    } else if diet2 {
        text.push_str("\n(dieta 2 a driverului: ceruta de lista (--dieta2); nimic nou pentru placa: doua inregistrari citite pe cele mai multe pozitii, asteptarea planificata, amprenta dupa ceas, argmax pe biti; aceleasi simboluri si aceeasi amprenta)\n");
    }
    if p8 {
        text.push_str("\n(P8, primul calcul cu circuitele speciale: cerut de lista (--p8); dupa textele lui #513, programul mma16_f16 de 6 ori cu 6 seturi fixe, judecat pe procesor cu toleranta scrisa; trece = 6 seturi in toleranta si identitate 256/256 exacte)\n");
    }
    if p8 && p8_s8 {
        text.push_str("\n(proba int8 pe circuitele speciale: ceruta de lista (--p8-s8); dupa P8, programul mma16_s8 (nou pentru placa: 32 de registre, un warp, fara memorie partajata) de 11 ori cu 11 seturi fixe (8 aleatoare, 3 margini), judecat bit cu bit pe procesor; trece = 11 / 11 seturi cu aceiasi biti ca oracolul)\n");
    }
    if barrier {
        text.push_str("\n(proba barierei pe toata placa: ceruta de lista (--bariera); dupa textele lui #513, programul grid_barrier (nou pentru placa: 19 registre, blocuri de 32, adunari atomice pe un contor in VRAM) cu G = SM-uri x 1, R = 1 apoi 1001, limita 100 ms pe lansare; doar daca trece, la fel cu G = SM-uri x 2; trece = contorul R x G si niciun cuvant vechi; o lansare care nu se termina = BLOCATA, nimic altceva trimis)\n");
    }
    if barrier_wide {
        text.push_str("\n(proba barierei larga: ceruta de lista (--bariera-larga); acelasi program grid_barrier, aceleasi bufere si limita 100 ms pe lansare ca --bariera, doar G = SM-uri x 8 (384), R = 1 apoi 1001; doar daca trece, G = SM-uri x 16 (768); trece = contorul R x G si niciun cuvant vechi; o lansare care nu se termina = BLOCATA, nimic altceva trimis; prezis Cyber-GPU: 384 TRECE, o bariera 1,2-2,5 us; 768 TRECE, 1,5-4,0 us)\n");
    }
    if colsum {
        text.push_str("\n(primul program inapoi al antrenarii: cerut de lista (--colsum); dupa textele lui #513, programul colsum (sumele pe coloane ale unui gradient) de 5 ori cu 5 seturi fixe, judecat pe procesor cu marginea scrisa; trece = 5 seturi in margine, garzile neatinse; predictia Cyber-GPU: 3778 / 3778 elemente exacte fata de model)\n");
    }
    if golden {
        text.push_str("\n(pasul de aur mic pe placa: cerut de lista (--pas-aur); dupa textele lui #513, un pas intreg de antrenare al modelului mic (2 straturi, C 64, lot 2 x 32) de 10 ori NUMAI pe placa, pentru sgd (73 de lansari pe pas) si adamw_513 (75), cate o trimitere pe pas; 11 programe noi pentru placa (mm_train, xent, ln_fwd, ln_back, gelu_tr, attn_fwd, attn_back, emb_fwd, emb_back, gnorm, opt_step) + colsum + vadd; arena ~2,8 MiB in RAM; judecat fata de PyTorch in tolerantele hub-ului; trece = kt pas-aur verdict 1 la ambele retete, toate cifrele sub 1000 promile; datele de pe stick: antrenare/pas_de_aur_mic sau integrare/kronos/pas_de_aur_mic)\n");
    }
    if mm_tc {
        text.push_str("\n(proba mm_tc, inmultirea antrenarii pe circuitele speciale: ceruta de lista (--mm-tc); dupa textele lui #513, programul mm_tc (nou pentru placa: 64 de registre, blocuri de 128, 24 KiB de memorie partajata + o bariera, grila cu y > 1) de 5 ori cu 5 seturi fixe mici (judecate pe procesor cu marginea scrisa), apoi setul de timp qkv-513 (6144 x 2304 x 768, ~82,6 MB in VRAM, 5 lansari, judecat pe 3 benzi); trece = toate seturile rulate in margine, garzile neatinse; predictia Cyber-GPU: abaterea maxima sub 100 promile, qkv-513 la 8-17 TFLOP/s)\n");
    }
    if mm_tc && mm_tc_pf {
        text.push_str("\n(mm_tc_pf langa mm_tc: cerut de lista (--mm-tc-pf); in proba mm_tc, dupa fiecare set, acelasi set cu programul mm_tc_pf (aceeasi treaba ca mm_tc, cu citirile cerute in avans; nou pentru placa: 248 de registre, blocuri de 128, 24 KiB de memorie partajata + o bariera), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median al amandurora; trece = aceiasi biti ca mm_tc pe toate seturile; predictia Cyber-GPU: qkv-513 ~3-5 TFLOP/s (os-423: 1,03); sub 2 = frana e altundeva)\n");
    }
    if mm_tc && mm_tc_v4 {
        text.push_str("\n(mm_tc_v4 langa mm_tc: cerut de lista (--mm-tc-v4); in proba mm_tc, dupa fiecare set (si dupa mm_tc_pf, daca e cerut), acelasi set cu programul mm_tc_v4 (aceeasi treaba ca mm_tc_pf, cu citiri de 128 de biti = 4 numere pe citire; nou pentru placa: 128 de registre, blocuri de 128, 24 KiB de memorie partajata + o bariera), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate; predictia Cyber-GPU: qkv-513 ~5-9 TFLOP/s (os-423: 1,03); sub x1,5 fata de mm_tc_pf = frana e altundeva)\n");
    }
    if mm_tc && mm_tc_v5 {
        text.push_str("\n(mm_tc_v5 langa mm_tc: cerut de lista (--mm-tc-v5); in proba mm_tc, dupa fiecare set (si dupa mm_tc_v4), acelasi set cu programul mm_tc_v5 (aceeasi treaba si aceeasi bucla ca mm_tc_v4, dar iesirea scrisa prin cate 1 KiB pe grup de fire, deci blocul cere 12 KiB de memorie partajata in loc de 24: la treapta 64 KiB intra 4 blocuri pe unitate in loc de 2; nou pentru placa: programul mm_tc_v5, 128 de registre, blocuri de 128, 12 KiB + o bariera), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate; predictia Cyber-GPU (cu --mm-tc-64k): mm_tc_v5@64k qkv-513 1,59-1,94 ms = 11,2-13,7 TFLOP/s (mm_tc_v4@64k 2,62 ms); peste 2,19 ms ocuparea nu e frana si ramane mm_tc_v4)\n");
    }
    if mm_tc && mm_tc_v7 {
        text.push_str("\n(mm_tc_v7 langa mm_tc: cerut de lista (--mm-tc-v7); in proba mm_tc, dupa fiecare set (si dupa mm_tc_v6), acelasi set cu programul mm_tc_v7 (aceeasi treaba, lansare si aceiasi biti ca mm_tc_v6, dar randurile din memoria partajata au 16 octeti de umplutura, ca citirile sa nu se mai loveasca in aceleasi banci; nou pentru placa: programul mm_tc_v7, 128 de registre, blocuri de 128, 14 336 octeti partajati + o bariera, tot 4 blocuri pe unitate la treapta 64 KiB), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 (si qkv-513-dx / -dw cu --mm-tc-dxdw) tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate; predictia Cyber-GPU, v7 fata de v6: qkv-513 x1,00-1,20, qkv-513-dx x1,05-1,40, qkv-513-dw x1,10-1,60)\n");
    }
    if mm_tc && mm_tc_v8 && mm_tc_v8r && mm_tc_v9 {
        text.push_str("\n(mm_tc_v9 langa mm_tc_v8n / mm_tc_v8r: cerut de lista (--mm-tc-v9; C-168 p.3, PREDARE Cyber-GPU 5439742, nota C-168_P3h); in proba mm_tc, dupa mm_tc_v8r, sase programe noi, fiecare cu transpunerile fixate in el, deci fiecare ruleaza doar pe setul formei lui: mm_tc_v9_nt / mm_tc_v9n_nt pe qkv-513 (inainte), mm_tc_v9_nn / mm_tc_v9n_nn pe qkv-513-dx, mm_tc_v9_tn / mm_tc_v9n_tn pe qkv-513-dw (cu --mm-tc-dxdw); celelalte seturi: alta forma, sarite; v9 = bucati de 128x128, 256 de fire, 40 960 octeti partajati; v9n = 128x64, 128 de fire, 30 720 octeti; registrele fiecaruia in QMD (128-168); aceeasi treaba si aceleasi argumente ca mm_tc; nou pentru placa: doar cele sase programe, nicio scriere in registre, niciun firmware), iesirea comparata octet cu octet cu a lui mm_tc; trece = aceiasi biti ca mm_tc pe toate seturile rulate (X4); predictia Cyber-GPU (X5, DEDUS 40 %, la 64 KiB): qkv-513 / dX / dW la 27-31 TFLOP/s (qkv 0,70-0,80 ms; azi v8r 0,981, v8n ~1,01); sub 25 TFLOP/s = modelul lor e gresit; cel mai incet dupa listare: _nn (dX))\n");
    }
    if mm_tc && mm_tc_v8 && mm_tc_v8r {
        text.push_str("\n(mm_tc_v8r langa mm_tc_v8 / mm_tc_v8n: cerut de lista (--mm-tc-v8r; C-168 p.3 urmarea, PREDARE Cyber-GPU 35cdbd3, nota C-168_P3d); in proba mm_tc, dupa mm_tc_v8n, acelasi set o data cu programul mm_tc_v8r (mm_tc_v8 cu alta ordine a citirilor din felie: intai B, apoi A cate una; aceeasi treaba, grila, memorie partajata si aceiasi biti ca v8; 120 de registre in QMD in loc de 128; nou pentru placa: doar programul, nicio scriere in registre), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; trece = aceiasi biti ca mm_tc pe toate seturile rulate (V1); predictia Cyber-GPU (la 64 KiB): qkv-513 mm_tc_v8r 0,85-1,01 ms (v8 1,063, v8n 1,012 in os-500) (V2), qkv-513-dx 0,83-0,99 ms (v8 1,037) (V3), qkv-513-dw 1,40-1,60 ms (v8 1,650) (V4); v8r cu cel putin x1,05 mai rapid ca v8 pe qkv si dX = copiile de registre erau frana lui v8, sub x1,03 = nu contau)\n");
    }
    if mm_tc && mm_tc_v8 {
        text.push_str("\n(mm_tc_v8 si mm_tc_v8n langa mm_tc: cerut de lista (--mm-tc-v8); in proba mm_tc, dupa fiecare set (si dupa mm_tc_v7), acelasi set o data cu programul mm_tc_v8 (bucati de 128x128 din C, 256 de fire pe bloc, 128 de registre, 24 576 octeti partajati, 2 blocuri pe unitate la treapta 64 KiB) si o data cu mm_tc_v8n (bucati de 128 de randuri x 64 de coloane, 128 de fire, 144 de registre, 18 432 octeti, 3 blocuri); aceeasi treaba si aceleasi argumente ca mm_tc_v7, citirile din memoria partajata doar cu ldsm; nou pentru placa: cele doua programe, nicio scriere in registre), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 (si qkv-513-dx / -dw cu --mm-tc-dxdw) tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate (G4); predictia Cyber-GPU (G5, G6, la 64 KiB): qkv-513 mm_tc_v8 0,75-0,96 ms (v7 1,196), qkv-513-dx mm_tc_v8 0,72-0,92 ms (v7 1,147), qkv-513-dw mm_tc_v8n 1,02-1,30 ms (v7 1,464), mm_tc_v8 pe dW 1,22-1,56; sub x1,15 fata de v7 la qkv-513 = frana nu e la citirile din memoria partajata)\n");
    }
    if mm_tc && mm_tc_v6 {
        text.push_str("\n(mm_tc_v6 langa mm_tc: cerut de lista (--mm-tc-v6); in proba mm_tc, dupa fiecare set (si dupa mm_tc_v5), acelasi set cu programul mm_tc_v6 (aceeasi treaba, lansare, bloc de 12 KiB si aceiasi biti ca mm_tc_v5, dar in bucla fiecare fir scrie cele 4 valori f16 ale unui vector dintr-o singura scriere de 64 de biti; nou pentru placa: programul mm_tc_v6, 128 de registre, blocuri de 128, 12 KiB + o bariera), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate; predictia Cyber-GPU (cu --mm-tc-64k): mm_tc_v6@64k qkv-513 1,70-1,87 ms (mm_tc_v5@64k 1,87); castigul principal e la inmultirile transpuse din pas, pe care proba nu il vede)\n");
    }
    if mm_tc && mm_tc128_v4 {
        text.push_str("\n(mm_tc128_v4 langa mm_tc: cerut de lista (--mm-tc128-v4); in proba mm_tc, dupa fiecare set (si dupa mm_tc_pf / mm_tc_v4, daca sunt cerute), acelasi set cu programul mm_tc128_v4 (aceeasi treaba ca mm_tc128, pe placi 128 x 128, cu citiri in avans de 128 de biti = 4 numere pe citire; nou pentru placa: 168 de registre, blocuri de 256, 24 KiB de memorie partajata), doar pe seturile aliniate (celelalte: nealiniat, sarit), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median; trece = aceiasi biti ca mm_tc pe toate seturile rulate; predictia Cyber-GPU: qkv-513 ~4-7 TFLOP/s, cam cat mm_tc_v4; daca nu e macar x1,2 fata de mm_tc_v4, ramane mm_tc_v4)\n");
    }
    if mm_tc && mm_tc_64k {
        text.push_str("\n(mm_tc* la treapta 64 KiB: cerut de lista (--mm-tc-64k); in proba mm_tc, dupa fiecare set, acelasi set inca o data cu mm_tc si cu fiecare program cerut langa el, lansate cu treapta memoriei comune 64 KiB (aceleasi campuri ca --treapta-pas din os-431: 2 blocuri pe unitate in loc de 1), iesirea comparata octet cu octet cu a lui mm_tc la treapta de azi; randurile lor au numele cu @64k; la qkv-513 tot 5 lansari si timpul median; nou pentru placa: nimic (aceleasi programe, aceleasi campuri); predictia Cyber-GPU: aceiasi biti, mm_tc_pf qkv-513 x1,6-1,9 -> ~4,4-5,2 TFLOP/s)\n");
    }
    if mm_tc && mm_tc_64k && mm_tc_100k {
        text.push_str("\n(v8n, v8r si cele sase mm_tc_v9 si la treapta 100 KiB: cerut de lista (--mm-tc-100k; C-168 p.3, PREDARE Cyber-GPU P3j b1dba96, nota C-168_P3j_treapta-100k): dupa rularea @64k a fiecaruia, inca o rulare cu treapta memoriei comune 100 KiB (QMD MIN = TARGET = MAX = 26, to_bytes_with_sm_config_ga10x), restul QMD-ului neschimbat, iesirea comparata octet cu octet cu a lui mm_tc; randurile lor au numele cu @100k, iar in kt si timpii dX / dW ai lui v8n / v8r; nou pentru placa: doar valoarea 26 in cele trei campuri SM_CONFIG ale QMD-ului (niciun program nou, nicio scriere in registre); asteptat (Cyber-GPU, scris inainte): Z4 placa ia 26 fara eroare si aceiasi biti, Z5 v9n -10...-25 % fata de @64k (v9n_nt 1,135 ms -> 0,85-1,02), martorii v9_nn / v8n / v8r in +-3 %; o lansare @100k cu eroare sau blocaj = Z4 ratat, nu se reincearca)");
    }
    if mm_tc && mm_tc_64k && mm_tc_dxdw {
        text.push_str("\n(seturile inapoi ale lui qkv, cerute de lista (--mm-tc-dxdw; C-157, PREDARE Cyber-GPU 1cb1846, nota C-157_P2zzh punctul 3.2): dupa qkv-513, inca doua produse de timp ale aceleiasi bucati: qkv-513-dx (6144 x 768 x 2304, fara steag) si qkv-513-dw (2304 x 768 x 6144, A transpus), fiecare ~83 MB in VRAM, intrarile urcate si recitite inainte de orice lansare, 5 lansari cu mm_tc si cu fiecare program cerut langa el (si @64k), benzile comparate cu modelul si bit cu bit cu mm_tc; nou pentru placa: nimic (aceleasi programe, alte date); predictia Cyber-GPU (scrisa inainte): dX v6 / v5 x1,00-1,10, dW v6 / v5 x1,15-1,70, v5 pe dW mai lent decat pe dX (>= x1,15); qkv-513 cu v6@64k 1,44-1,78 ms)\n");
    }
    if mm_tc && mm_tc_64k && mm_tc_dxdw && mm_tc_v8r && mm_tc_only_dw {
        text.push_str("\n(randul scurt dW: cerut de lista (--mm-tc-doar-dw; C-168 p.3, Cyber-GPU 0665360, docs/C-168_OS521_100K.md punctul 3.2): in proba mm_tc, dintre seturile mari doar qkv-513-dw (fara qkv-513 si qkv-513-dx), iar dintre insotitori doar programele de dW: mm_tc_v8n, mm_tc_v8r, mm_tc_v9_tn, mm_tc_v9n_tn (la 64 KiB si, cu --mm-tc-100k, la 100 KiB); mm_tc ramane reperul de biti; scopul: toti timpii dW in fereastra de 1 800 s (os-521: lantul 2 610 s, dW in afara); nou pentru placa: nimic (aceleasi programe, aceleasi date); intrebarea: bate v9n_tn@100k pe v8n@64k pe dW?)\n");
    }
    if mm_tc && mm_tc_s8 {
        text.push_str("\n(inmultirea pe 8 biti mm_s8: ceruta de lista (--mm-tc-s8; C-169 I2, nota Cyber-GPU B1_mm-s8, c16f82c): imediat inaintea probei mm_tc, programul mm_s8 (intregi cu semn pe 8 biti, sume pe 32 de biti pe nucleele tensoriale, placi 128 x 128; nou pentru placa: 104 registre, blocuri de 256, 16 KiB partajati, o bariera; SHA-256 verificat, mapat cu pagina de paza) pe 50 de seturi mici in RAM (6 forme x 8 optiuni TA / TB / BIAS + doua seturi extreme -128 / 127 cu K = 3 072), apoi, doar daca toate trec, pe formele #513 qkv-513 (6144 x 2304 x 768), qkv-513-dx si qkv-513-dw in VRAM (intrarile urcate si recitite inainte de orice lansare), cate 5 lansari cu timpul placii; C si o garda umplute inainte cu 0x7fff_fff7; verdict BIT CU BIT fata de oracolul mm_s8_ref (la intregi nu se rotunjeste nimic): pe seturile mici tot C, pe cele mari 6 randuri si garda; randuri kt mm_s8 <forma> median ns si TOPS, de comparat cu mm_tc_v9 @100k din acelasi ciclu; nicio scriere noua in registrele placii)\n");
    }
    if mm_tc && mm_tc_f16 {
        text.push_str("\n(inmultirea cu operanzii cititi ca f16 (v10): ceruta de lista (--mm-tc-f16; C-168 v10 F2, nota Cyber-GPU C-168_V10_F1_mm-tc-f16, 2a20086): imediat inaintea probei mm_tc (dupa mm_s8 / mm_s8_v9, daca sunt cerute), programele mm_tc_v10n_nt (propus: placi 128 x 64, 128 de fire, 136 registre, 30 720 B partajati) si mm_tc_v10_nt (128 x 128, 256 de fire, 112 registre, 40 960 B), acelasi produs ca mm_tc_v9n_nt / mm_tc_v9_nt (doar optiunea TB, +BIAS), dar A si B citite din copii f16 facute pe procesor (rotunjire la cel mai apropiat, ca v9); nou pentru placa: doar aceste doua programe (citiri si scrieri de 128 de biti pe date f16); SHA-256 verificate, mapate cu pagina de paza, treapta memoriei comune 100 KiB (ca v9); intai cele 12 seturi mici ale notei in RAM: mm_tc (reperul), apoi v9 _nt pe f32 si v10 _nt pe copiile f16, C si o garda umplute inainte cu o santinela, verdict BIT CU BIT fata de mm_tc; apoi, doar daca toate trec, qkv-513 (6144 x 2304 x 768, TB + BIAS) in VRAM @100k (intrarile si copiile urcate si recitite o data, in afara cronometrului), in ordinea mm_tc_v9n_nt, mm_tc_v10n_nt, mm_tc_v9_nt, mm_tc_v10_nt, cate 5 lansari, v10 fata de v9 bit cu bit pe 6 randuri + garda; randuri kt mm_tc_v10n_nt@100k qkv-513 median ns; prezis (Cyber-GPU, 35 %): v10n_nt 0,70-0,82 ms, v10_nt 0,66-0,76 ms; poarta G-v10: cel mai bun v10 cu cel putin 5 % sub cel mai bun v9)\n");
    }
    if mm_tc && mm_tc_f16_dxdw {
        text.push_str("\n(dX si dW cu operanzii cititi ca f16 (v10): ceruta de lista (--mm-tc-f16-dxdw; C-168 v10 F4a, nota Cyber-GPU C-168_V10_F4a_dxdw, 34ef008): imediat inaintea probei mm_tc (dupa proba _nt, daca e ceruta), programele mm_tc_v10_nn (dX, placi 128 x 128, 256 de fire, 120 registre, 40 960 B partajati), mm_tc_v10n_nn_t2 (dX, 128 x 64, 128 de fire, 144 registre, 30 720 B), mm_tc_v10_tn (dW, 128 x 128, 112 registre) si mm_tc_v10n_tn_t2 (dW, 128 x 64, 136 registre), acelasi produs ca mm_tc_v9*_nn / _tn, dar A si B citite din copii f16 facute pe procesor; nou pentru placa: aceste patru programe (instructiuni noi pentru noi: ldsm.16.m8n8.trans, movm.16.m8n8.trans, perechi prmt); SHA-256 verificate, mapate cu pagina de paza, treapta memoriei comune 100 KiB; intai cele 24 de seturi mici ale notei in RAM (_nn si _tn, latimi 64 / 128, cu si fara BIAS): mm_tc (reperul), apoi v9 si v10 de aceeasi asezare, C si o garda umplute inainte cu o santinela, verdict BIT CU BIT fata de mm_tc; apoi, doar daca toate trec, in VRAM @100k (intrarile si copiile urcate si recitite o data, in afara cronometrului): dX qkv-513-dx (6144 x 768 x 2304) in ordinea mm_tc_v9n_nn, mm_tc_v10n_nn_t2, mm_tc_v9_nn, mm_tc_v10_nn si dW qkv-513-dw (2304 x 768 x 6144, TA) in ordinea mm_tc_v9_tn, mm_tc_v10_tn, mm_tc_v9n_tn, mm_tc_v10n_tn_t2, cate 5 lansari, v10 fata de v9 bit cu bit pe 6 randuri + garda; randuri kt mm_tc_v10*@100k dx|dw median ns; prezis (Cyber-GPU, 40 %): cel mai bun v10 / cel mai bun v9 780-900 promile pe dX, 780-950 pe dW; poarta G-v10b: cel mult 950 promile, separat pe dX si pe dW)\n");
    }
    if mm_tc && mm_s8_split {
        text.push_str("\n(proba de despartire a lui mm_s8_v9n_nt_rs: ceruta de lista (--mm-s8-desparte; C-169 §63, nota Cyber-GPU C-169_S63_mm-s8-desparte, 42ea226): imediat inaintea probei mm_tc (dupa randul scurt pe 8 biti, daca e cerut), programul pasului mm_s8_v9n_nt_rs si programul de proba mm_s8_v9n_nt_rs_ns (nou pentru placa: aceeasi imma, aceleasi citiri, scrie doar elementele egale cu santinela, iar cu santinela probei niciunul; 128 registre, SHA-256 verificat, mapat cu pagina de paza), treapta 100 KiB; intai 7 seturi mici in RAM: D0 bit cu bit fata de oracol (mm_s8_ref + rescale_gpu_order), D2 pe 2 seturi: C neatins; apoi, doar daca trec, cele 8 forme ale pasului la lot 6 intr-un buffer din VRAM (intrarile urcate si recitite o data): D0 forma intreaga, D1 acelasi program cu k = 64, D2 programul de proba cu k = 64, cate 20 de lansari, mediana; randuri kt mm_s8_desparte <forma> d0|d1|d2 si suma x12; asteptat D0 x12 11,6-12,6 ms, D1 x12 ~4,0 ms (2,6-5,5), D1 - D2 ~9 us pe val; nimic in pas, nicio scriere noua in registrele placii)\n");
    }
    if mm_tc && mm_s8_split && mm_s8_d3 {
        text.push_str("\n(D3 in proba de despartire: ceruta de lista (--mm-s8-d3; C-169 §70, nota Cyber-GPU C-169_S70_mm-s8-pp, f6c6318): programul persistent mm_s8_v9n_nt_rs_pp (nou pentru placa: aceleasi imma, citiri si scrieri ca mm_s8_v9n_nt_rs, cel mult 144 de blocuri care lucreaza placile pe rand; 100 080 B, 160 registre, SHA-256 verificat, mapat cu pagina de paza), grila grid_pp, cbuf cbuf_rs_pp; intai bit cu bit pe seturile mici (si unul de 216 placi), apoi pe cele 8 forme cu K intreg, langa D0, cate 20 de lansari, mediana; Cyber-GPU (scris inainte): suma D3 x 12 fata de D0 x 12 -0,4...-1,0 ms)");
    }
    if mm_tc && q8_s2 {
        text.push_str("\n(randul scurt pe 8 biti: cerut de lista (--q8-s2; C-169 S2, nota Cyber-GPU C-169_S2_rand-8biti, 997b1cc): imediat inaintea probei mm_tc (dupa probele f16, daca sunt cerute), lista de lansari q8_linear a unui Linear pe 8 biti, fwd / dX / dW, in doua feluri: lantul (q8_rows / q8_colmax + q8_cols_t, mm_s8_v9n_nt, q8_rescale; 15 lansari pe Linear) si lipit (aceleasi, cu mm_s8_v9n_nt_rs la capat; 12 pe Linear); nou pentru placa: q8_rows, q8_colmax, q8_cols_t, q8_rescale, mm_s8_v9n_nt_rs (n-au rulat pe placa); SHA-256 verificate, mapate cu pagina de paza, toate bufferele in VRAM, fiecare lansare trimisa singura; intai 4 seturi mici (128x128x256, 256x768x128, 128x512x128, 256x768x2304, datele testului T336), out si o garda umplute inainte cu o santinela, verdict BIT CU BIT fata de oracolul q8_step::linear_* (Kronos A, F32); apoi, doar daca toate trec, qkv 3072x768x2304, fc 3072x768x3072, proj 3072x3072x768 (lot 6, date aleatoare): lantul si lipit, cate o incalzire + 20 de rulari ale listei, mediana fiecarei lansari (randuri kt q8 <forma> <produs> <capat> <program>#<i>: <ns>), suma pe produs si pe Linear, verdict lipit = lantul bit cu bit; prezis (Cyber-GPU): seturile mici = oracolul 85 %, lipit = lantul 90 %, qkv fwd 0,14-0,20 ms, Linear qkv intreg lantul 0,80-1,15 ms, lipit 0,62-0,95 ms)\n");
    }
    if mm_tc && mm_tc_s8v9 {
        text.push_str("\n(inmultirea pe 8 biti pe scheletul v9: ceruta de lista (--mm-tc-s8-v9; C-169 I3, nota Cyber-GPU C-169_I3_mm-s8-v9, a66d508): imediat inaintea probei mm_tc (dupa mm_s8, daca e cerut), programele mm_s8_v9n_nt (propus: placi 128 x 64, 128 de fire, 128 registre, 30 720 B partajati) si mm_s8_v9_nt (comparatie: 128 x 128, 256 de fire, 112 registre, 40 960 B), o bariera fiecare, ambii operanzi cu K pe rand (doar optiunea TB, +BIAS); nou pentru placa: doar aceste doua programe (instructiunea imma, deja trecuta in os-526 / os-529); SHA-256 verificate, mapate cu pagina de paza, treapta memoriei comune 100 KiB (ca v9); intai seturile mici ale notei in RAM, pe fiecare program pe care il incape, apoi, doar daca toate trec, qkv 6144 x 2304 x 768, dX 6144 x 768 x 2304 si dW 2304 x 768 x 6144 in VRAM (intrarile urcate si recitite o data), trei rulari (ingust @100k, lat @100k, ingust @64k) cate 5 lansari; C si o garda umplute inainte cu 0x7fff_fff7; verdict BIT CU BIT fata de mm_s8_ref; randuri kt mm_s8_v9n_nt@100k <forma> median ns; prezis ingust @100k: qkv 0,30-0,48 ms, dX 0,26-0,42 ms, dW 0,28-0,48 ms)\n");
    }
    if mm_tc && mm_tc_64k && mm_tc_diag {
        text.push_str("\n(proba de diagnostic a timpului inmultirii: ceruta de lista (--mm-tc-diag; C-168 p.3 P3l, PREDARE Cyber-GPU 0665360, nota C-168_P3l_diag-timp): pe qkv-513 (6144 x 2304 x 768, TB) cu operanzii repetati (prima felie K de 32 de coloane a lui A si B repetata, mm_tc_diag::tiled_operands), mm_tc (reperul de biti si timp), apoi martorul mm_tc_v9n_nt si cele trei programe-martor mm_tc_d1_l1 (citiri doar din L1), mm_tc_d2_nosts (+ fara conversie si scriere in memoria comuna), mm_tc_d3_noldg (+ fara citiri), cate 5 lansari, la treapta 64 KiB (si 100 KiB cu --mm-tc-100k); fiecare comparat bit cu bit cu mm_tc pe aceiasi operanzi (altfel bucla nu a rulat intreaga si timpul lui nu se foloseste); nou pentru placa: cele trei programe (instructiunile lui mm_tc_v9n_nt cu bucati inerte la rulare, 160 de registre, SHA-256 verificat), nicio scriere in registrele placii; asteptat (Cyber-GPU, scris inainte): E1 toate trei fara eroare, E2 d1 -15...-35 % fata de martor, E3 d2 inca -5...-20 % fata de d1, E4 d3 <= 0,57 ms)\n");
    }
    if mm_tc && mm_tc_64k && mm_tc_diag && proba_d3h {
        text.push_str("\n(proba ritmului cu sume in f16: ceruta de lista (--proba-d3h; C-180 pasul 1, PREDARE Cyber-GPU df25557, nota C-180_d3h_proba): in proba de diagnostic, imediat dupa martorul mm_tc_d3_noldg, la aceleasi trepte (64 KiB si 100 KiB cu --mm-tc-100k), programele mm_tc_d3h (sume f16 pe toata bucla K, 128 de registre) si mm_tc_d3p (sume f16 pe felii de 32 adunate in f32, 160 de registre), lansate exact ca d3 (acelasi bloc, grila, cbuf si QMD), cate 5 lansari, mediana; operanzii repetati mutati in [0, 1] (A = abs(A) / 2, B si bias = abs(x) * 20; mm_tc si martorii pe aceiasi operanzi); verificarea: nu bitii, ci mm_tc_diag::loop_ran pe cele 3 benzi citite inapoi + garda neatinsa (altfel timpul nu se foloseste); nou pentru placa: cele doua programe (instructiunea publica hmma cu suma f16, SHA-256 verificat), nicio scriere in registrele placii, niciun firmware, nimic in pas; asteptat (Cyber-GPU, scris inainte): H1 ambele fara eroare si verificarea trece, H2 d3h <= 0,34 ms (>= x1,6 fata de d3), H3 d3p 0,30...0,42 ms)\n");
    }
    if mm_tc && mm_tc_64k && mm_tc_only_64k {
        text.push_str("\n(insotitorii lui mm_tc doar la treapta 64 KiB: cerut de lista (--mm-tc-doar-64k; C-168 p.3, PREDARE Cyber-GPU P3f 92b0017, nota C-168_P3f_dw-in-fereastra varianta A): fiecare program cerut langa mm_tc ruleaza doar @64k, fara rularea simpla; mm_tc ramane simplu + @64k, ca reper pentru biti; nou pentru placa: nimic (aceleasi programe, aceleasi SHA-256, mai putine rulari); asteptat (Cyber-GPU, scris inainte): W1 0 seturi in afara ferestrei, ultimul dW gata la ~1 270 s, lantul ~1 430 s (os-505: 2 429 s); W2 qkv / dX @64k ca in os-505 in +-3 % (v8r 0,981 / 0,933 ms; v8n 1,015 / 0,948 ms); W3 qkv-513-dw v8r@64k 1,40-1,60 ms; W4 qkv-513-dw v8n@64k 1,35-1,55 ms)\n");
    }
    if mm_tc && mm_tc128 {
        text.push_str("\n(mm_tc128 langa mm_tc: cerut de lista (--mm-tc128); in proba mm_tc, dupa fiecare set, acelasi set cu programul mm_tc128 (aceeasi treaba pe placi de 128 x 128; nou pentru placa: 128 de registre, blocuri de 256, 24 KiB de memorie partajata + o bariera), iesirea comparata octet cu octet cu a lui mm_tc; la qkv-513 tot 5 lansari si timpul median al amandurora; trece = aceiasi biti ca mm_tc pe toate seturile; estimarea Cyber-GPU: x1,3-2 mai rapid pe qkv-513)\n");
    }
    if attn_tile {
        text.push_str("\n(proba atentiei pe placi: ceruta de lista (--atentie-placi); dupa textele lui #513, lantul atentiei de antrenare pe placi: attn_fwd_tile (P si att) -> attn_back_tile0 (randurile lui dS) -> attn_back_tile (dQ, dK, dV); 3 programe noi pentru placa (55 / 50 / 73 de registre, 37 / 32 / 32 KiB de memorie partajata + o bariera, blocuri de 256), pe 5 seturi mici (fiecare program judecat singur pe procesor: inainte in marginea MUFU, cele doua inapoi pe P si dS citite de pe placa, prezise bit cu bit), apoi setul atentie-513-b4 (4 texte x 512 pozitii, 12 capete; ~151 MB in VRAM, intrarile urcate si recitite inainte de orice lansare) de 5 ori fiecare program, pentru timp; trece = toate seturile in margine, garzile neatinse; Cyber-GPU estimeaza ~0,53 / ~0,49 / ~0,42-0,68 ms pe lansare)\n");
    }
    if ram_vram {
        text.push_str("\n(proba RAM <-> VRAM cu motorul de copiere: ceruta de lista (--ram-vram); imediat dupa canalul de lucru un mesaj RM aloca motorul de copiere (AMPERE_DMA_COPY_B) pe canal; dupa textele lui #513, o trimitere: copii RAM -> VRAM si VRAM -> RAM la M/64, M/16, M/4, M (M = 64 MiB: 192 MiB RAM fixata + 128 MiB VRAM), apoi 4 x M/4 in paralel, fiecare de 3 ori, cu timpul placii; B si A verificate octet cu octet; nou pentru placa: doar motorul de copiere (metodele pe subcanalul 4), niciun registru, niciun program; Cyber-GPU prezice sus 11-13 GB/s, jos 11-13,5 GB/s, in paralel +-5 %)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race && train_513_occupancy {
        text.push_str("\n(proba ocuparii, ceruta de lista (--ocupare; C-165, studiul centrului 25 nov 07:00, PREDARE Cyber-GPU 54f5ab8): in locul cursei mari, dupa pasii #513, pe forma qkv, 10 rulari din occupancy::PROBE: mm_train_tile la treapta memoriei comune 8, 16, 32, 64 KiB, mm_tv_64x64k8 la 8, 16, 32 KiB, mm_tv_128x128 la 8, 16, 32 KiB (programe trecute pe placa, SHA-256 verificate, pagina de paza); treapta = campurile MIN = TARGET_SM_CONFIG_SHARED_MEM_SIZE din QMD (scrise deja la fiecare lansare; MAX ca azi); 1 lansare de incalzire + 7 cronometrate pe rulare; C comparat bit cu bit cu prima rulare (lansarea de azi); dupa fiecare rulare puterea din tablou; H1 = mm_train_tile la 64 KiB <= 0,85 din timpul de la 8 KiB, H2 = toate treptele in +-3 %; nicio scriere noua in registre; nu schimba verdictul lui #513)\n");
    } else if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race && train_513_probe64 {
        text.push_str("\n(proba mm_tv_64x64k8, ceruta de lista (--proba-64k8; propunerea 3 Cyber-GPU dupa os-413): in locul cursei mari, dupa pasii #513, doar martorul mm_train_tile si mm_tv_64x64k8 pe forma qkv (1024 x 2304 x 768), 64x64k8 mapata ultima, ca la os-413, dar cu o pagina de paza dupa cod (qmd::program_map_bytes); 1 lansare de incalzire + 7 cronometrate; C comparat bit cu bit cu martorul; termina cu aceiasi biti = blocajul de la os-413 venea din citirea in avans dupa capatul codului; nu termina = cauza e in program (placa si-a revenit singura la os-413); nicio scriere noua in registre; nu schimba verdictul lui #513)\n");
    } else if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_race {
        text.push_str("\n(cursa de noapte a inmultirilor, ceruta de lista (--cursa-mm; C-165, decizia H3): dupa pasii #513, pe fiecare forma a lui mm_train din pas (147 de lansari), cele 5 variante din mm_train_variants::race_list_full() (martorul mm_train_tile, trecut pe placa la os-410, + mm_tv_128x64, mm_tv_64x128, mm_tv_128x128, mm_tv_64x64k8; aceasta din urma intoarsa in cursa dupa os-417, unde a terminat cu pagina de paza, RACE_CLEARED_OS417, P6-199; aceiasi biti in SIMULARE, T217; SHA-256 verificate; fiecare program cu o pagina de paza dupa cod, P6-194), cu A, B din arena si C pe o bucata separata cu paza; 1 lansare de incalzire + 7 cronometrate pe varianta si forma; C comparat bit cu bit cu martorul; niciun registru nou, nicio comanda noua; nu schimba verdictul lui #513; raportul: varianta | forma | us median | TFLOP/s | biti, si cea mai rapida cu aceiasi biti pe forma)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_fused_tile {
        text.push_str("\n(pasul #513 lipit pe placile de 64 x 64, cerut de lista (--lipit-placi): planul facut cu Plan::new_tiles3(...).with_fused_back().with_fused_gelu().with_mm_tile_gelu() — aceeasi arena; cele doua adunari reziduale lipite in LayerNorm-ul inapoi (ln_back_res) si GELU' scris direct de inmultirea proj-dX (fara gelu_tr inapoi): 385 -> 349 de lansari; cele 12 inmultiri proj-dX+gelu pe programul nou mm_train_tile_gelu (34 registre, blocuri 256 pe 64 x 64, 8 KiB partajati, acelasi cbuf ca mm_train_gelu; SHA-256 verificat; inca neprobat pe placa), restul inmultirilor pe mm_train_tile; aceiasi biti ca lipit fara placi (SIMULARE); Cyber-GPU asteapta pierderile = oracolul procesorului in pasii 1-9 si pasul cu ~2-4 ms mai scurt decat --mm-placi nelipit)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 {
        text.push_str("\n(dQ, dK, dV ai atentiei pe circuitele f16 in pasul mixt rapid #513, cerut de lista (--atentie-tc16; C-157, PREDARE Cyber-GPU 3c6fa3b / 250c9b8, notele C-157_P2zm pasul 2 si C-157_P2zp): cele 12 lansari attn_back_tile_3 ale pasului mutate pe attn_back_tile_tc16 (train_step::attn_tc_list, pack_mixed_fast_attn; cu --lot-prin-ram pack_mixed_fast_via_ram_attn), SHA-256 verificat, pagina de paza; programul a rulat pe placa in os-457 (--atentie-tc: 5 / 5 = modelul); Cyber-GPU prezice ~2,2-4,0 ms mai putin pe pas la lotul 2 (DEDUS); verdictul ramane oracolul pasului mixt cu tolerantele lui (1e-3 / 2e-3), dar nu se asteapta aceleasi numere bit cu bit: oracolul are atentia in F32)");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_mm_v5 {
        if train_513_mm_v6 {
            text.push_str("\n(inmultirile aliniate ale pasului mixt rapid #513 intai pe mm_tc_v6, cerut de lista (--pas-v6; C-157, PREDARE Cyber-GPU 1cb1846, nota C-157_P2zzh punctul 3): pack_mixed_fast_attn6 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn6), mm_tc_v5 incarcat langa el, SHA-256 verificate; nou pentru placa: programul mm_tc_v6 (proba os-NNN --mm-tc-v6), acum si in pas; de pornit DOAR dupa ce proba mm_tc_v6 a dat aceiasi biti ca mm_tc; Cyber-GPU asteapta alegerile mm_tc_v6 147 / mm_tc_v5 0, oracolul mixt ACELEASI NUMERE, placa x0,885-0,979 fata de pasul cu v5 la lot 2, x0,867-0,976 la lot 6; DEDUS)");
        }
        if train_513_mm_v8_long_k {
            text.push_str("\n(garda sumei lungi in pasul mixt rapid #513, ceruta de lista (--pas-v8-garda; C-168 p.3, PREDARE Cyber-GPU 9805b5c, nota C-168_P3e): pack_mixed_fast_attn8k cu mm_tc_v8::LONG_K_OS503 (k >= 8 192 inapoi pe mm_tc_v7; la #513 doar dX-ul capului); nou pentru placa: nimic (aceleasi programe, alta alegere pentru o lansare); Cyber-GPU asteapta (scris inainte, DEDUS) la lot 6 alegerile mm_tc_v8n 134 / mm_tc_v7 13, aceleasi numere ca os-503, pasul 132,0-135,8 ms = 22 630-23 280 simboluri/s (os-503: 140,7); peste 136 ms: si v7 e lent pe forma asta in pas)");
        }
        if train_513_fused_gelu_fwd {
            text.push_str("\n(GELU inainte lipit in coada lui fc in pasul mixt rapid #513, cerut de lista (--pas-gelu-inainte-lipit; C-168 p.5 P5c, PREDARE Cyber-GPU 835e36b, nota C-168_P5c): Plan::with_fused_gelu_fwd peste --pas-gelu-lipit, fc scrie si act = GELU(u) pe varianta geluf a programului pe care l-ar alege oricum (pack_mixed_fast_attn12, cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn12), SHA-256 verificate; nou pentru placa: trei programe (mm_tc_v7_geluf, mm_tc_v8_geluf, mm_tc_v8n_geluf), doar pe produse aliniate, nicio scriere in registre; Cyber-GPU asteapta (scris inainte): L5 12 lansari mai putin pe pas (455 -> 443), gelu_tr 12 -> 0, lot 6 12 x mm_tc_v8n_geluf, lot 2 12 x mm_tc_v8_geluf, restul alegerilor neschimbat; L7 oracolul lot 2 ACELEASI NUMERE; L6 castig 0,6-1,1 ms pe pas la lot 6 (DEDUS; sub 0,4 ms = RATAT))");
        }
        if train_513_q8 {
            text.push_str("\n(pasul intreg pe 8 biti, cerut de lista (--pas-q8; C-169 S4d, PREDARE Cyber-GPU 7a61c9e, nota C-169_S4d_pas-q8): q8_train::plan + finish rescriu pe loc zona P3p, in locul lui v10: cele 4 Linear x 3 produse ale fiecarui strat (144 la #513) pe mm_s8_v9n_nt_rs si cozile lui (_res / _geluf / _gelu), copiile int8 ale greutatilor refacute la inceputul pasului (144 lansari q8_rows / q8_colmax / q8_cols_t), rotunjirile fiecarui produs chiar inaintea lui (264), cele 24 ln_fwd dinaintea lui qkv / fc pe ln_fwd_q8; zona pe 8 biti in VRAM (~181 MiB la lot 6, ~169 MiB la lot 2); aceleasi 8 programe ca os-542 / os-543, nou e doar lipirea lor in pas; verdictul la lot 2 pe datele reale = oracolul Q3 al lui Kronos (S144), nu S141; Cyber-GPU (scris inainte): Q1 pasul 1 la <= 2e-4 de Q3, Q2 pasii 2-10 la <= 2e-3, Q3 de cel putin 10 ori mai aproape de Q3 decat de S141, Q4 norma la <= 1 %, Q5 820 + copiile lotului lansari pe pas, Q6 lot 6 96-103 ms pe pas, Q7 net -5...-12 ms fata de --pas-v10)");
        }
        if train_513_q8_v10 {
            text.push_str("\n(capul legat pe mm_tc_v10_nt peste pasul pe 8 biti, cerut de lista (--pas-q8-v10; C-169 S4e, PREDARE Cyber-GPU 2ffe510, nota C-169_S4e_pas-q8-v10): q8_train::plan_v10_head; intai v10_step::finish (inainte:logit pe mm_tc_v10_nt, lnf pe ln_fwd_h16, o f16_copy a tabelului simbolurilor dupa copiile lotului), apoi q8_train::finish pe lista lui; +~28,5 MiB la lot 6; nimic nou ca program; Cyber-GPU (scris inainte): W1 aceiasi biti ca --pas-q8, W2 net -0,1...-0,4 ms pe pas, W3 capul 2,2-2,6 ms)");
        }
        if train_513_q8_cap {
            text.push_str("\n(capul f16 al caii f16 si peste pasul pe 8 biti, cerut de lista (--pas-q8-cap; C-169 F4q, PREDARE Cyber-GPU f4a9de2, nota C-169_F4q_pas-q8-cap-f16): dupa v10_step::finish, v10_head (cap-dW pe mm_tc_v10_tn, cap-dX pe mm_tc_v10n_nn_t2) + v10_xent16 + v10_xent_o16, apoi q8_train::finish pe lista rezultata; +96 MiB la lot 6; aceleasi pierderi ca martorul, net -2,3...-3,0 ms pe pas prezis)");
        }
        if train_513_q8_no_v10 {
            text.push_str("\n(martorul vechi al pasului pe 8 biti fara capul pe v10, cerut de lista (--pas-q8-fara-v10; P6-316): ca --pas-q8 pana la os-557; fara el, --pas-q8 primeste implicit --pas-q8-v10 (nota Cyber-GPU C-157_OS554, commit cafb234))");
        }
        if train_513_q8 && train_513_q8_v10 {
            text.push_str("\n(implicit de la P6-316: --pas-q8 vine cu --pas-q8-v10 daca lista nu cere --pas-q8-fara-v10 sau --pas-q8-v1; PREDARE Cyber-GPU cafb234)");
        }
        if train_513_q8_no_cap {
            text.push_str("\n(martorul pasului pe 8 biti fara capul f16, cerut de lista (--pas-q8-fara-cap; P6-319): ca --pas-q8 pana la os-561; fara el, --pas-q8 [--pas-q8-v2 | --pas-q8-v3] primeste implicit --pas-q8-cap (nota Cyber-GPU C-157_OS558_q8-cap, commit 6d10368))");
        } else if train_513_q8_cap && !train_513_q8_v1 {
            text.push_str("\n(implicit de la P6-319: --pas-q8 vine cu --pas-q8-cap daca lista nu cere --pas-q8-fara-cap, --pas-q8-fara-v10 sau --pas-q8-v1; PREDARE Cyber-GPU 6d10368)");
        }
        if train_513_q8_v1 {
            text.push_str("\n(martorul vechi al pasului pe 8 biti, cerut de lista (--pas-q8-v1; P6-313): q8_cols_t ramane pe programul v1, ca --pas-q8 pana la os-554; fara el, --pas-q8 primeste implicit --pas-q8-v3 (de la P6-320; nota Cyber-GPU C-157_OS561_q8-v3))");
        }
        if train_513_q8 && train_513_q8_v3 {
            text.push_str("\n(implicit de la P6-320: --pas-q8 vine cu --pas-q8-v3 daca lista nu cere --pas-q8-v1 sau martorul --pas-q8-v2; os-561: -3,39 ms, aceleasi numere; PREDARE Cyber-GPU c65a349, nota C-157_OS561_q8-v3)");
        }
        if train_513_attn_f1 {
            text.push_str("\n(atentia inainte pe attn_fwd_tc_f1 in locul lui attn_fwd_tc, cerut de lista (--pas-atentie-f1; C-173 p.3 treapta F1, PREDARE Cyber-GPU cc77361, nota C-173_F1_attn-fwd-f1): S pastrat din trecerea 1 in bufferul P, un produs mai putin pe placa de chei; aceleasi argumente / bloc / grila / memorie comuna, 104 <= 120 registre, deci QMD-ul de azi; aceiasi biti in SIMULARE; astept aceleasi 10 pierderi si norme ca martorul, attn_fwd_tc 3,135 -> 2,1-2,8 ms in profil, pasul placii -0,3...-1,0 ms; nou pentru placa: attn_fwd_tc_f1 (17 744 B, SHA-256 7d7122f4...ae557876) si attn_fwd_tc_f1_pm (19 904 B, 64748c2a...d290ffc), nerulate)");
        }
        if train_513_attn_h16 {
            text.push_str("\n(dS al atentiei scris direct in f16 pe attn_back_tile0_tc_h16 si dQ / dK / dV pe attn_back_tile_tc16_h16, cerut de lista (--pas-atentie-h16; C-173 p.3 treapta D1, PREDARE Cyber-GPU ff742c6, nota C-173_D1_attn-ds-f16): amandoua deodata, doar cu T multiplu de 64; aceeasi rotunjire, aceiasi biti in SIMULARE; -21 MB scrisi si -42,5 MB cititi pe strat la lot 6; astept aceleasi 10 pierderi si norme ca martorul, dS + dQKV 11,28 -> 10,2-11,0 ms in profil, pasul placii -0,3...-1,1 ms; nou pentru placa: attn_back_tile0_tc_h16 (67af1636...ad440), attn_back_tile_tc16_h16 (958ed4fe...4438), attn_back_tile_tc16_h16_pm (e316d19a...a912), nerulate)");
        }
        if train_513_attn_fa {
            text.push_str("\n(atentia pasului pe FlashAttention F7, cerut de lista (--pas-atentie-fa; C-173 F treapta F-e, PREDARE Cyber-GPU 7501050, nota C-173_Fe_pas-atentie-fa): P nu mai e pastrat (doar lse, un numar pe rand), refacut la intoarcere; attn_fwd_fa in locul lui attn_fwd_tc, attn_dsum (D = suma dO*O) nou chiar inaintea lui attn_back_kv_fa (in locul lui dS), attn_back_tile_tc16_h16_dq in locul lui dQKV; Plan::with_flash + step_mixed_flash, rescrierea finish_flash ULTIMA (dupa cele pe 8 biti) + splice_dsum; arena lot 6 4 689 -> 3 827 MiB, +12 lansari pe pas; in profil timpul lui attn_dsum e adunat la kv-ul de dupa el, iar numele raman cele vechi (attn_fwd_tc = fa, attn_back_tile0_tc_v4 = dsum + kv, attn_back_tile_tc16_v4 = dQ); astept pierderile in toleranta oracolului fata de martor, atentia 14,42 -> 7,7-12,2 ms, pasul lot 6 63,5-68,0 ms, lot 12 116-125 ms (+12,6...+21,4 % simb/s); nou pentru placa: attn_fwd_fa (14 720 B, 128 registre, 5dffa543...2769616c), attn_dsum (5 776 B, 48, 7ce94da4...126883b5), attn_back_kv_fa (17 856 B, 255, 88de7a4c...5d1ff2cf), attn_back_tile_tc16_h16_dq (17 344 B, 64, 5351d850...0b5ca44c), nerulate; nimic in registre sau firmware)");
        }
        if train_513_attn_v6 {
            text.push_str("\n(dS al atentiei pe attn_back_tile0_tc_v6 in locul lui v4, cerut de lista (--pas-atentie-v6; C-173 (2) treapta A2, PREDARE Cyber-GPU 61ffcc8, nota C-173_A2_attn0-v6): v5 fara dP in memorie (trecerea 2 recalculeaza placa dP cu codul trecerii 1 si scrie dS o data; ~1,02 GB mai putin pe pas la lot 6), aceleasi argumente / bloc / grila / memorie comuna / 56 registre, deci QMD-ul lui v4; proba atentie-513 ramane pe v4; aceleasi numere in SIMULARE (dS = v5 bit cu bit); nou pentru placa: attn_back_tile0_tc_v6 19 904 B (SHA-256 57f30783...44a1a919), 24 citiri / 4 scrieri de 128 de biti; Cyber-GPU (scris inainte): aceleasi 10 pierderi si norme ca martorul, programul dS -0,3...-1,3 ms pe pas fata de v5; regula: >= 0,3 ms implicit, 0,1-0,3 optiune, sub 0,1 renuntat)");
        }
        if train_513_attn_v5 {
            text.push_str("\n(dS al atentiei pe attn_back_tile0_tc_v5 in locul lui v4, cerut de lista (--pas-atentie-v5; C-173 (2) treapta A1, PREDARE Cyber-GPU c2755d5, nota C-173_A1_attn0-v5): aceeasi sursa fara bucla care scrie zerouri in placile din dreapta diagonalei (~33 MB pe strat la lot 6, necitite de nimeni), aceleasi argumente / bloc / grila / memorie comuna / 56 registre, deci QMD-ul lui v4; proba atentie-513 ramane pe v4; aceleasi numere in SIMULARE; nou pentru placa: attn_back_tile0_tc_v5 18 816 B (SHA-256 3dd861fd...20a7908b), 12 scrieri de 128 de biti in loc de 16; Cyber-GPU asteapta aceleasi 10 pierderi si norme, programul dS 6,39 -> 5,5-6,1 ms, pasul -0,3...-0,9 ms; in profil numele ramane attn_back_tile0_tc_v4)");
        }
        if train_513_q8_csw {
            text.push_str("\n(sumele bias ale perechilor dX / dW facute de q8_wmax al perechii, cerut de lista (--pas-q8-csw; C-169 §65, PREDARE Cyber-GPU 1421e46, nota C-169_S65_q8-csw): q8_train::finish_csw, q8_wmax / q8_wscale ale celor 48 de perechi pe q8_wmax_cs / q8_wscale_h (placi de H = 56 randuri la lot 6), cele 48 de colsum_part bias ies din pas (494 -> 446 lansari cu capul), aceiasi biti in SIMULARE; nou pentru placa: q8_wmax_cs (5 104 B, SHA-256 82689bfd...a59cc5) si q8_wscale_h (3 264 B, a773cb5e...b78306), ~1,2 MB VRAM; Cyber-GPU (scris inainte): aceleasi 10 pierderi si norme, colsum_part 3,42 -> 1,0-1,2 ms, pasul -1,4...-2,3 ms)");
        }
        if train_513_q8_accum2 {
            text.push_str("\n(adunarea loturilor N = 2 pe pasul pe 8 biti, cerut de lista (--pas-q8-adunare-2; C-170 G3 b pasii 2c + 2d, PREDARE Cyber-GPU 2fbd9e4, nota C-170_G3_adunarea-cu-capul-v10): fiecare pas = doua micro-loturi pe acelasi lot (martorul = acelasi rand fara optiune): lantul A pe g = acc pana la optimizator, lantul G pe g pana la optimizator, g = acc + g (vadd), apoi optimizatorul pe S x 2; o singura trimitere pe pas; astept aceleasi pierderi ca martorul, norma bruta res[0] exact 2 x (raportul o arata impartita la 2); nou pe placa: zona acc (392 MB la #513) + a doua copie a zonelor lantului, niciun program nou)");
        }
        if train_513_q8_rw {
            text.push_str("\n(LayerNorm-ul pe 8 biti si rotunjirile pe randuri cu un warp pe rand, cerut de lista (--pas-q8-rw; C-169 §75, PREDARE Cyber-GPU d1c50c6, nota C-169_S75_q8-rw): q8_train::finish_rows_w ultima rescriere, ln_fwd_q8 -> ln_fwd_q8_w si q8_rows -> q8_rows_w (blocuri de 32 de fire, randul citit o data in registre, fara bariera si fara memorie comuna; grila, cbuf-ul si lista neschimbate, 24 + 24 la #513), aceiasi biti in SIMULARE; nou pe placa: doua programe cu blocuri de 32 de fire)");
        }
        if train_513_q8_pmax {
            text.push_str("\n(maximele perechilor dX / dW facute de producatorii lor, cerut de lista (--pas-q8-pmax; C-169 §77 / §80, PREDARE Cyber-GPU a0abc4a, nota C-169_S77_q8-pmax): q8_train::finish_pmax dupa -cst / -pp, cei 24 de producatori ai lui dY / X pe mm_s8_v9n_nt_rs_gelu_pm / _geluf_pm (scriu si maximele partiale), perechile pe un tabel nou (q8_wmax cu mai putine blocuri, q8_wscale -> q8_wscale_g), lista QMD neschimbata, aceiasi biti in SIMULARE; nou pentru placa: 3 programe (SHA-256 86473cbe...60f8, 002f6d06...15d8, b51d10ff...20af) + 15,34 MB VRAM; Cyber-GPU (scris inainte): q8_wmax pe perechi 3 621 -> 1 700-1 900 us, producatorii +50...+250 us, pasul -1,3...-1,7 ms, aceleasi 10 pierderi)");
            text.push_str("\n(implicit de la P6-353: --pas-q8-wqa vine cu --pas-q8-pmax daca lista nu cere --pas-q8-fara-pmax, --pas-q8-pmax2, --pas-q8-wsf, --pas-q8-csw sau --pas-q8-pf; os-595: -1,36 ms, aceleasi 10 pierderi; PREDARE Cyber-GPU 4cf8145)");
        }
        if train_513_q8_pmax2 {
            text.push_str("\n(maximele perechilor dX / dW facute de producatorii lor si de atentie, cerut de lista (--pas-q8-pmax2; C-169 §81 / §83, PREDARE Cyber-GPU ae0ea92, nota C-169_S81_q8-pmax2): q8_train::finish_pmax_attn in locul lui finish_pmax, ca --pas-q8-pmax plus cele 24 de lansari de atentie care scriu X al lui out / dY al lui qkv pe attn_fwd_tc_pm / attn_back_tile_tc16_v4_pm (scriu si maximele partiale), lista QMD neschimbata, aceiasi biti ca -pmax in SIMULARE; nou pentru placa: 2 programe de atentie (SHA-256 8794e57b...d3fe, 7985df42...68a5) + ~14 MB VRAM fata de -pmax (29,49 MB); martorul = --pas-q8-pmax; Cyber-GPU (scris inainte): q8_wmax pe perechi ~1 700-1 900 -> ~800-1 000 us, atentia +70...+210 us, pasul -0,6...-0,85 ms fata de -pmax, aceleasi 10 pierderi)");
        }
        if train_513_q8_wsu {
            text.push_str("\n(scarile copiilor int8 pe q8_wscale_u, cerut de lista (--pas-q8-wsu; C-169 §72 (U), PREDARE Cyber-GPU 84380c2, nota C-169_S72_q8-wsu): q8_train::finish_wsu ultima rescriere, fiecare lansare q8_wscale trece pe q8_wscale_u (8 citiri in zbor, aceleasi scari; in QMD doar adresa si registrele), lista QMD neschimbata, aceiasi biti in SIMULARE; nou pentru placa: q8_wscale_u (SHA-256 d9cb7556...b15037, 32 registre); Cyber-GPU (scris inainte): aceleasi 10 pierderi, o lansare de perechi 19,2 -> 9,5-12,5 us, pasul -0,3...-0,5 ms)");
        }
        if train_513_q8_wsf {
            text.push_str("\n(scarile copiilor int8 facute de q8_wmax_sc, cerut de lista (--pas-q8-wsf; C-169 §72 (F), PREDARE Cyber-GPU 74edfa0, nota C-169_S72_q8-wsf): q8_train::finish_wsf ultima rescriere, fiecare q8_wmax + q8_wscale al aceluiasi tabel intr-o singura lansare q8_wmax_sc (ultimul bloc al fiecarei fasii face scarile; contoarele intr-o zona de ~9 KiB scrisa la fiecare facere a planului), aceiasi biti in SIMULARE; nou pentru placa: q8_wmax_sc (SHA-256 6827623c...03db5db, 32 registre, 4 096 B comuna; operatii atomice si membar.gpu); Cyber-GPU (scris inainte): aceleasi 10 pierderi, 591 -> 542 lansari, pasul -0,55...-0,80 ms)");
        }
        if train_513_q8_pp {
            text.push_str("\n(inmultirile pe 8 biti pe programul persistent mm_s8_v9n_nt_rs_pp, cerut de lista (--pas-q8-pp; C-169 §70, PREDARE Cyber-GPU f6c6318, nota C-169_S70_mm-s8-pp): q8_train::finish_pp ultima rescriere, produsele inca pe mm_s8_v9n_nt_rs (96 la #513) trec pe _pp (cel mult 144 de blocuri, fiecare lucreaza placile b, b + 144, ...; in QMD doar adresa, registrele si grila, in cbuf doua cuvinte), lista QMD neschimbata, aceiasi biti in SIMULARE; nou pentru placa: mm_s8_v9n_nt_rs_pp (100 080 B, SHA-256 9210c22a...9151e0, 160 registre); Cyber-GPU (scris inainte): aceleasi 10 pierderi si norme, pasul -0,4...-1,0 ms)");
        }
        if train_513_q8_lns {
            text.push_str("\n(sumele LayerNorm facute de ln_back_res insusi, cerut de lista (--pas-q8-lns; C-169 §67, PREDARE Cyber-GPU 0ff732d, nota C-169_S67_q8-lns): q8_train::finish_lns, cele 24 de ln_back_res pe ln_back_res_cs, cele 24 de colsum_part LayerNorm ies din pas (446 -> 422 lansari cu capul peste -csw, 494 -> 470 fara), aceiasi biti in SIMULARE; nou pentru placa: ln_back_res_cs (5 520 B, SHA-256 3d3459dd...2b88a314, 53 registre), fara VRAM nou; Cyber-GPU (scris inainte): aceleasi 10 pierderi si norme, ln_back_res_cs 75-100 us pe lansare, pasul -0,5...-1,1 ms)");
        }
        if train_513_q8_cst {
            text.push_str("\n(a doua trecere a sumelor pe coloane intr-o singura lansare colsum_tab, cerut de lista (--pas-q8-cst; C-173 (1a) pasul 2, PREDARE Cyber-GPU c1aac27, nota C-173_1a2_q8-cst): q8_train::finish_cst, 98 lansari colsum -> 1 colsum_tab chiar inaintea primului gnorm (687 -> 590 lansari, cu --pas-q8-wqa 591 -> 494), aceiasi biti in SIMULARE; nou pentru placa: programul colsum_tab (1 520 B, SHA-256 ae2e021d...81f7c1c0, 24 registre), ~27 MB VRAM, un tabel de 3 KiB scris o data; nicio scriere in registre)");
        }
        if train_513_q8_no_pmax {
            text.push_str("\n(martorul fara --pas-q8-pmax, cerut de lista (--pas-q8-fara-pmax; P6-353): maximele perechilor dX / dW ca inainte de os-595 (q8_wmax / q8_wscale pe perechi, producatorii pe programele fara _pm); implicit de la P6-353 --pas-q8-wqa vine cu --pas-q8-pmax, os-595: -1,36 ms, aceleasi 10 pierderi)");
        }
        if train_513_q8_no_cst {
            text.push_str("\n(martorul fara --pas-q8-cst, cerut de lista (--pas-q8-fara-cst; P6-344): a doua trecere a sumelor pe coloane ca inainte de os-588 (98 de lansari colsum); implicit de la P6-344 --pas-q8-wqa vine cu --pas-q8-cst, os-588: -1,39 ms, aceleasi numere)");
        }
        if train_513_q8_no_wqa {
            text.push_str("\n(martorul fara --pas-q8-wqa, cerut de lista (--pas-q8-fara-wqa; P6-341): perechile dX / dW rotunjite ca inainte de os-579; implicit de la P6-341 --pas-q8-wq vine cu --pas-q8-wqa, os-579: -2,62 ms, aceleasi numere)");
        }
        if train_513_q8_no_wq {
            text.push_str("\n(martorul fara --pas-q8-wq, cerut de lista (--pas-q8-fara-wq; P6-335): copiile greutatilor ca inainte de os-571; implicit de la P6-335 --pas-q8 vine cu --pas-q8-wq, os-571: -2,06 ms, aceleasi numere)");
        }
        if train_513_attn_no_v5 {
            text.push_str("\n(martorul cu dS pe attn_back_tile0_tc_v4, cerut de lista (--pas-atentie-fara-v5; P6-335): implicit de la P6-335 --pas-q8 / --pas-v10 cu --atentie-ds vin cu --pas-atentie-v5, os-576: -0,31 ms, aceleasi numere)");
        }
        if train_513_q8_wqa {
            text.push_str("\n(dY si X ale fiecarei perechi dX / dW rotunjite pe aceleasi trei programe ca la --pas-q8-wq, cerut de lista (--pas-q8-wqa; C-173 (1a) pasul 1, PREDARE Cyber-GPU 85f11f3, nota C-173_1a_q8-wqa): q8_train::finish_wq_dyx, un tabel de 2 intrari pe pereche, 7 -> 5 lansari pe pereche (48 de perechi la #513, 687 -> 591 lansari), aceiasi biti in SIMULARE; nou pentru placa: niciun program nou, 48 de tabele de 128 B + ~20 MB in VRAM; Cyber-GPU (scris inainte): aceleasi pierderi ca martorul -wq, pasul -1,0...-3,5 ms)");
        }
        if train_513_q8_wq {
            text.push_str("\n(copiile int8 ale tuturor greutatilor in 3 lansari in pasul pe 8 biti, cerut de lista (--pas-q8-wq; C-173 1b, PREDARE Cyber-GPU c8a8915, nota C-173_1b_q8-wq): q8_train::finish_wq, q8_wmax + q8_wscale + q8_wq peste un tabel de 3 KiB in locul celor 144 de lansari q8_rows / q8_colmax / q8_cols_t, aceiasi biti in SIMULARE; nou pentru placa: q8_wmax 12 480 B (SHA-256 4a14f38e...182e), q8_wscale 2 960 B (fc120442...01dc), q8_wq 9 616 B (3ae57565...480c), nerulate, + ~8 MB maxime partiale in VRAM; Cyber-GPU (scris inainte): aceleasi pierderi ca martorul, q8:copie-greutati 3,58 -> 2,0-2,8 ms, pasul -0,7...-1,6 ms)");
        }
        if train_513_q8_pf {
            text.push_str("\n(inmultirile pasului pe 8 biti pe geamanii _pf, cerut de lista (--pas-q8-pf; C-169 S7, PREDARE Cyber-GPU 34e9463, nota C-169_S7_mm-s8-pf): mm_s8_v9n_nt_rs, _res, _geluf, _gelu cu capatul (bias / res / u) citit cu o bucata inainte, aceleasi campuri QMD, aceiasi biti in SIMULARE; nou pentru placa: cele 4 programe _pf (18 992 / 19 280 / 39 760 / 37 152 B, 128 registre); Cyber-GPU (scris inainte): aceleasi pierderi ca martorul, pasul -1,0...-3,0 ms)");
        }
        if train_513_q8_dy {
            text.push_str("\n(dY citit o singura data in pasul pe 8 biti, cerut de lista (--pas-q8-dy; C-169 S6, PREDARE Cyber-GPU 502ee0d, nota C-169_S6_q8-dy-cm): q8_train::finish_dy_cm, jobul dX face q8_rows_cm(dY) (randurile + maximele coloanelor), iar in jobul dW dispare q8_colmax(dY): -48 de lansari pe pas la #513, aceiasi biti in SIMULARE; cu --pas-q8-rcm si copiile greutatilor raman pe q8_rows_cm; nou pentru placa: nimic ca program (q8_rows_cm din S5-B, folosit si pe dY); Cyber-GPU (scris inainte): aceleasi pierderi ca martorul, pasul -0,8...-2,3 ms)");
        }
        if train_513_q8_rcm {
            text.push_str("\n(copiile greutatilor pe q8_rows_cm in pasul pe 8 biti, cerut de lista (--pas-q8-rcm; C-169 S5-B, PREDARE Cyber-GPU c65a349, nota C-169_S5B_q8-rows-cm): q8_train::finish_rows_cm, q8_rows + q8_colmax intr-o trecere, 96 de lansari in loc de 144 (-48 pe pas), aceiasi biti in SIMULARE; nou pentru placa: programul q8_rows_cm (9 440 B, SHA-256 881073c6...a144, atomicMax in memoria comuna, nerulat pe placa); Cyber-GPU (scris inainte): S5 aceleasi pierderi ca martorul, S4 q8:copie-greutati 3,57 -> ~2,1-2,7 ms, pasul -0,8...-1,5 ms)");
        }
        if train_513_q8_v3 {
            text.push_str("\n(q8_cols_t pe q8_cols_t_v3 in pasul pe 8 biti in locul lui v2, cerut de lista (--pas-q8-v3; C-169 S2c, PREDARE Cyber-GPU cc7cbd5, nota C-169_S2c_q8-cols-t-v3): q8_train::finish_cols_t_v3, aceeasi lista de lansari si aceiasi biti ca v2, maximul coloanei luat pe toate cele 256 de fire; nou pentru placa: programul q8_cols_t_v3 (SHA-256 18b73bac...f829, nerulat pe placa); Cyber-GPU (scris inainte): Y7 aceleasi pierderi ca martorul -v2, Y5 q8_cols_t 6,8-8,6 ms in profil (v2 9,86), Y6 pasul -1,0...-3,0 ms fata de martor)");
        }
        if train_513_q8_v2 {
            text.push_str("\n(q8_cols_t pe q8_cols_t_v2 in pasul pe 8 biti, cerut de lista (--pas-q8-v2; C-169 S2b, aceeasi nota, punctul 5): q8_train::finish_cols_t_v2, aceeasi lista de lansari si aceiasi biti, copia transpusa scrisa pe randurile ei (4 608 B memorie comuna); nou pentru placa: programul q8_cols_t_v2 (SHA-256 533fd020...); Cyber-GPU (scris inainte): aceleasi pierderi ca --pas-q8, pasul -4...-7 ms fata de --pas-q8)");
        }
        if train_513_v10_no_opt2 {
            text.push_str("\n(martorul fara opt_step_h16_v2, cerut de lista (--pas-v10-fara-opt2; P6-322): opt:pas pe opt_step ca inainte, cele 13 f16_copy ale greutatilor in fiecare pas; fara el, --pas-v10 primeste implicit si --pas-v10-opt2)");
        }
        if train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 && train_513_v10_xr && train_513_v10_opt2 {
            text.push_str("\n(implicit de la P6-322: --pas-v10 vine si cu --pas-v10-opt2 (opt:pas pe opt_step_h16_v2) daca lista nu alege altfel; martorul: --pas-v10 --pas-v10-fara-opt2; PREDARE Cyber-GPU ace3000, nota C-157_OS561_opt2: os-561 -0,30 ms in profil, aceleasi numere; Cyber-GPU (scris inainte): --pas-v10 singur 104,5-105,0 ms, aceleasi pierderi, 419 lansari)");
        }
        if train_513_v10_opt2 {
            text.push_str("\n(opt:pas pe opt_step_h16_v2 peste --pas-v10, cerut de lista (--pas-v10-opt2; C-168 v10 F3e, PREDARE Cyber-GPU 4f764a4, nota C-168_V10_F3e_opt-h16-v2): ca --pas-v10-opt (v10_opt::plan + finish_v2 ultimul pe zona pasului, cele 13 f16_copy ale greutatilor trimise o data, inaintea pasului 1; 412 lansari pe pas, cu capul 413), dar firele unui warp citesc tabelul o data (o citire, un vot, 4 schimburi intre fire, fara bucla; 19 registre); aceiasi biti, in zona se schimba un octet (adresa programului in QMD-ul opt:pas); nou pentru placa: programul opt_step_h16_v2 (SHA-256 b34af779...f7b8e4, nerulat pe placa); Cyber-GPU (scris inainte): aceleasi pierderi si norme ca martorul --pas-v10, opt_step_h16_v2 <= ~5 000 us (opt_step_h16 5 283), pasul net -0,25...-0,35 ms)");
        }
        if train_513_v10_opt {
            text.push_str("\n(opt:pas pe opt_step_h16 peste --pas-v10, cerut de lista (--pas-v10-opt; C-168 v10 F3d, PREDARE Cyber-GPU 52f81ea, nota C-168_V10_F3d_opt-h16): v10_opt::plan + finish ultimul pe zona pasului; opt:pas scrie si copiile f16 ale greutatilor, cele 13 f16_copy ale greutatilor se trimit o singura data, inaintea pasului 1; lansari pe pas 425 -> 412 (cu capul 426 -> 413), 13 QMD-uri mai putin in bufferul de comenzi; Cyber-GPU (scris inainte): aceleasi pierderi si norme ca martorul, net -0,2...-0,35 ms pe pas; opt_step_h16 inca nerulat pe placa)");
        }
        if train_513_v10_xr3 {
            text.push_str("\n(eroarea pe xent_r3 peste --pas-v10-cap-o16, cerut de lista (--pas-v10-cap-r3, in locul lui --pas-v10-cap-r; C-168 v10 F4h, PREDARE Cyber-GPU 7f03562, nota C-168_V10_F4h_xent-r3): v10_xent_r3::finish dupa v10_xent_o16::finish; la randuri de exact 16 384 logit-uri xent_r3 nu mai pune masti pe fiecare element (79 registre in loc de 199, 3 blocuri pe SM), altfel bucla lui xent_o16; aceeasi aritmetica in aceeasi ordine, aceiasi biti ca xent_r; in zona se schimba 2 octeti fata de -r, aceleasi liste si lansari; nou pentru placa: programul xent_r3, nerulat)");
        }
        if train_513_v10_xr {
            text.push_str("\n(eroarea pe xent_r peste --pas-v10-cap-o16, cerut de lista (--pas-v10-cap-r; C-168 v10 F4f, PREDARE Cyber-GPU d53c018, nota C-168_V10_F4f_xent-r): v10_xent_r::finish dupa v10_xent_o16::finish; eroarea citeste fiecare rand de 16 384 logit-uri o singura data (tinut in registre, 199 registre = un bloc pe SM) in loc de trei, aceeasi aritmetica in aceeasi ordine; in zona se schimba 2 octeti (programul si registrele QMD-ului eroarea), lista si numarul de lansari neschimbate; nou pentru placa: programul xent_r (SHA-256 24365753...); Cyber-GPU (scris inainte): aceleasi pierderi si norme ca martorul --pas-v10-cap-o16 (R6), eroarea 0,50-0,80 ms (azi 1,25), net -0,45...-0,75 ms pe pas (R5); sub 0,25 ms castig -> ramane optiune)");
        }
        if train_513_v10_o16 {
            text.push_str("\n(eroarea pe xent_o16 peste --pas-v10-cap-x16, cerut de lista (--pas-v10-cap-o16; C-168 v10 F4e, PREDARE Cyber-GPU 91ae844, nota C-168_V10_F4e_xent-o16): v10_xent_o16::finish dupa v10_xent16::finish; eroarea scrie doar copia f16 a lui dY, dY f32 (192 MiB la lot 6) nu mai e scris (ramane alocat); lista si numarul de lansari neschimbate; nou pentru placa: programul xent_o16 (SHA-256 200457e0...); Cyber-GPU (scris inainte): aceleasi pierderi si norme ca martorul --pas-v10-cap-x16, net -0,3...-0,5 ms pe pas)");
        }
        if train_513_v10_x16 {
            text.push_str("\n(eroarea pe xent_h16 peste --pas-v10-cap, cerut de lista (--pas-v10-cap-x16; C-168 v10 F4d, PREDARE Cyber-GPU 52f81ea, nota C-168_V10_F4d_xent-h16): v10_xent16::finish dupa v10_head::finish; eroarea scrie ea copia f16 a lui dY, copia f16_copy a capului iese din pas (426 -> 425); Cyber-GPU (scris inainte): aceleasi pierderi si norme ca martorul --pas-v10-cap, net -0,3...-0,5 ms pe pas; xent_h16 inca nerulat pe placa)");
        }
        if train_513_v10_cap || train_513_v10_cap_dw {
            text.push_str(if train_513_v10_cap_dw {
                "\n(dW-ul capului legat pe mm_tc_v10_tn peste --pas-v10, cerut de lista (--pas-v10-cap-dw; C-168 v10 F4c-a, PREDARE Cyber-GPU 4f6aba9, nota C-168_V10_F4c_cap): v10_head::plan + finish dupa v10_step::finish; inapoi:cap-dW mm_tc_v9_tn -> mm_tc_v10_tn (A = copia f16 a lui dlogits, B = yh al lui ln-final), cap-dX ramane pe mm_tc_v7; o lansare noua f16_copy pe dlogits imediat dupa eroarea (xent), 32 / 96 MiB la lot 2 / 6; nou pentru placa: mm_tc_v10_tn in pas; Cyber-GPU (scris inainte): aceleasi pierderi si norme ca --pas-v10, net -1,5...+0,5 ms pe pas (incredere 25 %))"
            } else {
                "\n(dW si dX ale capului legat pe f16 peste --pas-v10, cerut de lista (--pas-v10-cap; C-168 v10 F4c-a, PREDARE Cyber-GPU 4f6aba9, nota C-168_V10_F4c_cap): v10_head::plan + finish dupa v10_step::finish; inapoi:cap-dW mm_tc_v9_tn -> mm_tc_v10_tn, inapoi:cap-dX mm_tc_v7 -> mm_tc_v10n_nn_t2 (A = copia f16 a lui dlogits, B = copia f16 a tabelului simbolurilor); o lansare noua f16_copy pe dlogits imediat dupa eroarea (xent), 32 / 96 MiB la lot 2 / 6; nou pentru placa: mm_tc_v10_tn si mm_tc_v10n_nn_t2 in pas; Cyber-GPU (scris inainte): aceleasi pierderi si norme ca --pas-v10, net -1,5...+0,5 ms pe pas (incredere 25 %))"
            });
        }
        if train_513_v10_no_cap {
            text.push_str("\n(martorul vechi al pasului v10 fara capul pe f16, cerut de lista (--pas-v10-fara-cap; P6-313): pasul = --pas-v10 din os-553 (cap-dW pe mm_tc_v9_tn, cap-dX pe mm_tc_v7, eroarea pe xent); fara el, --pas-v10 primeste implicit --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 (de la P6-330; --pas-v10-cap-r pana la os-571))");
        }
        if train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 && train_513_v10_xr3 {
            text.push_str("\n(implicit de la P6-330: --pas-v10 vine cu --pas-v10-cap-r3 (eroarea pe xent_r3) in locul lui --pas-v10-cap-r daca lista nu alege altfel; martorul: --pas-v10 --pas-v10-cap-r; PREDARE Cyber-GPU dbbee86, nota C-157_OS567_r3-dy: os-566 (c) xent_r3 576 us in locul lui xent_r 890 us, -0,314 ms, aceleasi pierderi si norme, 419 lansari; Cyber-GPU (scris inainte): --pas-v10 singur 104,3-104,7 ms, aceleasi pierderi, 419 lansari)");
        }
        if train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 && train_513_v10_xr {
            text.push_str("\n(martorul cu eroarea pe xent_r (P6-320 pana la os-571), cerut de lista (--pas-v10 --pas-v10-cap-r); fara el, --pas-v10 primeste implicit --pas-v10-cap-r3 (P6-330). Istoric P6-320: --pas-v10 venea si cu --pas-v10-cap-r (eroarea pe xent_r) daca lista nu alegea altfel; martorul: --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16; PREDARE Cyber-GPU 229e821, nota C-157_OS557_xent-r: os-557 -0,42 ms, aceleasi numere; Cyber-GPU (scris inainte): 105,0-105,4 ms, aceleasi pierderi, 432 lansari, xent_r ~887 us)");
        }
        if train_513_v10 && train_513_v10_cap && train_513_v10_x16 && train_513_v10_o16 {
            text.push_str("\n(implicit de la P6-313: --pas-v10 vine cu capul intreg pe f16 (--pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16) daca lista nu alege altfel; PREDARE Cyber-GPU 1b14bc1, nota C-157_OS553_cap-f16: os-553 aceleasi numere, 108,21 -> 105,40 ms pe pas la lot 6; Cyber-GPU (scris inainte): 105,2-105,8 ms, pierderile 1,0107 / 1,9418, in profil mm_tc_v10_tn 1, mm_tc_v10n_nn_t2 1, xent_o16 1, niciun xent / xent_h16, 13 f16_copy)");
        }
        if train_513_v10 {
            text.push_str("\n(cele 13 inmultiri _nt ale pasului P3p pe mm_tc_v10 / mm_tc_v10n cu operanzii cititi ca f16, cerut de lista (--pas-v10; C-168 v10 F3b, PREDARE Cyber-GPU 43a11d3, nota C-168_V10_F3b): v10_step::plan + finish rescriu pe loc zona P3p: 12 qkv pe mm_tc_v10n_nt, capul pe mm_tc_v10_nt, cele 13 ln_fwd care le hranesc pe ln_fwd_h16 (y + copia f16), 13 f16_copy (greutatile W_qkv + tabelul) la inceputul pasului; copiile f16 intr-o zona noua de VRAM (~123 MiB la lot 6); Cyber-GPU (scris inainte): aceleasi pierderi ca P3p, H6 net -0,4...-1,0 ms pe pas, 412 -> 425 lansari)");
        }
        if train_513_nt_filled {
            text.push_str("\n(qkv pe mm_tc_v9_nt lat dupa umplere + dW dupa regula veche in pasul mixt rapid #513, cerut de lista (--pas-v9-nt-plin; C-168 p.3 P3p, PREDARE Cyber-GPU caa02a9, nota C-168_P3p, inlocuieste P3o): pack_mixed_fast_attn14_tiered_nt_filled (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn14_tiered_nt_filled), V9TierWide { step: PerLaunch, wide_nt: true, wide_tn: true }: 13 lansari _nt late (ca P3o) + doar dW-ul capului pe mm_tc_v9_tn lat, 36 pe mm_tc_v9n_tn (ca P3n); os-526: _nt lat -0,25 ms, dW lat +0,98 ms; Cyber-GPU (scris inainte): V4 lot 2 oracolul ACELEASI NUMERE, V5 lot 6 -0,1...-0,4 ms fata de P3n --pas-dw-lat)");
        }
        if train_513_dw_filled {
            text.push_str("\n(dW pe mm_tc_v9 in pasul mixt rapid #513 cu regula valurilor dupa umplere, cerut de lista (--pas-v9-plin; C-168 p.3 P3o, PREDARE Cyber-GPU f1f8992, nota C-168_P3o, inlocuieste regula P3n): pack_mixed_fast_attn14_tiered_filled (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn14_tiered_filled), V9TierWide { step: PerLaunch, wide_nt: true, wide_tn: true }: toate lansarile v9 inguste din #513 trec pe mm_tc_v9_nt / mm_tc_v9_tn lat (Cyber-GPU: 13 V9Nt + 37 V9Tn); os-523: mm_tc_v9_tn @100k 1,371 ms, cel mai rapid dW, aceiasi biti; Cyber-GPU (scris inainte): U5 lot 6 -1,5...-3 ms, U6 -0,1...-0,4 ms)");
        }
        if train_513_dw_v9 || train_513_dw_wide {
            text.push_str(if train_513_dw_wide {
                "\n(dW pe mm_tc_v9 in pasul mixt rapid #513, cu dW-ul capului lat, cerut de lista (--pas-dw-lat; C-168 p.3 P3n, PREDARE Cyber-GPU be1c428, nota C-168_P3n): pack_mixed_fast_attn14_tiered_wide (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn14_tiered_wide), V9TierWide { step: PerLaunch, wide_nt: true, wide_tn: true }: dW-urile pe care regula le da lui mm_tc_v8n merg pe mm_tc_v9n_tn, iar dW-ul capului pe mm_tc_v9_tn lat (128 x 128) unde regula valurilor castiga; randul scurt dW os-523: v9n_tn @100k 1,442 ms fata de v8n @64k 1,464, v9_tn @100k 1,371; nou pentru placa: nimic (aceleasi binare ca probele os-517 / os-521 / os-523); Cyber-GPU (scris inainte): T5 lot 6 -0,2...-0,6 ms fata de capul dW ingust)"
            } else {
                "\n(dW pe mm_tc_v9n_tn in pasul mixt rapid #513, fara dW lat, cerut de lista (--pas-dw-v9; C-168 p.3 P3n, PREDARE Cyber-GPU be1c428, nota C-168_P3n): pack_mixed_fast_attn14_tiered_wide, V9TierWide { step: PerLaunch, wide_nt: true, wide_tn: false }: dW-urile pe care regula le da lui mm_tc_v8n merg pe mm_tc_v9n_tn la 100 KiB; randul scurt dW os-523: v9n_tn @100k 1,442 ms fata de v8n @64k 1,464; nou pentru placa: nimic)"
            });
        }
        if train_513_tier || train_513_tier_narrow {
            text.push_str(if train_513_tier {
                "\n(treapta memoriei comune pe lansare in pasul mixt rapid #513, cerut de lista (--pas-treapta; C-168 p.3 P3m, PREDARE Cyber-GPU 5aef559, nota C-168_P3m): pack_mixed_fast_attn14_tiered (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn14_tiered), V9Tier { step: PerLaunch, wide_nt: true }: 26 (100 KiB) doar in QMD-urile lansarilor v9, 17 (64 KiB) in rest, si mm_tc_v9_nt (128 x 128, deja probat in os-517 / os-521) pe produsele _nt unde regula valurilor castiga (in #513: capul); nou pentru placa: doar alternarea 17 / 26 intre lansari vecine si mm_tc_v9_nt pe forma capului, nicio scriere in registre, niciun program nou; Cyber-GPU asteapta (scris inainte): oracolul lot 2 ACELEASI NUMERE; W7 lot 6 -0,5...-2 ms fata de --pas-100k (30 %; poate iesi mai lent daca schimbarile de treapta costa); W8 capul lat -0,1...-0,3 ms)"
            } else {
                "\n(treapta memoriei comune pe lansare in pasul mixt rapid #513, fara capul lat, cerut de lista (--pas-treapta-ingust; C-168 p.3 P3m, PREDARE Cyber-GPU 5aef559, nota C-168_P3m): pack_mixed_fast_attn14_tiered, V9Tier { step: PerLaunch, wide_nt: false }: 26 (100 KiB) doar in QMD-urile lansarilor v9, 17 (64 KiB) in rest; nou pentru placa: doar alternarea 17 / 26 intre lansari vecine, nicio scriere in registre, niciun program nou; Cyber-GPU asteapta (scris inainte): oracolul lot 2 ACELEASI NUMERE; W7 lot 6 -0,5...-2 ms fata de --pas-100k (30 %))"
            });
        }
        if train_513_step_100k {
            text.push_str("\n(pasul mixt rapid #513 intreg la treapta de 100 KiB a memoriei comune, cerut de lista (--pas-100k; C-168 p.3 P3k, PREDARE Cyber-GPU d67e181, nota C-168_P3k): pack_mixed_fast_attn14_ga10x (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn14_ga10x), MIN = TARGET = MAX = 26 in fiecare QMD al pasului, restul ca la 64 KiB; cu --pas-v9 si mm_tc_v9n_nn / mm_tc_v9n_nt unde regula alege mm_tc_v8n (os-521 @100k: qkv 0,897 ms, dX 0,829 ms, mai rapide decat v8n / v8r), mm_tc_v9n_tn cu adresa 0; nou pentru placa: valoarea 26 (deja in proba os-521) pe toate lansarile pasului, nicio scriere in registre, niciun program nou; Cyber-GPU asteapta (scris inainte): oracolul lot 2 ACELEASI NUMERE; Z6 programele fara memorie comuna in +-3 %; Z7 pasul lot 6 -5...-13 ms fata de 64 KiB)");
        }
        if train_513_mm_v9 {
            text.push_str("\n(--pas-v9 cerut de lista, dar fara efect (P6-276): proba os-517 a dat aceiasi biti pe toate cele sase mm_tc_v9, niciunul mai rapid pe forma lui (qkv v9n_nt 1,135 ms fata de v8r 0,981, dX v9n_nn 0,997 fata de v8n 0,948, dW v9n_tn 1,631 fata de v8n 1,495); toate adresele v9 sunt 0, nimic urcat, pasul e cel fara v9, octet cu octet; nimic nou pentru placa)");
        }
        if train_513_tail_pf {
            text.push_str("\n(coada lui _gelu / _res cu citirile pornite inainte in pasul mixt rapid #513, ceruta de lista (--pas-coada-pf; C-168 p.5 P5e, PREDARE Cyber-GPU 8216512, nota C-168_P5e): in locurile mm_tc_v7_gelu / mm_tc_v8_gelu / mm_tc_v8n_gelu programele _gelu_pf si, cu --pas-rezidual-inainte-lipit, in locurile _res programele _res_pf; aceleasi registre, aceleasi lansari si QMD-uri, SHA-256 verificate; nou pentru placa: sapte programe (cele _pf), nicio scriere in registre; Cyber-GPU asteapta (scris inainte): N7 oracolul lot 2 ACELEASI NUMERE; N5 lot 6 inapoi:proj-dX+gelu 9,75 -> 7,6-8,2 ms (sub -0,8 ms = RATAT), lot 2 mm_tc_v8_gelu 3,39 -> 2,85-3,05 ms; N6 cu P5d out+rez / proj+rez inca -0,5...-0,9 ms la lot 6; DEDUS)");
        }
        if train_513_fused_res_fwd {
            text.push_str("\n(reziduurile inainte lipite in coada lui out / proj in pasul mixt rapid #513, cerute de lista (--pas-rezidual-inainte-lipit; C-168 p.5 P5d, PREDARE Cyber-GPU 85e2fc7, nota C-168_P5d): Plan::with_fused_res_fwd peste --pas-gelu-lipit, out / proj aduna singure reziduul (C = (produs + bias) + res) pe varianta _res a programului pe care l-ar alege oricum (pack_mixed_fast_attn13, cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn13), SHA-256 verificate; nou pentru placa: patru programe (mm_tc_v7_res, mm_tc_v8_res, mm_tc_v8n_res, mm_tc_v8r_res), doar pe produse aliniate, nicio scriere in registre; Cyber-GPU asteapta (scris inainte): M5 24 lansari mai putin pe pas, vadd inainte 24 -> 0, lot 6 24 x mm_tc_v8n_res, lot 2 24 x mm_tc_v7_res; M7 oracolul lot 2 ACELEASI NUMERE; M6 castig 0,5-1,1 ms pe pas la lot 6, 0,3-0,9 ms la lot 2 (sub 0,3 ms la lot 6 = RATAT))");
        }
        if train_513_mm_v8r {
            text.push_str("\n(mm_tc_v8r in pasul mixt rapid #513 unde regula valurilor alege mm_tc_v8, cerut de lista (--pas-v8r; C-168 p.3 P3g, PREDARE Cyber-GPU d6e4c7c, nota C-168_P3g): pack_mixed_fast_attn11 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn11), SHA-256 verificat (binarul din proba os-505, 120 registre); nou pentru placa: doar folosirea lui mm_tc_v8r in pas, nicio scriere in registre; Cyber-GPU asteapta (scris inainte): lot 2 24 lansari v8 -> v8r (12 cu --pas-gelu-lipit), mm_tc_v8r 5,2-5,4 ms (os-507: mm_tc_v8 5,81 ms), pasul -0,4...-0,7 ms, oracolul lot 2 ACELEASI NUMERE; lot 6 neschimbat (0 v8))");
        }
        if train_513_fused_gelu_fast {
            text.push_str("\n(GELU' lipit in coada inmultirilor rapide ale pasului mixt rapid #513, cerut de lista (--pas-gelu-lipit; C-168 p.5 P5b, PREDARE Cyber-GPU ea9bfd9, nota C-168_P5b): Plan::with_fused_gelu peste --pas-rezidual-lipit, proj-dX scrie si GELU' (v * GELU'(u)) pe varianta GELU a programului pe care l-ar alege oricum (pack_mixed_fast_attn10, cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn10), SHA-256 verificate; nou pentru placa: trei programe (mm_tc_v7_gelu, mm_tc_v8_gelu, mm_tc_v8n_gelu), doar pe produse aliniate, nicio scriere in registre; Cyber-GPU asteapta (scris inainte): 12 lansari mai putin pe pas (467 -> 455), lot 6 12 x mm_tc_v8n_gelu, lot 2 12 x mm_tc_v8_gelu, restul alegerilor neschimbat, oracolul lot 2 ACELEASI NUMERE, castig 1,0-1,8 ms pe pas la lot 6 (DEDUS; sub 0,5 ms = RATAT))");
        }
        if train_513_fused_back {
            text.push_str("\n(reziduurile inapoi lipite in pasul mixt rapid #513, cerute de lista (--pas-rezidual-lipit; C-168 p.5 P5a, PREDARE Cyber-GPU e127322, nota C-168_P5a): Plan::with_fused_back pe planul pasului rapid, pe fiecare strat ln_back_res (o lansare) in locul lui ln_back + vadd la ln2 si ln1; programul ln_back_res = cel din os-415 (--lipit-placi), SHA-256 verificat; nou pentru placa: doar folosirea lui in pasul rapid; Cyber-GPU asteapta (scris inainte, DEDUS) 24 de lansari mai putin pe pas (491 -> 467; vadd 48 -> 24, ln_back 25 -> 1, ln_back_res 24), alegerile inmultirilor neschimbate, oracolul lot 2 ACELEASI NUMERE, vadd in profil 2,48 -> ~1,24 ms, castig 0,5-1,1 ms pe pas la lot 6 (0,2-0,4 la lot 2); sub 0,3 ms la lot 6 = RATAT)");
        }
        if train_513_attn_fwd_tc {
            text.push_str("\n(atentia inainte a pasului mixt rapid #513 pe attn_fwd_tc unde forma e aliniata, ceruta de lista (--pas-atentie-fwd-tc; C-168 p.4 pasul 4, PREDARE Cyber-GPU 9428d34, nota C-168_P4b): attn_fwd_tc_list + pack_mixed_fast_attn9 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn9), SHA-256 verificat; nou pentru placa: doar folosirea in pas a lui attn_fwd_tc (proba os-504: 5 / 5 TRECE, 0,184 ms); Cyber-GPU asteapta (scris inainte, DEDUS) 12 pe attn_fwd_tc si niciun attn_fwd_tile3, restul alegerilor neschimbat, oracolul lot 2 ACELEASI NUMERE (in tolerante, nu aceiasi biti), atentia inainte 2,6-4,0 ms pe pas la lot 6 (azi 16,1), pasul lot 6 126-130 ms = 23 600-24 400 simboluri/s, cu garda P3e 121-126 ms; daca oracolul lot 2 nu trece, randul lot 6 nu se ruleaza)");
        }
        if train_513_mm_v8 {
            text.push_str("\n(inmultirile aliniate ale pasului mixt rapid #513 pe mm_tc_v7 / mm_tc_v8 / mm_tc_v8n, alese pe forma de mm_tc_v8::pick (regula valurilor, vitezele masurate in os-500: v8 110 % / v8n 118 % fata de v7), cerut de lista (--pas-v8; C-168 p.3 G7, PREDARE Cyber-GPU c74237a + 0fb2a6f, notele C-168_P3b / P3c): pack_mixed_fast_attn8 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn8), mm_tc_v8 si mm_tc_v8n incarcate langa mm_tc_v7, SHA-256 verificate; nou pentru placa: nimic fata de proba --mm-tc-v8 (os-500), acum si in pas; proba os-500 a trecut la biti; asteptat (scris inainte, cu vitezele masurate) alegerile v7 73 / v8 24 / v8n 50 la lot 2 si v7 12 / v8 0 / v8n 135 la lot 6, oracolul mixt ACELEASI NUMERE, pasul lot 6 ~133 ms = ~23 000 simb/s (DEDUS Cyber-GPU; os-496: 147,7 ms))");
        }
        if train_513_mm_v7 {
            text.push_str("\n(inmultirile aliniate ale pasului mixt rapid #513 intai pe mm_tc_v7, cerut de lista (--pas-v7; C-157, PREDARE Cyber-GPU 3206d58, nota C-157_P2zzr): pack_mixed_fast_attn7 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn7), mm_tc_v5 si mm_tc_v6 incarcate langa el, SHA-256 verificate; nou pentru placa: programul mm_tc_v7 (probele os-486 si os-490: aceiasi biti ca mm_tc, v7@64k cel mai bun pe qkv / dX / dW), acum si in pas; Cyber-GPU asteapta (scris inainte) alegerile mm_tc_v7 147 / mm_tc_v6 0 / mm_tc_v5 0, oracolul mixt ACELEASI NUMERE la lot 2; la lot 6 placa 137-162 ms pe pas (os-487: 200,77), ~19 000-22 400 simboluri/s; DEDUS)");
        }
        text.push_str("\n(inmultirile aliniate ale pasului mixt rapid #513 pe mm_tc_v5, cerut de lista (--pas-v5; C-157, PREDARE Cyber-GPU 34961eb, nota C-157_P2zzf): pack_mixed_fast_attn5 (cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn5), SHA-256 verificat; nou pentru placa: nimic fata de proba os-476 (acelasi mm_tc_v5, acum si in pas); Cyber-GPU asteapta la lot 2 alegerile mm_tc_v5 147 / mm_tc_v4 0, oracolul mixt ACELEASI NUMERE ca os-473 si placa ~78-84 ms pe pas in loc de 97,1 (peste ~88 ms castigul probei nu trece in pas; DEDUS); lot 6 doar dupa racire (202-222 ms))");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_ds {
        text.push_str("\n(dS al atentiei pe circuitele f16 in pasul mixt rapid #513, cerut de lista (--atentie-ds; C-157, PREDARE Cyber-GPU 9b11018, nota C-157_P2zu; programele reparate 5c83a80, nota C-157_P2zx): cele 12 lansari attn_back_tile0_3 ale pasului mutate pe attn_back_tile0_tc_v4 unde forma e aliniata, attn_back_tile0_tc pe rest (train_step::attn0_tc_list + pack_mixed_fast_attn4 cu Attn0Programs; cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn4), SHA-256 verificat, pagina de paza; nou pentru placa: nimic fata de proba atentie-tc0 / atentie-tc0-v4 (aceleasi programe); Cyber-GPU asteapta 12 pe v4 / 0 pe tc si programul dS de x1,2-1,8 mai rapid (DEDUS); verdictul ramane oracolul pasului mixt cu tolerantele lui (oracolul are dS in F32))");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_attn_tc16 && train_513_attn_v4 {
        text.push_str("\n(dQ, dK, dV pe attn_back_tile_tc16_v4 in pasul mixt rapid #513, cerut de lista (--atentie-v4; C-157, PREDARE Cyber-GPU 6e8b29a, nota C-157_P2zv): castigatoarea probei P2zq din os-465 (v4 = tc16 pe 4 / 4 seturi aliniate, 0,52 ms fata de 0,87 ms la atentie-513-b4) aleasa pe fiecare lansare aliniata, tc16 pe rest (train_step::pack_mixed_fast_attn4; cu --lot-prin-ram batch_ram::pack_mixed_fast_via_ram_attn4), SHA-256 verificat, pagina de paza; nou pentru placa: nimic fata de os-465 (acelasi program); Cyber-GPU asteapta 12 pe v4 / 0 pe tc16 si pierderile + gradientul identice bit cu bit cu pasul pe tc16 (aceeasi aritmetica); verdictul ramane oracolul pasului mixt)");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_via_ram && train_513_slots {
        text.push_str("\n(doua locuri de lot pentru pasul #513 prin RAM fixata, cerut de lista (--doua-locuri; C-157, PREDARE Cyber-GPU 1ddf092, nota C-157_P2zg, pasul 2): Plan::with_batch_slots — al doilea loc de lot la capatul arenei, fiecare loc cu zona lui de tranzit, zona lui de lansari si inregistrarile lui; procesorul pregateste pasul N+1 cat placa lucreaza pasul N, iar partile pasului N+1 se trimit pe masura ce se termina partile pasului N (in bufferul de comenzi niciodata mai mult de un pas); nou pentru placa: niciun program, niciun registru, doar doua trimiteri in zbor in loc de una; trece = aceleasi verificari ca --lot-prin-ram; Cyber-GPU prezice pasul intreg ~ placa + < 0,5 ms (DEDUS))");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast && train_513_via_ram {
        text.push_str("\n(lotul si rezultatele pasului mixt rapid #513 prin RAM fixata, cerut de lista (--lot-prin-ram; C-157, PREDARE Cyber-GPU 1ddf092, nota C-157_P2zg, pasul 1): lotul scris in RAM fixata si adus in arena de programul de copiere (5 copieri la inceputul trimiterii), pierderile + norma duse inapoi in RAM (2 copieri la sfarsit), in loc de fereastra VRAM; nou pentru placa: niciun program (copy_b128 din os-397), niciun registru, doar 7 copieri mici in pas, la treapta 64 KiB ca restul; trece = aceleasi verificari ca --mixt-513-rapid; randul nou `in afara placii` (pasul intreg - placa, pe bucati); Cyber-GPU prezice in afara placii -4-5 ms la lot 2 (os-431: 10,95 ms) si -11-15 ms la lot 6 (os-437: 18,5 ms), placa +20-40 us (DEDUS))");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed && train_513_mixed_fast {
        text.push_str("\n(pasul mixt #513 cu programele mm_tc rapide, cerut de lista (--mixt-513-rapid; C-157 p.2, PREDARE Cyber-GPU a4c9db0, nota C-157_P2zf): aceeasi lista mixta, dar inmultirile pe mm_tc_v4 / mm_tc_pf prin pack_mixed_fast si toate lansarile la treapta memoriei comune 64 KiB (campurile lui --treapta-pas din os-431); Cyber-GPU prezice toate cele 147 de inmultiri pe mm_tc_v4 si ~115-136 ms pe inmultiri (DEDUS); nimic nou pentru placa in afara amestecului)");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mixed {
        text.push_str("\n(pasul mixt pe #513, cerut de lista (--mixt-513; C-165, PREDARE Cyber-GPU 1617228, nota C-165_pas-mixt-513): toate cele 147 de inmultiri ale modelului din pas pe mm_tc (intrari f16, sume f32 pe nucleele tensoriale; SHA-256 verificat, mapat cu pagina de paza), scara erorii S = 16384 (LOSS_SCALE_513), 1/S scris o data in arena; m, v si greutatile raman f32; aceeasi arena; norma citita = res[0] / S; verdictul fata de oracolul procesorului cu tolerantele pasului mixt (pierderea 1e-3, norma 2e-3); nou pentru placa: mm_tc in pasul #513 (singur doar in proba os-352); DEDUS Cyber-GPU: daca mm_tc atinge ~5 TFLOP/s, inmultirile pasului scad de la ~300 la ~60-120 ms)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice {
        text.push_str("\n(inmultirile pasului #513 pe varianta aleasa de cursa os-416, cerut de lista (--mm-alegere; C-165, PREDARE Cyber-GPU with_mm_choice + parse_race): randurile cursei os-416 (60, toate cu aceiasi biti ca martorul) citite cu mm_train_variants::parse_race -> MmChoice (cea mai rapida cu aceiasi biti, doar la >= 3 % castig) -> Plan::with_mm_choice; la os-416 mm_tv_128x128 a castigat pe toate cele 15 forme, deci cele 147 de inmultiri ale pasului pe mm_tv_128x128 (90 registre, blocuri 256 pe 128 x 128; SHA-256 verificat; trecuta in cursa cu aceiasi biti); aceeasi arena, aceleasi lansari; nicio comanda noua; Cyber-GPU / centrul asteapta pierderile = oracolul in pasii 1-9 si pasul ~474 -> ~333 ms (DEDUS din cursa))\n");
    }
    if train_mini && train_vram && train_513 && date_reale {
        text.push_str("\n(pasul #513 pe datele reale ale lui Kronos, cerut de lista (--date-reale; C-168 p.2, P6-261, oracolul S141 din integrare/kronos/ORACOL_DATE_REALE): greutatile de pornire = ale lui #513 (pasul de aur, /usb/antrenare/pas_de_aur_513/initiale, reteta.json si fiecare fisier cu SHA-256 verificat), loturile trase din datele reale cu samanta 1134 ca PyTorch (pozitiile pasilor 1 si 10 verificate fata de loturi.i64 inainte de orice trimitere), AdamW lr 5e-5 (in loc de 1e-3); fara greutati sau date pe stick pasul NU RULEAZA (motivul pe nume); nou pentru placa: nimic (aceleasi programe, alte numere in arena); verdictul: pierderea si norma pe pasii 1-10 fata de S141 F32 (toleranta scrisa inainte: 1e-3; pasul mixt 1e-3 pierderea / 2e-3 norma), S141 bf16 doar afisat; asteptat pasul 1: 1,067867 (lot 2) / 1,010662 (lot 6))\n");
    }
    if let (true, Some(n)) = (train_mini && train_vram && train_513, steps_513) {
        text.push_str(&format!("\n(pasul #513 de {} de ori in loc de 10, cerut de lista (--pasi-513 {}; C-191 nr. 2, SG-1 b, proba lunga F7 cu regula LL a Cyber-GPU, P6-409): cu --date-reale pasii 1-10 au pozitiile S141 (verificate fata de loturi.i64) si verdictul S141 ca pana acum, pasii 11-{} continua cu acelasi generator (samanta 1134); un rand pe pas doar la pasii 1-10, la fiecare al 100-lea si la ultimul; dupa pasi seria pierderii si a normei (peste 4 000 de pasi doar fiecare al 10-lea pas, P6-425) si mediile pe ferestre de cate 50; ceasul de siguranta al listei impins dupa fiecare pas (P6-425: o proba de 30 min nu e taiata la 20 min, una blocata reporneste masina in 5 min); seria in randuri de cate 50, media pierderii pe ultimul sfert si pe ferestre de 50, mediana normelor; daca in aceeasi pornire a rulat inainte martorul cu aceleasi pasi, lot si date, randul F7 (--pas-atentie-fa) arata si socoteala regulii LL (informativ; verdictul il scrie Cyber-GPU); nimic nou pentru placa: aceleasi programe, mai multi pasi)\n", n, n, n));
    }
    if let (true, Some(_), Some(m)) = (train_mini && train_vram && train_513, steps_513, ckpt_513) {
        text.push_str(&format!("\n(punctele de control ale antrenarii #513 pe discul propriu, cerute de lista (--punct-513 {}; C-191 nr. 7 treapta 3, ~2 h, Adrian 9 dec 19:04, P6-426): la fiecare {} pasi si dupa ultimul, greutatile si starea AdamW (m, v) aduse VRAM -> RAM cu motorul de copiere, pe bucati, si scrise cu golirea sigura in {} (pasul, lotul, datele, pierderile); o pornire a aceluiasi rand care gaseste un punct neterminat al lui continua de la el: greutatile, m si v urcate inapoi in arena, aceiasi pasi cu aceleasi loturi; la pasii de punct pasul urmator nu se trimite inainte; nimic nou pentru placa: aceleasi programe, copii VRAM <-> RAM ca la sfarsit)\n", m, m, crate::drivers::gpu_i14::CKPT_513_PATH));
    }
    if train_mini && train_vram && train_513 && steps_513.is_some() && group_norms {
        text.push_str("\n(normele gradientului pe cele 75 de grupuri ale lui #513 la pasii 1-10, cerute de lista (--norme-grupuri; C-191 nr. 2b, SG-1 a, proba de cauza F7, nota Cyber-GPU C-192_F7_pachet, P6-410): dupa fiecare din pasii 1-10, inainte de pasul urmator, bufferul gradientului (inainte de taiere) adus in RAM cu motorul de copiere, pe bucati, ca greutatile de la sfarsit, si norma fiecarui grup socotita pe procesor (f7_long::grad_groups); un rand `norme-grupuri pas <k>: <grup> <norma> ...` pe pas; la acesti 10 pasi pasul urmator nu se mai trimite inainte (doua locuri oprite doar aici); daca in aceeasi pornire a rulat inainte martorul cu aceleasi pasi, lot si date, randul F7 arata si citirea cauzei (f7_long::judge_cause, informativ; verdictul il scrie Cyber-GPU); nimic nou pentru placa: aceleasi programe, copii VRAM -> RAM ca la sfarsit)\n");
    }
    if let (true, Some(n)) = (train_mini && train_vram && train_513, batch_513) {
        text.push_str(&format!("\n(lotul pasului #513 = {} secvente de 512 in loc de 2, cerut de lista (--lot-513 {}; C-158, nota centrului 25 nov 14:40 punctul 2, lotul mare; arena fara plafon fix, DECIZII 25 nov 11:52/11:55): inainte de orice trimitere, arena lotului {} (aceleasi optiuni ale planului) e verificata fata de cea mai lunga bucata libera de VRAM, cu rezerva de 256 MiB; daca nu incape, pasul ruleaza cu lotul vechi 2 si raportul spune de ce; acelasi drum, aceleasi programe, nimic nou pentru placa in afara de marimea arenei si a grilelor; fara oracol pe placa la alt lot decat 2 (verdictul: pierderea la pasul 1 ~ ln 16384, toate finite, ultima sub prima); asteptat: simb/s mai mare decat la lotul 2 (aceeasi lucrare fixa a pasului impartita pe mai multe simboluri))\n", n, n, n));
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice && train_513_sm_step {
        text.push_str("\n(o singura treapta a memoriei comune pe tot pasul #513, cerut de lista (--treapta-pas; C-165, PREDARE Cyber-GPU 8b6a72d, dupa proba ocuparii os-423 = H1): treapta aleasa cu train_step::step_best_sm_step (rezerva 1 KiB; pe placa 64 KiB, cat cere atentia _3) si lista impachetata cu pack_with_sm_step: MIN = TARGET = treapta, MAX = 64 KiB la fiecare lansare a pasului; aceleasi programe, adrese, cbuf-uri si comenzi, nimic altceva nou pentru placa; Cyber-GPU / centrul asteapta pierderile = oracolul in pasii 1-9 (aceiasi biti ca os-418) si pasul ~338 -> ~200-250 ms (DEDUS din proba ocuparii))\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_mm_choice && train_513_sm_step && train_513_mm_model {
        text.push_str("\n(alegerea inmultirilor din modelul valurilor, cerut de lista (--mm-model; C-165, PREDARE Cyber-GPU 8fe7637, nota C-165_valuri-alegerea-64k, drumul 2): in locul cursei os-416, wave_model::predicted_choice la 64 KiB (timpii pe val din os-423) alege pe fiecare forma mm_train_tile, mm_tv_64x64k8 sau mm_tv_128x128 -> Plan::with_mm_choice; aceleasi trei programe (toate cu aceiasi biti ca martorul in os-416/417/423), aceeasi treapta 64 KiB ca --treapta-pas; nou pentru placa doar amestecul lor in acelasi pas; Cyber-GPU / centrul asteapta pierderile = oracolul in pasii 1-9 si pasul ~267 -> ~204 ms (195-215; ~5 000 simb/s; DEDUS din modelul valurilor))\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile && train_513_colsum {
        text.push_str("\n(colsum-ul pasului #513 impartit pe randuri, cerut de lista (--colsum-impartit): planul facut cu Plan::new_tiles3(...).with_mm_tile().with_colsum_split() — fiecare colsum devine colsum_part (bucati de randuri in sume partiale) + colsum peste sumele partiale (inca unul la LayerNorm): 385 -> 483 de lansari, tot 2 trimiteri; arena + o zona de lucru de 768 KiB (scrisa si citita doar de placa); programul nou colsum_part (20 registre, bloc 256, fara memorie partajata; SHA-256 verificat; inca neprobat pe placa); nu aceiasi biti ca fara optiune (alta ordine a sumelor), judecat tot fata de oracolul procesorului in pasii 1-9; Cyber-GPU asteapta colsum 24,3 -> ~2,5-5 ms pe pas, pasul cu ~19-22 ms mai scurt)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 && train_513_mm_tile {
        text.push_str("\n(inmultirile pasului #513 pe mm_train_tile, cerute de lista (--mm-placi): planul pasului #513 facut cu Plan::new_tiles3(...).with_mm_tile() — aceeasi arena (2 560 MiB), aceleasi 385 de lansari in 2 trimiteri; cele 147 de lansari mm_train folosesc programul nou mm_train_tile (blocuri de 256 fire pe 64 x 64, 8 KiB partajati, 34 registre; SHA-256 verificat; inca neprobat pe placa) cu acelasi cbuf; Cyber-GPU asteapta inmultirile de 3-6 ori mai repede (~718 ms -> ~120-240 ms pe pas) si pierderile = oracolul procesorului in pasii 1-9)\n");
    }
    if train_mini && train_vram && train_513 && train_513_tiles3 {
        text.push_str("\n(pasul #513 pe atentia pe placi gen 3, cerut de lista (--placi3): planul pasului #513 facut cu Plan::new_tiles3 — aceeasi arena (2 560 MiB), aceleasi 385 de lansari in 2 trimiteri; doar cele 36 de lansari de atentie (12 inainte, 12 dS, 12 dQKV) folosesc attn_fwd_tile3 / attn_back_tile0_3 / attn_back_tile_3 (trecute pe placa la os-375) in locul lui attn_fwd / attn_back; niciun program nou, niciun registru nou; Cyber-GPU asteapta atentia ~20-40 ms in loc de 371 si pasul ~770-800 ms in loc de 1 123, pierderile = oracolul procesorului in pasii 1-9)\n");
    }
    if train_mini && train_vram && train_513 {
        text.push_str("\n(pasul #513, cerut de lista (--antrenare-513): dupa ce antrenarea mini cu arena in VRAM a trecut, pasul de antrenare al lui Kronos #513 (12 straturi, E 768, 12 capete, vocabular 16 384; lot 2 x 512, AdamW, 10 pasi) facut de lista placii cu arena in VRAM (2 560 MiB, sub limita de 6 GiB): urcata o data in 40 de bucati de 64 MiB cu programul de copiere, pasul (385 de lansari) trimis in 2 parti (255 + 130); nou pentru placa: doar forma mare (arena de GiB, partile), niciun program nou, niciun registru nou; fara oracol pe procesor (prea lent pentru #513): trece = pierderea la pasul 1 ~ ln 16 384 = 9,70 (la 2 %), scade pana la ultimul pas, toate numerele finite; cifra de comparat: simbolurile/s ale placii fata de Windows / PyTorch ~39 300)\n");
    }
    if train_mini && train_vram && train_ram {
        text.push_str("\n(lotul prin RAM, cerut de lista (--lot-ram): pasul cu arena in VRAM facut de doua ori din aceeasi stare — intai ca in os-390 (lotul scris si pierderile citite prin fereastra VRAM), apoi lotul scris in RAM fixata si adus de programul de copiere in lista pasului (5 copieri la inceput, 2 la sfarsit pentru pierderi + norma); nou pentru placa: niciun program nou (copy_b128 a mers in os-390), doar 7 copieri mici in lista pasului; trece = ambele rulari = oracolul si prin RAM = prin fereastra bit cu bit (pierderea si norma la fiecare pas, toate greutatile la sfarsit); Cyber-GPU prezice pasul intreg ~3,8 ms (os-390: 4,15 ms) ≈ 16 700 simboluri/s)\n");
    }
    if train_mini && train_vram && train_fused {
        text.push_str("\n(pasul lipit, cerut de lista (--pas-lipit): pasul cu arena in VRAM facut de doua ori din aceeasi stare — intai nelipit (75 de lansari), apoi cu cele doua programe lipite ale lui Cyber-GPU (ln_back_res: LayerNorm inapoi + adunarea reziduala; mm_train_gelu: GELU inapoi in produsul proj-dX; 69 de lansari); nou pentru placa: doar cele doua programe lipite (SHA-256 verificate), nicio scriere noua in registre; trece = ambele rulari = oracolul si lipit = nelipit bit cu bit (pierderea si norma la fiecare pas, toate greutatile la sfarsit); in SIMULARE: aceiasi biti)\n");
    }
    if train_mini && train_vram {
        text.push_str("\n(arena in VRAM, ceruta de lista (--vram): acelasi pas F32 al lui `antrenare mini` (cele 13 programe ale pasului de aur), dar arena (~26 MiB: greutati, gradient, m, v) facuta o data in VRAM: urcata o data RAM -> VRAM cu programul de copiere, apoi pe pas doar lotul (~1,3 KiB) sus si pierderile + norma (260 B) jos, iar la sfarsit o copie VRAM -> RAM pentru greutati; nou pentru placa: arena in VRAM si cele doua copii mari, niciun program nou, niciun registru nou; trece = pierderea si norma la fiecare pas si greutatile la sfarsit la cel mult 1e-3 fata de oracol; Cyber-GPU prezice placa 1-5 ms pe pas (os-380: 25,6 ms) si pasul intreg cativa ms (os-380: 286 ms))\n");
    }
    if train_mini && train_mixed && train_mixed_fast {
        text.push_str("\n(pasul mixt cu programele mm_tc rapide, cerut de lista (--mixt-rapid; C-157 p.2, PREDARE Cyber-GPU a4c9db0, nota C-157_P2zf): acelasi pas mixt, dar fiecare inmultire pe mm_tc_v4 (citiri de 128 de biti) cand produsul e aliniat, altfel pe mm_tc_pf (citiri in avans), prin pack_mixed_fast; nou pentru placa: niciun program nou (mm_tc_pf din os-437, mm_tc_v4 din os-438), doar amestecul lor in pas; trece = aceleasi verificari fata de oracol ca --mixt; randul `alegerile mm_tc` spune cate inmultiri pe fiecare program)");
    }
    if train_mini && train_mixed {
        text.push_str("\n(pasul mixt, cerut de lista (--mixt): acelasi pas al lui `antrenare mini`, dar toate cele 27 de inmultiri ale pasului pe circuitele speciale (programul mm_tc: intrari f16, sume f32, scara erorii S = 1024, impartita inapoi inainte de AdamW); nou pentru placa: mm_tc in pasul de antrenare (proba lui singura: os-352); trece = pierderea la cel mult 1e-3 si norma gradientului la cel mult 2e-3 fata de oracolul F32 (greutatile doar afisate: f16 + AdamW le misca ~1e-3); in SIMULARE abaterile au fost 5,1e-6 si 1,6e-4)\n");
    }
    if train_mini {
        text.push_str("\n(antrenare mini pe placa, ceruta de lista (--antrenare-mini): dupa toate celelalte probe, pasul intreg de antrenare al lui `antrenare mini` (modelul mic pe vocabularul lui Kronos: 16 384 simboluri, 2 straturi, E 64, 1 150 720 greutati; lot 2 x 32; AdamW lr 1e-3, taiere 1,0) facut de lista placii (cele 13 programe ale pasului de aur, os-351), 10 pasi, cate o trimitere pe pas; oracolul Cyber-GPU pe procesor alaturi, pe aceleasi loturi; arena ~26 MiB in RAM fixata; datele: antrenare/date de pe disc sau stick (doar citite), altfel loturi sintetice; nou pentru placa: doar forma mare a pasului (stratul de iesire cu 16 384 simboluri), niciun program nou; trece = aceleasi numere ca oracolul (toleranta 1e-3); in raport: timpul placii pe pas si simbolurile pe secunda la antrenare)\n");
    }
    if adam_ram {
        text.push_str("\n(AdamW cu m, v in RAM, cerut de lista (--adam-ram): dupa proba RAM <-> VRAM si doar daca ea a trecut, pasul de aur mic pe placi (2 straturi, C 64, lot 2 x 32), adamw_513 x 10 pasi de doua ori pe aceeasi arena: planul de azi (m, v in arena) si m, v in RAM fixata, urcate pe placa bucata cu bucata (tabelele, fiecare strat, LayerNorm-ul final) de motorul de copiere; nou pentru placa: motorul de copiere in pasul de antrenare si asteptarea canalului pe semafor (SEM_EXECUTE ACQ_STRICT_GEQ); niciun program nou; judecat fata de PyTorch si comparat bit cu bit cu planul de azi; trece = AdamW cu m, v in RAM: TRECE)\n");
    }
    if state_ram {
        text.push_str("\n(starea de antrenare in RAM, ceruta de lista (--stare-ram, C-210 M-1 pasii 2a si 2b): dupa proba RAM <-> VRAM si doar daca ea a trecut, modelul mic (2 straturi, E 64, lot 2 x 32 x 4 micro-loturi pe zonele comune, pasul mixt cu mm_tc), 50 de pasi de trei ori din acelasi start: starea AdamW pe placa, v in RAM, m si v in RAM (bucata cu bucata, motorul de copiere); ultimul micro-lot si bucatile optimizatorului intr-o singura trimitere; nou pentru placa: doar ordinea motor de copiere <-> calcul in aceeasi trimitere, niciun program nou; inainte, poarta formelor mari 12 x 768 si 26 x 768 doar scrisa (DEDUS); apoi (pasul 2b) 12 x 768 la 6 x 4 (atentia pe placi ca #513, AdamW lr 5e-5): starea pe placa, v in RAM, m, v in RAM, 200 de pasi fiecare, si 26 x 768 la 3 x 8 cu v in RAM (forma aleasa de poarta), 200 de pasi; arena urcata pe bucati de 64 MiB, starea in RAM pe bucati de 16 MiB sub 4 GiB; o forma care nu incape e lasata deoparte cu numele, nimic mapat pentru ea; ~20-25 min de placa (DEDUS); trece = v in RAM si m, v in RAM aceiasi biti ca starea pe placa (greutatile, m, v prin SHA-256), apoi verdictul M-1a / M-1b / M-1c dupa PROBE-1)\n");
    }
    if p_only {
        text.push_str("\n(P comun, cerut de lista (--p-comun, C-210 M-2, PREDAREA Cyber-GPU 253b531; proba separata de M-1): dupa proba RAM <-> VRAM si doar daca ea a trecut, modelul mic (2 straturi, E 64, 4 micro-loturi pe zonele comune, pasul mixt), 50 de pasi, starea pe placa; apoi 12 x 768 la 6 x 4 (atentia pe placi ca #513, AdamW lr 5e-5) de doua ori din acelasi start pe aceleasi loturi: un P pe fiecare strat (referinta, Plan::new_tiles3) si P comun (Plan::new_p_only_tiles3: un singur P, refacut la intoarcere cu attn_p_tile), 200 de pasi fiecare; apoi 26 x 768 la 3 x 8 cu P comun, starea pe placa, nimic in RAM, 200 de pasi; nou pentru placa: doar L - 1 lansari attn_p_tile in plus pe micro-lot (program existent), niciun program, registru sau comanda noua; o forma care nu incape e lasata deoparte cu numele, nimic mapat pentru ea; ~25-30 min de placa (DEDUS); trece = M2-a (pierderea la pasul 200 la bit), M2-b (viteza >= 90 % din referinta), M2-c (26 x 768: >= 300 MiB liberi, pierderea scade), citite cu model_mare::judge_p_only_probe; o linie lipsa = NEDECIS)\n");
    }
    if attn_tc {
        text.push_str("\n(atentie-tc, vechi langa nou: ceruta de lista (--atentie-tc); in aceeasi proba, dupa ultimul lant nou (_3 sau _4) pe fiecare set, pe aceleasi P / dS, attn_back_tile_tc si apoi attn_back_tile_tc16 (dQ, dK, dV pe circuitele speciale, intrarile in f16), fiecare cu dqkv umplut cu NaN inainte; 2 programe noi pentru placa (48 / 48 de registre, 32 768 / 16 384 octeti partajati, argumentele la 0x700 intr-un cbuf de 0x800); judecate cu gpu_compute::attn_tc::judge (marginea mm_tc pe cap), tc16 comparat cuvant cu cuvant cu tc, cronometrate langa attn_back_tile_3; Cyber-GPU asteapta 5 / 5 seturi in margine, tc16 = tc peste tot, abaterea fata de F32 ~3e-4, la atentie-513-b4 tc ~0,2-0,37 ms pe lansare (2,4-4,5 ms pe 12), tc16 cel mult cat tc, fata de ~0,77 la _3)\n");
    }
    if attn_tc && attn_tc0 {
        text.push_str("\n(atentie-tc0, vechi langa nou: ceruta de lista (--atentie-tc0); in proba atentie-tc, dupa programele dQ / dK / dV pe circuitele speciale, pe aceleasi P / dO / V, programul nou attn_back_tile0_tc (dS cu dP = dO*V^T pe circuitele speciale, restul F32; 56 de registre, 33 792 octeti partajati, argumentele la 0x700) cu dS umplut cu NaN inainte; fata de dS-ul F32 al lantului nou: abaterea, NaN ramasi sub diagonala, zerourile de deasupra, garda; cuvintele exacte fata de gpu_compute::attn_tc::back0_model; timpii langa attn_back_tile0_3; prezis Cyber-GPU: abaterea ~3e-4 (sub 1e-3), garda 0, la atentie-513-b4 o treime - jumatate din timpul lui attn_back_tile0_3)\n");
    }
    if attn_tc && attn_tc0 && attn_tc0_v4 {
        text.push_str("\n(atentie-tc0-v4, vechi langa nou: ceruta de lista (--atentie-tc0-v4); in proba atentie-tc0, dupa attn_back_tile0_tc, pe aceleasi intrari, programul nou attn_back_tile0_tc_v4 (acelasi dS cu citiri si scrieri de 128 de biti; 56 de registre, 33 792 octeti partajati) doar pe seturile aliniate (fits; celelalte sarite), dS umplut cu NaN inainte; trece = aceleasi cuvinte ca attn_back_tile0_tc pe toate seturile aliniate si pe randurile atentie-513-b4, garzi neatinse; prezis Cyber-GPU: aceiasi biti, la atentie-513-b4 x1,2-1,8 mai rapid decat attn_back_tile0_tc (sub x1,15 nu se leaga in pas))\n");
    }
    if attn_fwd_tc {
        text.push_str("\n(atentie-fwd-tc, vechi langa nou: ceruta de lista (--atentie-fwd-tc; C-168 p.4, PREDARE Cyber-GPU b060477, nota C-168_P4a); dupa proba atentiei pe placi, programul nou attn_fwd_tc (atentia inainte pe circuitele speciale, f16; 120 de registre, 256 de fire, 27 648 octeti partajati, treapta 64 KiB, SHA-256 ce2b2f22...7e929257 verificat) langa attn_fwd_tile3 pe aceleasi intrari: 4 seturi mici aliniate (tc-t64, tc-t192-b2, tc-t256-h2, tc-t320-ascutit) si atentie-513-b4 (5 lansari fiecare, mediana); inainte de fiecare program P, att si garzile umplute cu NaN; verdictul = marginea fata de attn_fwd_tile3 (O <= 1e-3, P <= 2e-3), zerourile, placile de deasupra diagonalei nescrise, garzile neatinse. Asteptat (Cyber-GPU, scris inainte): H4 5 / 5 seturi TRECE (80 %), H5 attn_fwd_tc 0,37 - 0,62 ms la atentie-513-b4 fata de tile3 ~1,00 ms (45 %); nimic altceva nou pentru placa)");
    }
    if attn_tc && attn_tc_64k {
        text.push_str("\n(atentie-tc@64k: ceruta de lista (--atentie-tc-64k; C-157 P2zw punctul 3, nota Cyber-GPU 8125211); in proba atentie-tc, dupa fiecare program pe circuitele speciale (tc, tc16 si, daca sunt cerute, v4 / v4pf), acelasi program inca o data cu treapta memoriei comune 64 KiB (campurile lui --treapta-pas, cum ruleaza in pasul mixt #513: 3-4 blocuri pe unitate pentru tc16 in loc de 1), dqkv umplut iar cu NaN, comparat cuvant cu cuvant cu rularea de azi a aceluiasi program; la atentie-513-b4 tot 5 lansari si mediana; nou pentru placa: nimic (aceleasi programe, aceleasi campuri); trece = aceiasi biti peste tot, garzi neatinse; Cyber-GPU: in pas tc16 a castigat 6,7 ms in loc de 2,2-4,0 prezis, din cauza treptei)");
    }
    if attn_tc && attn_tc_v4 {
        text.push_str("\n(atentie-tc16-v4, vechi langa nou: ceruta de lista (--atentie-tc16-v4); in proba atentie-tc, dupa tc16, pe aceleasi P / dS, programele noi attn_back_tile_tc16_v4 (72 de registre) si attn_back_tile_tc16_v4pf (104), citiri de 128 de biti, doar pe seturile aliniate (fits; celelalte sarite); trece = aceleasi cuvinte ca tc16 pe toate seturile aliniate si pe benzile atentie-513-b4, garzi neatinse; prezis Cyber-GPU: aceiasi biti, 0,35-0,55 ms pe lansare la atentie-513-b4 fata de 0,87 ms tc16)\n");
    }
    if attn_tile4 {
        text.push_str("\n(atentie4, vechi langa nou: ceruta de lista (--atentie4); in aceeasi proba, dupa lantul attn_*_3 pe fiecare set, pe acelasi buffer reumplut, lantul attn_fwd_tile3 -> attn_back_tile0_3 -> attn_back_tile_4 (primele doua = fisierele _3; doar ultimul e nou: placa intreaga a diagonalei dK / dV pe bucla fara garda, aceleasi operatii in aceeasi ordine); un singur program nou pentru placa (attn_back_tile_4: 80 de registre, 33 024 octeti partajati); judecat fata de prima generatie, cronometrat langa _3; Cyber-GPU asteapta 6 / 6 seturi in margine, 6 / 6 identice cu vechii (~85 %), back1 ~1,2-1,35 ms fata de ~1,60)\n");
    }
    if attn_tile3 {
        text.push_str("\n(atentie3, vechi langa nou: ceruta de lista (--atentie3); in aceeasi proba, dupa lantul attn_*_2 pe fiecare set, pe acelasi buffer, lantul attn_fwd_tile3 -> attn_back_tile0_3 -> attn_back_tile_3 (aceleasi operatii in aceeasi ordine, citirile din memorie fara ramura); 3 programe noi pentru placa (120 / 68 / 80 de registre, 37 888 / 33 024 / 33 024 octeti partajati); judecat cu aceleasi margini, comparat cuvant cu cuvant cu lantul vechi si cronometrat langa attn_*_2; Cyber-GPU asteapta 6 / 6 seturi in margine, 6 / 6 identice cu vechii, la atentie-513-b4 ~0,7-1,1 / ~0,5-0,9 / ~1,6-2,0 ms pe lansare)\n");
    }
    if attn_tile2 {
        text.push_str("\n(atentie2, vechi langa nou: ceruta de lista (--atentie2); in aceeasi proba, dupa lantul vechi pe fiecare set, pe acelasi buffer, lantul nou attn_fwd_tile2 -> attn_back_tile0_2 -> attn_back_tile_2 (aceleasi operatii in aceeasi ordine, bucle mai scurte); 3 programe noi pentru placa (117 / 52 / 79 de registre, 37 888 / 33 024 / 33 024 octeti partajati); judecat cu aceleasi margini si comparat cuvant cu cuvant cu cel vechi; Cyber-GPU asteapta 6 / 6 seturi in margine, 6 / 6 identice cu vechii, la atentie-513-b4 ~0,6-1,2 / ~0,7-1,1 / ~1,2-2,0 ms pe lansare)\n");
    }
    if ln32 {
        text.push_str("\n(lista aleasa de Cyber-GPU: ceruta de lista (--ln-32); #513 ruleaza de doua ori pe acelasi text: intai lipita-ln (implicitul, amprenta de referinta 0x46a07914), apoi lipita-ln-32 (LayerNorm nou + toate inmultirile pe sferturi; nimic nou pentru placa, aceleasi 88 de lansari si cbuf-uri); corect = aceleasi simboluri si abaterea sub 1e-4; timpul pe fel de lansare in ambele, un fel trece doar cu cel putin 50 la mie)\n");
    } else if quarters {
        text.push_str("\n(cursa inmultirilor pe sferturi: ceruta de lista (--sferturi); #513 ruleaza de doua ori pe acelasi text: intai lista lipita (LayerNorm vechi, ca in os-329), apoi lista lipita pe sferturi (programe noi q8_fused32 si q8_matvec32, aceleasi 88 de lansari si cbuf-uri); corect = aceleasi simboluri si abaterea sub 1e-4; un fel de lansare trece pe sferturi doar daca e mai rapid cu cel putin 50 la mie)\n");
    } else if ln_new {
        text.push_str("\n(LayerNorm nou: cerut de lista (--ln-nou); #513 ruleaza de doua ori pe acelasi text cu lista lipita: intai cu LayerNorm vechi, apoi cu layernorm256, comparate: aceleasi simboluri si abaterea sub 1e-4)\n");
    } else if fused {
        text.push_str("\n(P3, lista lipita: cerut de lista; #513 ruleaza de doua ori pe acelasi text: intai lista simpla, apoi cea lipita, comparate bit cu bit)\n");
    } else if plain {
        text.push_str("\n(lista simpla: cerut de lista (--simplu); #513 ca in os-324)\n");
    } else if ln_old {
        text.push_str("\n(lista lipita cu LayerNorm vechi: cerut de lista (--ln-vechi); #513 ca in os-329 ... os-335, amprenta de referinta 0xda9ae084)\n");
    } else if lipita_ln {
        text.push_str("\n(lista lipita-ln: ceruta de lista (--lipita-ln); #513 ca in os-336 ... os-349 (LayerNorm nou, 88 de lansari pe simbol), amprenta de referinta 0x46a07914)\n");
    } else {
        text.push_str("\n(lista lipita-ln-32 implicit (LayerNorm nou + toate inmultirile pe sferturi, 88 de lansari pe simbol, nimic nou pentru placa; amprenta de referinta 0x6c8501f0); --lipita-ln = implicitul de pana acum, --ln-32 = amandoua comparate, --ln-vechi = LayerNorm vechi, --simplu = lista simpla)\n");
    }
    // P6-122 (C-158 point 3): #651 only when the list asked for it; when its file is missing, #513 as usual (said in
    // the report and in the result line).
    let mut k651_note = "";
    let big = if k651 {
        match k651_path() {
            Some(path) => {
                text.push_str(&format!("\n(Kronos #651: cerut de lista (--k651); 24 de straturi, {}; aceleasi optiuni de lista ca la #513; #513 ramane implicit)\n", path));
                Some(path)
            }
            None => {
                text.push_str(&format!("\n(Kronos #651: cerut de lista (--k651), dar {} lipseste: rulez #513 ca de obicei)\n", K651));
                k651_note = "#651 LIPSESTE de pe stick (rulat #513); ";
                None
            }
        }
    } else {
        None
    };
    // P6-139: the reset from inside, taken by this test's chain (kronos's or the plain one).
    crate::drivers::gpu_tur::FLR_ARMED.store(again, core::sync::atomic::Ordering::SeqCst);
    // P6-413 (C191-4): the row's run (kronos's program or the plain chain), so an E10 stop can run it once more.
    let run_row = |text: &mut String| -> String {
    if let Some(model) = big.or_else(k513_path) {
        let args651 = big.map(k651_args);
        let args: &[&str] = match &args651 {
            Some(a) => a,
            None => &K513_ARGS,
        };
        let which = if big.is_some() { "#651" } else { "#513" };
        if big.is_none() && model != K513 {
            text.push_str(&format!("\n(#513 de pe discul propriu: {})\n", model));
        }
        text.push_str(&format!("\n-- run {} (lantul cu I9 {}, apoi {} la i14-simbol; DA dat de cheile ciclului)\n", args.join(" "), i9, which));
        *crate::drivers::gpu_tur::KRONOS_I9.lock() = Some(choice);
        crate::drivers::gpu_tur::KRONOS_ARMED.store(true, core::sync::atomic::Ordering::SeqCst);
        let (code, printed) = run_program("/bin/kronos", args);
        // The permission never outlives this one program (as in the shell).
        crate::drivers::gpu_tur::KRONOS_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
        *crate::drivers::gpu_tur::KRONOS_I9.lock() = None;
        text.push_str(&printed);
        text.push_str(&format!("(kronos a iesit cu codul {})\n", code));
        let chain = printed.lines().rev().find(|l| l.contains("rezultat lant:")).map(String::from);
        let board = printed.lines().find(|l| l.contains("kronos: PE PLACA")).map(String::from);
        match (chain, board) {
            (Some(c), Some(b)) => format!("{}; {}", c.trim(), b.trim()),
            (Some(c), None) => format!("{}; {} NU a rulat pe placa (vezi randurile kronos de mai sus)", c.trim(), which),
            (None, _) => String::from("(lantul nu a dat un rezultat; vezi randurile kronos de mai sus)"),
        }
    } else {
        text.push_str(&format!("\n-- gpu lant --i9 {} ({} lipseste: doar lantul)\n", i9, K513));
        let chain = crate::drivers::gpu_tur::chain(None, choice);
        for l in &chain {
            text.push_str(l);
            text.push('\n');
        }
        chain.iter().rev().find(|l| l.contains("rezultat lant:")).cloned().unwrap_or_else(|| String::from("(lantul nu a dat un rezultat)"))
    }
    };
    let mut result = run_row(&mut text);
    // P6-413 (C191-4, E10): GSP-RM started and halted by itself at `i7-citit` (the chain recognized it from its LibOS
    // log). The row after such a stop always worked (os-524 … os-596): the same reset from inside (FLR) and the same
    // chain, once more, inside this row. Nothing new for the card: the writes of an ordinary second test.
    if e10_retry(&result) {
        crate::warn!("ciclu: E10 la i7-citit; o singura reincercare a randului: resetul din interior, apoi lantul");
        text.push_str(&format!("\n-- {}\n", E10_RETRY_LINE));
        crate::drivers::gpu_tur::FLR_ARMED.store(true, core::sync::atomic::Ordering::SeqCst);
        let second = run_row(&mut text);
        result = e10_retried(&result, &second);
    }
    let result = result;
    // P6-139: never left armed when the program stopped before its chain.
    crate::drivers::gpu_tur::FLR_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::BOOST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::DIET_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::RUSD_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::RUSD_EARLY.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::FUSED_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::LN_NEW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::LN_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::QUARTERS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::LN32_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::LN32_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::P8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::P8_S8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::BARRIER_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::BARRIER_WIDE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::COLSUM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::GOLDEN_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC128_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_PF_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_V9_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC128_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_ONLY_DW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_DIAG_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::PROBA_D3H_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_S8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_S8V9_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_F16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_TC_F16_DXDW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::Q8_S2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_S8_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::MM_S8_D3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::GAP_PROBE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_golden::BOOST_DURATION_S.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TILE2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TILE3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TILE4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC0_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC0_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_TC_64K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ATTN_FWD_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::RAM_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ADAM_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::STATE_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::P_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_BATCH.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_STEPS.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_GROUP_NORMS.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_LR_KRONOS.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_LR_PER_STEP.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_START_PACKAGE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MICRO_DISTINCT.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MICRO_N.store(2, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SCREEN_AB.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_WINDOWS_PACKAGE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_PATCH_ROW.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_PATCH_END_PROBE_S.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_NO_ACC.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ACT_SHARED.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_LN_SHARED.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_WINDOW_LOSSES.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SHARED_ZONES.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_WEIGHTS_ONCE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DEAD_ZONES_OUT.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_P_FOLDED.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_GROW16.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_GROW24.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_NONFINITE_WHERE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SCALE.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FROM_ASIDE.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SCALE_GUARD.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_GUARD_GROW_AFTER.store(0, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_REAL_DATA_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::STEP_BOOST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::Q8_S2_BOOST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::Q8_S2_REVERSE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SM_STEP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MIXED_FAST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_VIA_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_SLOTS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V7_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V8_LONG_K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_FWD_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FUSED_BACK_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FAST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V8R_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FWD_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FUSED_RES_FWD_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_TAIL_PF_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_V9_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_STEP_100K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_TIER_WIDE_NT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DW_V9_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DW_WIDE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_DW_FILLED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_NT_FILLED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_DW_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_X16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_O16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_XR_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_XR3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_V2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_V2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_V3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_RCM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_DY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_PF_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_WQ_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_WQA_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_CST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_CSW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_LNS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_PP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_WSU_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_WSF_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_RW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_ACCUM2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_F1_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_H16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_ATTN_FA_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::BOARD_SYNTH_BATCHES_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_MM_MODEL_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::DIET2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ARGMAX_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::ARGMAX_TOP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::BATCH_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TOKEN32_V2C_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    crate::drivers::gpu_tur::TOKEN32_V3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
    // P6-240: the `token32` verdict too.
    let result = if token32 {
        let verdict = text.lines().rev().find(|l| l.contains("token32 (o lansare pe simbol)")).map_or("token32: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-243: the `token32_v2` verdict too.
    let result = if token32 && token32_v2 {
        let verdict = text.lines().rev().find(|l| l.contains("token32_v2 (o lansare pe simbol)")).map_or("token32_v2: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-255: the `token32_v2c` verdict too.
    let result = if token32 && token32_v2 && token32_v2c {
        let verdict = text.lines().rev().find(|l| l.contains("token32_v2c (o lansare pe simbol)")).map_or("token32_v2c: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-257: the `token32_v3` verdict too.
    let result = if token32 && token32_v2 && token32_v3 {
        let verdict = text.lines().rev().find(|l| l.contains("token32_v3 (o lansare pe simbol)")).map_or("token32_v3: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-126: the verdict of the argmax without the copy next to the chain's in the answer.
    let result = if argmax_top {
        let verdict = text.lines().rev().find(|l| l.contains("argmax fara copie (simbolul ales pe placa)")).map_or("argmax fara copie: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-145: the batch's verdict too.
    let result = if batch {
        let verdict = text.lines().rev().find(|l| l.contains("lot (simbolul ramane pe placa)")).map_or("lot: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-123: the argmax trial's verdict next to the chain's in the answer.
    let result = if argmax {
        let verdict = text.lines().rev().find(|l| l.contains("argmax pe placa (proba")).map_or("argmax pe placa: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-117: P8's verdict next to the chain's in the answer (the rows themselves are in the report above).
    let result = if p8 {
        let verdict = text.lines().rev().find(|l| l.contains("P8 (mma16): ")).map_or("P8: niciun rezultat (vezi raportul)", |l| l.trim());
        // P6-125: the adder model's bit-for-bit count, when the probe got that far.
        match text.lines().rev().find(|l| l.contains("P8 model ga104")) {
            Some(fit) => format!("{}; {}; {}", result, verdict, fit.trim()),
            None => format!("{}; {}", result, verdict),
        }
    } else {
        result
    };
    // P6-200: `mma16_s8`'s verdict too.
    let result = if p8 && p8_s8 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mma16_s8: ")).map_or("proba mma16_s8: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-218: the grid-barrier probe's verdict too.
    let result = if barrier {
        let verdict = text.lines().rev().find(|l| l.contains("proba barierei: ")).map_or("proba barierei: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-134: the `colsum` probe's verdict next to the chain's in the answer.
    let result = if colsum {
        let verdict = text.lines().rev().find(|l| l.contains("colsum (primul program inapoi): ")).map_or("colsum: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-136: the small golden step's verdict next to the chain's in the answer.
    let result = if golden {
        let verdict = text
            .lines()
            .rev()
            .find(|l| l.contains("pasul de aur mic pe placa: ") && (l.contains("TRECE") || l.contains("NU A TERMINAT") || l.contains("NU A RULAT") || l.contains("oprit")))
            .map_or("pasul de aur mic: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-137: the `mm_tc` probe's verdict next to the chain's in the answer.
    let result = if mm_tc {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc: ")).map_or("proba mm_tc: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-284: `mm_s8`'s verdict too.
    let result = if mm_tc && mm_tc_s8 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_s8: ")).map_or("proba mm_s8: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-290: `mm_tc_v10`'s verdict too.
    let result = if mm_tc && mm_tc_f16 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v10: ")).map_or("proba mm_tc_v10: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-294: `mm_tc_v10_dxdw`'s verdict too.
    let result = if mm_tc && mm_tc_f16_dxdw {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v10_dxdw: ")).map_or("proba mm_tc_v10_dxdw: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-297: the short 8-bit row's verdict too.
    let result = if mm_tc && q8_s2 {
        let verdict = text.lines().rev().find(|l| l.contains("proba q8_s2: ")).map_or("proba q8_s2: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-336: the split probe's verdict too.
    let result = if mm_tc && mm_s8_split {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_s8_desparte: ")).map_or("proba mm_s8_desparte: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-286: `mm_s8_v9`'s verdict too.
    let result = if mm_tc && mm_tc_s8v9 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_s8_v9: ")).map_or("proba mm_s8_v9: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-197: `mm_tc128`'s verdict too.
    let result = if mm_tc && mm_tc128 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc128: ")).map_or("proba mm_tc128: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-207: `mm_tc_pf`'s verdict too.
    let result = if mm_tc && mm_tc_pf {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_pf: ")).map_or("proba mm_tc_pf: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-210: `mm_tc_v4`'s verdict too.
    let result = if mm_tc && mm_tc_v4 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v4: ")).map_or("proba mm_tc_v4: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-242: `mm_tc_v5`'s verdict too.
    let result = if mm_tc && mm_tc_v5 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v5: ")).map_or("proba mm_tc_v5: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-246: `mm_tc_v6`'s verdict too.
    let result = if mm_tc && mm_tc_v6 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v6: ")).map_or("proba mm_tc_v6: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-248: `mm_tc_v7`'s verdict too.
    let result = if mm_tc && mm_tc_v7 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc_v7: ")).map_or("proba mm_tc_v7: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-212: `mm_tc128_v4`'s verdict too.
    let result = if mm_tc && mm_tc128_v4 {
        let verdict = text.lines().rev().find(|l| l.contains("proba mm_tc128_v4: ")).map_or("proba mm_tc128_v4: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-214: every verdict at the 64 KiB step too (`proba <program>@64k: …`).
    let result = if mm_tc && mm_tc_64k {
        let v: Vec<&str> = text.lines().filter(|l| l.contains("@64k: ") && l.contains("proba mm_tc")).map(|l| l.trim()).collect();
        if v.is_empty() {
            format!("{}; proba mm_tc@64k: niciun rezultat (vezi raportul)", result)
        } else {
            format!("{}; {}", result, v.join("; "))
        }
    } else {
        result
    };
    // P6-141: the tiled attention probe's verdict next to the chain's in the answer.
    let result = if attn_tile {
        let verdict = text.lines().rev().find(|l| l.contains("proba atentiei pe placi: ")).map_or("proba atentiei pe placi: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-149: the new chain's verdict too.
    let result = if attn_tile2 {
        let verdict = text.lines().rev().find(|l| l.contains("atentie2 (vechi langa nou): ")).map_or("atentie2: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-160: and the third's.
    let result = if attn_tile3 {
        let verdict = text.lines().rev().find(|l| l.contains("atentie3 (vechi langa nou): ")).map_or("atentie3: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-168: and the fourth's.
    let result = if attn_tile4 {
        let verdict = text.lines().rev().find(|l| l.contains("atentie4 (vechi langa nou): ")).map_or("atentie4: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-227: and the tensor-core programs'.
    let result = if attn_tc {
        let verdict = text.lines().rev().find(|l| l.contains("atentie-tc (vechi langa nou): ")).map_or("atentie-tc: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-262: and `attn_fwd_tc`'s.
    let result = if attn_fwd_tc {
        let verdict = text.lines().rev().find(|l| l.contains("atentie-fwd-tc (vechi langa nou, ")).map_or("atentie-fwd-tc: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-161: the RAM ↔ VRAM probe's verdict.
    let result = if ram_vram {
        let verdict = text.lines().rev().find(|l| l.contains("proba RAM <-> VRAM: ")).map_or("proba RAM <-> VRAM: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-163: the m, v in RAM step's verdict.
    let result = if adam_ram {
        let verdict = text.lines().rev().find(|l| l.contains("AdamW cu m, v in RAM: ")).map_or("AdamW cu m, v in RAM: niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-589: the state-in-RAM probe's verdict.
    let result = if state_ram {
        let verdict = text.lines().rev().find(|l| l.contains("starea de antrenare in RAM (M-1): ") && (l.contains("TRECE") || l.contains("NU A") || l.contains("oprita"))).map_or("starea de antrenare in RAM (M-1): niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-597: the shared-P probe's verdict (M-2).
    let result = if p_only {
        let verdict = text.lines().rev().find(|l| l.contains("P comun (M-2): ") && (l.contains("TRECE") || l.contains("NU A") || l.contains("oprita") || l.contains("NEDECIS"))).map_or("P comun (M-2): niciun rezultat (vezi raportul)", |l| l.trim());
        format!("{}; {}", result, verdict)
    } else {
        result
    };
    // P6-164: the whole training step on the board, its verdict.
    let result = if train_mini {
        format!("{}; {}", result, train_verdicts(&text))
    } else {
        result
    };
    let result = format!("{}{}", k651_note, result);
    // P6-139: the n-th test of the power-on says so in its answer.
    let result = if again { format!("testul pe placa nr. {} in aceasta pornire (cu resetul din interior): {}", nth, result) } else { result };
    // P6-122: the comparisons with os-313 / os-322 are #513's; #651 gets its own block (Cyber-GPU's expected figures).
    if big.is_some() {
        text.push_str(&k651_comparison());
    } else {
        text.push_str(&speed_comparison());
        text.push_str(&diet_comparison(&text));
    }
    if !flr_trial {
        return (text, result);
    }
    // P6-101 (C-152 point 1): the chain a second time in this power-on; it starts with the reset from inside (the
    // `kf` row). Whatever the outcome, there is no third try; the cycle ends as usual.
    text.push_str(&format!("
-- proba FLR (C-152 punctul 1): gpu lant --i9 {} a doua oara, cu resetul din interior la inceput
", i9));
    crate::drivers::gpu_tur::FLR_ARMED.store(true, core::sync::atomic::Ordering::SeqCst);
    let second = crate::drivers::gpu_tur::chain(None, choice);
    crate::drivers::gpu_tur::FLR_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    for l in &second {
        text.push_str(l);
        text.push('\n');
    }
    let kf = second.iter().find(|l| l.contains(": kf ")).map_or("(fara rand kf)", |l| l.as_str());
    let r2 = second.iter().rev().find(|l| l.contains("rezultat lant:")).map_or("(fara rezultat)", |l| l.as_str());
    (text, format!("{}; PROBA FLR: {}; al doilea lant: {}", result, kf.trim(), r2.trim()))
}

/// After the restart: the report of a cycle in progress, the old version back when the cycle itself failed.
fn report(s: &State, body: &str, ms: Option<u64>) {
    crate::hw::tco::end_cycle(); // P6-351 step 6: the watchdog guards the cycle only
    let (reports, _) = raport::hub_paths();
    if fs::kind(reports).is_err() {
        let _ = fs::create(reports, Kind::Dir);
    }
    let path = auto::free_name(&format!("{}/ciclu-{}", reports, auto::date_stamp()));
    let mut out = auto::Report::create(&path);
    out.add(&format!(
        "== ciclu de test din hub: raport Cyber Universe OS ==\ncomanda: {} (ciclu-test {})\nnucleu: cyber-universe {} (cyber-gpu {})\nora: {}\n{}",
        s.id,
        s.tag,
        env!("CARGO_PKG_VERSION"),
        crate::drivers::gpu::CYBER_GPU_REV,
        auto::now_text(),
        body
    ));
    if !crate::net::wait_ready(30_000) {
        crate::warn!("ciclu-test {}: reteaua nu are adresa: raportul ramane pe stick ({})", s.id, path);
        return;
    }
    if s.id == BRIDGE_ID {
        // P6-584: the bridge's update ends in the bridge's journal (Claude reads it there), with the report in the hub.
        crate::net::punte::note_from_list(&format!("actualizeaza {}: {}", s.tag, last_line(body)));
        raport::send_to_hub();
        return;
    }
    if s.row.is_some() {
        // P6-351 step 3: a queue cycle ends with its line in `placa/coada-os-stare.md` (the report goes with the others).
        raport::send_to_hub();
        let sent = super::coada::note_end(&s.id, body);
        crate::info!("ciclu-test {}: capatul in starea cozii: {}", s.id, sent);
        return;
    }
    let o = hubcmd::Order { id: s.id.clone(), command: command_of(s) };
    let sent = hubcmd::send_answer(&o, body, ms);
    crate::info!("ciclu-test {}: raspuns in hub: {}", s.id, sent);
    raport::send_to_hub();
}

/// At boot (before listening): finishes a cycle in progress. Runs on the system thread that then listens.
pub fn resume() {
    let Some(mut s) = read_state() else { return };
    // P6-351 step 4: a queue cycle past its time (the machine was off, or restarted again and again) is not tested late.
    // P6-550: an `actualizare` row runs no test, so being late is no reason to go back to the old version.
    if s.row.as_deref().is_some_and(|r| r != super::coada::UPDATE_ROW) && s.phase != Phase::Update {
        let max = max_min();
        if let Some(min) = too_long(s.started, rtc_secs(), max) {
            clear_state();
            let back = match crate::revenire::return_to_old(STICK, &format!("ciclu-test {}: timp depasit ({} min)", s.tag, min)) {
                Ok(()) => String::from("versiunea veche pusa la loc din boot/vechi/; repornesc in ea"),
                Err(e) => format!("revenirea la versiunea veche NU a mers ({}); raman pe versiunea de acum", e),
            };
            report(&s, &format!("\nCICLU ESUAT: timp depasit ({} min de la inceput, maxim {} min); testul nu porneste, nicio scriere in placa; {}\n", min, max, back), None);
            if back.starts_with("versiunea veche") {
                crate::sched::sleep_ms(1000);
                crate::power::reboot(None);
            }
            return;
        }
    }
    let returned = crate::revenire::returned_from(STICK, &s.tag);
    match decide(Some(s.phase), on_trial(), returned) {
        AtBoot::Nothing => {}
        AtBoot::UpdateCut => {
            clear_state();
            report(&s, "\nCICLU OPRIT: calculatorul a repornit in timpul actualizarii; nicio scriere in placa (actualizeaza isi repara fisierele la rularea urmatoare)\n", None);
        }
        AtBoot::NotConfirmed => {
            clear_state();
            report(&s, &format!("\nCICLU OPRIT: versiunea {} nu a ajuns la confirmare; s-a revenit singur la versiunea veche (boot/revenit.txt); nicio scriere in placa\n", s.tag), None);
        }
        AtBoot::FellDuringTest => {
            clear_state();
            let back = match crate::revenire::return_to_old(STICK, &format!("ciclu-test {}: sistemul a cazut in timpul testului pe placa", s.tag)) {
                Ok(()) => String::from("versiunea veche pusa la loc din boot/vechi/; repornesc in ea"),
                Err(e) => format!("revenirea la versiunea veche NU a mers ({}); raman pe versiunea de acum", e),
            };
            // P6-351 step 6: a restart by the watchdog (the test hung) is named as such in the queue's state.
            let why = if crate::hw::tco::last_reset_by_watchdog() { "paznicul a repornit calculatorul: testul nu a mai scris nimic" } else { "calculatorul a repornit in timpul testului pe placa" };
            report(&s, &format!("\nCICLU ESUAT: {} ({}); {}\n", why, s.tag, back), None);
            if back.starts_with("versiunea veche") {
                crate::sched::sleep_ms(1000);
                crate::power::reboot(None);
            }
        }
        AtBoot::WaitThenTest | AtBoot::Test => {
            // The trial version is tested only once it confirmed (revenire.rs: 60 s); a hang here is then the card's.
            let deadline = crate::time::uptime_ms().unwrap_or(0) + 6 * 60_000;
            while on_trial() {
                if crate::time::uptime_ms().unwrap_or(0) > deadline {
                    return; // revenire.rs restarts the machine; the next boot reports NotConfirmed
                }
                crate::sched::sleep_ms(1000);
            }
            let t0 = crate::time::uptime_ms().unwrap_or(0);
            let text = test(&mut s);
            report(&s, &text, Some(crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0)));
        }
    }
}

/// P6-181 (os-390 / os-392 / os-395 reports: the summary said "niciun rezultat" although the block said TRECE): every
/// verdict row of the training on the board (`antrenare mini pe placa …`, with or without `(arena in VRAM …)` /
/// `(mixt)`, and `antrenare #513 pe placa …`), in order, after `kronos --gpu: `; none = "niciun rezultat".
pub fn train_verdicts(text: &str) -> String {
    let rows: Vec<&str> = text
        .lines()
        .filter_map(|l| {
            let at = l.find("kronos --gpu: antrenare ")?;
            let r = l[at + "kronos --gpu: ".len()..].trim();
            // P6-666 (proba-24, 29 Dec: a row stopped before step 1 was summed up "toti pasii au trecut" / "TRECE"): a
            // training that stopped (`antrenare mini pe placa: oprita: …`) is a verdict row too.
            let ends = [": TRECE (", ": NU TRECE (", ": NU A RULAT", ": NU A TERMINAT", ": oprita: "];
            ends.iter().any(|e| r.contains(e)).then_some(r)
        })
        .collect();
    if rows.is_empty() {
        return String::from("antrenare mini pe placa: niciun rezultat (vezi raportul)");
    }
    rows.join("; ")
}

/// True when a cycle is in progress (the boot thread finishes it before listening).
pub fn in_progress() -> bool {
    fs::kind(&state_path()).is_ok()
}

/// Boot-time self test (`ghpush`): the form, the decision line, the state file and every boot decision.
#[cfg(feature = "test-ghpush")]
pub fn self_test() {
    assert!(is_cycle("ciclu-test os-281") && is_cycle("  ciclu-test") && !is_cycle("gpu lant") && !is_cycle("ciclu-testx os-1"));
    assert!(target("ciclu-test os-281") == Ok((String::from("os-281"), String::from("c135"))), "ciclu: implicit I9 c135 (P6-96)");
    assert!(target("ciclu-test os-307 --i9 c133") == Ok((String::from("os-307"), String::from("c133"))));
    assert!(target("ciclu-test os-307 --i9 os302") == Ok((String::from("os-307"), String::from("os302"))));
    assert!(target("ciclu-test cand-597a") == Ok((String::from("cand-597a"), String::from("c135"))), "ciclu: candidatul TUF (P6-351)");
    for bad in ["ciclu-test", "ciclu-test 281", "ciclu-test os-", "ciclu-test cand-597", "ciclu-test cand-597A", "ciclu-test os-28a", "ciclu-test os-1 DA", "ciclu-test os-1234567", "ciclu-test os-1 --i9", "ciclu-test os-1 --i9 c999", "ciclu-test os-1 --i9 c135 DA"] {
        assert!(target(bad).is_err(), "ciclu: `{}` trebuia refuzat", bad);
    }
    assert!(board_command("test-placa") == Some(Ok(String::from("c135"))));
    // P6-412 (C191-3): `--baza` = the 31 options of the witness's base chain; the short row gives the long row's I9 text.
    {
        const LONG: &str = "--tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8";
        assert!(BASE_CHAIN.len() == 31 && LONG.split(' ').eq(BASE_CHAIN.iter().map(|x| x.trim())), "ciclu: --baza nu e lantul martorului");
        for tail in ["", " --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri", " --pas-atentie-fa --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri", " --pas-atentie-fa --lot-513 12", " --date-reale --viteza-513"] {
            let long = board_command(&format!("test-placa {}{}", LONG, tail));
            assert!(long.as_ref().is_some_and(|r| r.is_ok()), "ciclu: randul lung{} refuzat", tail);
            assert!(board_command(&format!("test-placa --baza{}", tail)) == long, "ciclu: --baza{} != randul lung", tail);
            let long9 = board_command(&format!("test-placa --i9 c133 {}{}", LONG, tail));
            assert!(board_command(&format!("test-placa --i9 c133 --baza{}", tail)) == long9 && long9.is_some_and(|r| r.is_ok()), "ciclu: --i9 c133 --baza{}", tail);
        }
        for bad in ["test-placa --tablou-viteza --baza", "test-placa --baza --baza", "test-placa --baza --tablou-viteza", "test-placa --baza --i9 c133", "test-placa --flr-proba --baza", "test-placa --baza --mm-tc"] {
            assert!(board_command(bad).is_some_and(|r| r.is_err()), "ciclu: {} primit", bad);
        }
        assert!(board_refusal_hint("test-placa --baza --mm-tc").is_some_and(|h| h.contains("--mm-tc")), "ciclu: indiciul pentru --baza --mm-tc");
    }
    // P6-139 (C-158 point 5): the n-th board test of a power-on; refused past the limit or after a board that did not
    // come back; which results block the rest.
    assert!(slot_decision(0, None) == Ok(1) && slot_decision(1, None) == Ok(2) && slot_decision(3, None) == Ok(4));
    assert!(slot_decision(4, None).is_err_and(|w| w.contains("cel mult 4 teste") && w.contains("al 5-lea")));
    assert!(slot_decision(1, Some("x")).is_err_and(|w| w.contains("placa nu a revenit") && w.contains("(x)")));
    assert!(slot_decision(0, Some("x")).is_err());
    assert!(stuck_after("CICLU OPRIT: trebuie pornire rece (Adrian): gpu recupereaza nu a adus placa").is_some());
    assert!(stuck_after("testul pe placa nr. 2 in aceasta pornire (cu resetul din interior): gpu0: rezultat lant: oprit la resetul din interior (x); fara a doua incercare").is_some());
    assert!(stuck_after("testul pe placa nr. 2 in aceasta pornire (cu resetul din interior): gpu0: rezultat lant: toti pasii au trecut").is_none());
    // P6-413 (C191-4): only an E10 stop (recognized by the chain) is run once more; never a Booter refusal, never twice.
    let e10 = "kronos: lant: gpu0: rezultat lant: oprit la i7-citit (1452 scrieri); E10 recunoscut (GSP-RM oprit singur, vezi randul E10 de mai sus); #513 NU a rulat pe placa";
    assert!(e10_retry(e10) && stuck_after(e10).is_none(), "E10: reincercarea");
    assert!(!e10_retry("kronos: lant: gpu0: rezultat lant: oprit la i7-citit (1452 scrieri); #513 NU a rulat pe placa"), "E10: fara semnatura");
    assert!(!e10_retry("gpu0: rezultat lant: oprit la i8-gsp-init (1500 scrieri); E10 recunoscut"), "E10: alt pas");
    let twice = e10_retried(e10, "kronos: lant: gpu0: rezultat lant: toti pasii au trecut (2562 scrieri)");
    assert!(twice.starts_with("kronos: lant: gpu0: rezultat lant: toti pasii au trecut") && twice.contains("E10 la prima incercare") && !e10_retry(&twice));
    assert!(!e10_retry(&e10_retried(e10, e10)), "E10: a treia incercare");
    assert!(stuck_after("CICLU OPRIT: procesorul e prea cald").is_none() && stuck_after("gpu0: rezultat lant: oprit la I9").is_none());
    assert!(board_command("test-placa --i9 c125") == Some(Ok(String::from("c125"))));
    assert!(board_command("test-placa --i9 x").is_some_and(|r| r.is_err()) && board_command("test-placa DA").is_some_and(|r| r.is_err()));
    assert!(board_command("gpu lant").is_none() && board_command("test-placax").is_none());
    // P6-106: the comparison with os-313 from a journal with the rows (Cyber-GPU's own example: twice as fast).
    let _ = fs::create("/etc/kp-test.txt", Kind::File);
    let rows = "x valoare kp simboluri = 0x00000010\nx valoare kp toate simbol (us) = 0x00002cdc\nx valoare kc copiere VRAM KiB = 0x00010000\nx valoare kc copiere MB/s = 0x0002cc04\n";
    let _ = fs::write("/etc/kp-test.txt", 0, rows.as_bytes());
    crate::drivers::gpu_i6::set_last_journal(Some(String::from("/etc/kp-test.txt")));
    let c = speed_comparison();
    crate::drivers::gpu_i6::set_last_journal(None);
    assert!(c.contains("os-313 22968 -> acum 11484 (500 la mie)") && c.contains("os-313 9165 -> acum 183300 (20000 la mie)") && c.contains("ln1 pe simbol (us, legat de ceasuri): necitit"), "test: comparatia cu os-313: {}", c);
    // P6-107 (C-154): the block "viteza fata de os-322": the diet on, the driver halved, the same worst deviation and
    // tokens = "DA"; another worst deviation = "NU"; a journal without the rows = "necitit".
    let j = "x valoare kt median driver (us) = 0x00000604\nx valoare kt median simbol fara verificare (us) = 0x00000fa0\nx valoare kv simboluri pe secunda x100 (procesor) = 0x00006180\nx valoare kt dieta (0/1) = 0x00000001\nx valoare kt cuvinte VRAM pe simbol (median) = 0x000000d2\nx valoare kt median citirea logit-urilor (us) = 0x00000190\nx valoare kt median argmax (us) = 0x00000014\nx valoare kt abaterea maxima a logit-urilor (f32, biti) = 0x37880000\nx valoare kt amprenta logit-urilor (FNV-1a, toate pozitiile) = 0x1234abcd\n";
    let t = format!("kronos: simboluri generate: {}\n", OS322_TOKENS);
    let d = diet_block("/x", j, &t);
    assert!(d.contains("dieta driverului pornita") && d.contains("os-322 3081 -> acum 1540 (499 la mie)") && d.contains("os-322 5802 -> acum 4000 (689 la mie)"), "test: dieta: {}", d);
    assert!(d.contains("cu driverul: os-322 94.84 -> acum 249.60") && d.contains("(median): 210;") && d.contains("400 us, argmax 20 us"), "test: dieta: {}", d);
    assert!(d.contains("bit cu bit cu os-322? DA") && d.contains("0x1234abcd"), "test: dieta: {}", d);
    let d = diet_block("/x", &j.replace("0x37880000", "0x37880001"), &t);
    assert!(d.contains("bit cu bit cu os-322? NU: abaterea maxima 0x37880001") && d.contains("simbolurile aceleasi"), "test: dieta NU: {}", d);
    let d = diet_block("/x", &j.replace("0x37880000", "0x37880000"), "kronos: simboluri generate: [1]\n");
    assert!(d.contains("simbolurile DIFERITE"), "test: dieta simboluri: {}", d);
    let d = diet_block("/x", "", "");
    assert!(d.contains("dieta driverului necitita") && d.contains("driverul pe simbol (us, kt median driver): necitit") && d.contains("os-322? necitit"), "test: dieta gol: {}", d);
    // P6-181: the training verdicts in the summary (the rows of os-390 / os-395, with the cycle's prefix).
    let rep = "kronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (arena in VRAM): pasul 1: pierderea 9.7404 (oracolul 9.7404)\nkronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul)\nkronos: lant: gpu0: kronos --gpu: antrenare #513 pe placa (arena in VRAM): NU TRECE (vezi randurile de mai sus)\n";
    let v = train_verdicts(rep);
    assert!(v == "antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul); antrenare #513 pe placa (arena in VRAM): NU TRECE (vezi randurile de mai sus)", "test: verdictele antrenarii: {}", v);
    assert!(train_verdicts("kronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (mixt): NU A RULAT: x; nimic trimis\n") == "antrenare mini pe placa (mixt): NU A RULAT: x; nimic trimis");
    // P6-666: the proba-24 stop (29 Dec) is in the summary, after the oracle's TRECE.
    let p24 = "kronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul)\nkronos: lant: gpu0: kronos --gpu: antrenare mini pe placa: oprita: argument invalid: antrenare-513: NU A RULAT: comenzile unui pas nu incap in zona de comenzi (P6-307); nimic trimis\n";
    let v24 = train_verdicts(p24);
    assert!(v24.ends_with("antrenare mini pe placa: oprita: argument invalid: antrenare-513: NU A RULAT: comenzile unui pas nu incap in zona de comenzi (P6-307); nimic trimis") && v24.starts_with("antrenare mini pe placa (arena in VRAM): TRECE"), "test: verdictele antrenarii (P6-666): {}", v24);
    assert!(train_verdicts("x antrenare mini pe placa: pasul 1\n").contains("niciun rezultat"));
    // P6-673 (§3a e25-revizie-motor): #513's own stop under #513's label is a verdict row too, after the mini run's TRECE.
    let s3a = "kronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul)\nkronos: lant: gpu0: kronos --gpu: antrenare #513 pe placa: oprita: timeout dupa 2000000 us (eroarea antrenarii #513; antrenarea mini a trecut mai sus)\n";
    let v3a = train_verdicts(s3a);
    assert!(v3a.starts_with("antrenare mini pe placa (arena in VRAM): TRECE") && v3a.ends_with("; antrenare #513 pe placa: oprita: timeout dupa 2000000 us (eroarea antrenarii #513; antrenarea mini a trecut mai sus)"), "test: verdictele antrenarii (P6-673): {}", v3a);
    // P6-669 (RO60-1, e25-revizie-os T60): a #513 row refused before step 1 now has its verdict row after the refusal.
    let refused = "kronos: lant: gpu0: kronos --gpu: antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul)\nkronos: lant: gpu0: kronos --gpu: antrenare #513 pe placa (arena in VRAM): punctele de control (Z4-2): REFUZAT inainte de primul pas: pe disc sunt 1 MiB liberi; nimic trimis la placa\nkronos: lant: gpu0: kronos --gpu: antrenare #513 pe placa: NU A RULAT: refuzat inainte de primul pas (vezi randul de mai sus); nimic trimis\n";
    let vr = train_verdicts(refused);
    assert!(vr.ends_with("; antrenare #513 pe placa: NU A RULAT: refuzat inainte de primul pas (vezi randul de mai sus); nimic trimis"), "test: verdictele antrenarii (RO60-1): {}", vr);
    // P6-101: the FLR trial form.
    assert!(board_command("test-placa --flr-proba") == Some(Ok(String::from("c135 --flr-proba"))));
    assert!(board_command("test-placa --i9 c133 --flr-proba") == Some(Ok(String::from("c133 --flr-proba"))));
    assert!(board_command("test-placa --flr-proba --i9 c133").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou") == Some(Ok(String::from("c135 --tablou"))));
    assert!(board_command("test-placa --i9 c133 --flr-proba --tablou") == Some(Ok(String::from("c133 --flr-proba --tablou"))));
    assert!(board_command("test-placa --tablou --flr-proba").is_some_and(|r| r.is_err()));
    // P6-142: `--tablou-viteza` in place of `--tablou` (not both), before the list options.
    assert!(board_command("test-placa --tablou-viteza") == Some(Ok(String::from("c135 --tablou-viteza"))));
    assert!(board_command("test-placa --flr-proba --tablou-viteza --k651 --argmax-fara-copie --dieta2") == Some(Ok(String::from("c135 --flr-proba --tablou-viteza --k651 --argmax-fara-copie --dieta2"))));
    assert!(board_command("test-placa --tablou --tablou-viteza").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --tablou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit --tablou-viteza").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit") == Some(Ok(String::from("c135 --lipit"))));
    assert!(board_command("test-placa --i9 c133 --flr-proba --tablou --lipit") == Some(Ok(String::from("c133 --flr-proba --tablou --lipit"))));
    assert!(board_command("test-placa --tablou --lipit") == Some(Ok(String::from("c135 --tablou --lipit"))));
    assert!(board_command("test-placa --lipit --tablou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit --lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou --simplu") == Some(Ok(String::from("c135 --tablou --simplu"))));
    assert!(board_command("test-placa --lipit --simplu").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --simplu --lipit").is_some_and(|r| r.is_err()));
    // P6-114: `--ln-nou` last, alone among the three list choices.
    assert!(board_command("test-placa --ln-nou") == Some(Ok(String::from("c135 --ln-nou"))));
    assert!(board_command("test-placa --i9 c133 --flr-proba --tablou --ln-nou") == Some(Ok(String::from("c133 --flr-proba --tablou --ln-nou"))));
    assert!(board_command("test-placa --lipit --ln-nou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --simplu --ln-nou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-nou --tablou").is_some_and(|r| r.is_err()));
    // P6-117: `--p8` last, alone or after any other option.
    assert!(board_command("test-placa --p8") == Some(Ok(String::from("c135 --p8"))));
    assert!(board_command("test-placa --ln-nou --p8") == Some(Ok(String::from("c135 --ln-nou --p8"))));
    assert!(board_command("test-placa --i9 c133 --flr-proba --tablou --lipit --p8") == Some(Ok(String::from("c133 --flr-proba --tablou --lipit --p8"))));
    assert!(board_command("test-placa --p8 --tablou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --p8 --p8").is_some_and(|r| r.is_err()));
    // P6-200: `--p8-s8` only right after `--p8`.
    assert!(board_command("test-placa --p8 --p8-s8") == Some(Ok(String::from("c135 --p8 --p8-s8"))));
    assert!(board_command("test-placa --tablou --p8 --p8-s8 --colsum") == Some(Ok(String::from("c135 --tablou --p8 --p8-s8 --colsum"))));
    assert!(board_command("test-placa --p8-s8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --p8-s8 --p8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --dieta2 --p8-s8").is_some_and(|r| r.is_err()));
    // P6-218: `--bariera` after `--p8` / `--p8-s8`, before `--colsum`.
    assert!(board_command("test-placa --bariera") == Some(Ok(String::from("c135 --bariera"))));
    assert!(board_command("test-placa --p8 --p8-s8 --bariera --colsum") == Some(Ok(String::from("c135 --p8 --p8-s8 --bariera --colsum"))));
    assert!(board_command("test-placa --colsum --bariera").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --bariera --p8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --bariera --bariera").is_some_and(|r| r.is_err()));
    // P6-240: `--token32` after `--lot`, before `--p8`.
    assert!(board_command("test-placa --token32") == Some(Ok(String::from("c135 --token32"))));
    assert!(board_command("test-placa --argmax-fara-copie --lot --token32 --p8") == Some(Ok(String::from("c135 --argmax-fara-copie --lot --token32 --p8"))));
    assert!(board_command("test-placa --p8 --token32").is_some_and(|r| r.is_err()));
    // P6-243: `token32_v2` only right after `token32`.
    assert!(board_command("test-placa --token32 --token32-v2") == Some(Ok(String::from("c135 --token32 --token32-v2"))));
    assert!(board_command("test-placa --tablou-viteza --token32 --token32-v2 --p8").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --token32-v2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32-v2 --token32").is_some_and(|r| r.is_err()));
    // P6-255: `token32_v2c` only right after `token32_v2`.
    assert!(board_command("test-placa --tablou-viteza --token32 --token32-v2 --token32-v2c") == Some(Ok(String::from("c135 --tablou-viteza --token32 --token32-v2 --token32-v2c"))));
    assert!(board_command("test-placa --token32 --token32-v2c").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32-v2c").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32 --token32-v2c --token32-v2").is_some_and(|r| r.is_err()));
    // P6-257: `token32_v3` only right after `token32_v2` (not with `token32_v2c`).
    assert!(board_command("test-placa --tablou-viteza --token32 --token32-v2 --token32-v3") == Some(Ok(String::from("c135 --tablou-viteza --token32 --token32-v2 --token32-v3"))));
    assert!(board_command("test-placa --token32 --token32-v3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32-v3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32 --token32-v2 --token32-v2c --token32-v3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --token32 --token32-v2 --token32-v3 --token32-v2c").is_some_and(|r| r.is_err()));
    // P6-232: the wide barrier probe, alone or right after `--bariera`, before `--colsum`.
    assert!(board_command("test-placa --bariera-larga") == Some(Ok(String::from("c135 --bariera-larga"))));
    assert!(board_command("test-placa --bariera --bariera-larga --colsum") == Some(Ok(String::from("c135 --bariera --bariera-larga --colsum"))));
    assert!(board_command("test-placa --bariera-larga --bariera").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --colsum --bariera-larga").is_some_and(|r| r.is_err()));
    // P6-134: `--colsum` last, alone or after any other option (`--p8` included).
    assert!(board_command("test-placa --colsum") == Some(Ok(String::from("c135 --colsum"))));
    assert!(board_command("test-placa --tablou --p8 --colsum") == Some(Ok(String::from("c135 --tablou --p8 --colsum"))));
    assert!(board_command("test-placa --tablou --ln-32 --k651 --argmax-placa --dieta2 --p8 --colsum") == Some(Ok(String::from("c135 --tablou --ln-32 --k651 --argmax-placa --dieta2 --p8 --colsum"))));
    assert!(board_command("test-placa --colsum --p8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --colsum --colsum").is_some_and(|r| r.is_err()));
    // P6-136: `--pas-aur` last, alone or after any other option (`--colsum` included).
    assert!(board_command("test-placa --pas-aur") == Some(Ok(String::from("c135 --pas-aur"))));
    assert!(board_command("test-placa --colsum --pas-aur") == Some(Ok(String::from("c135 --colsum --pas-aur"))));
    assert!(board_command("test-placa --tablou --p8 --colsum --pas-aur") == Some(Ok(String::from("c135 --tablou --p8 --colsum --pas-aur"))));
    assert!(board_command("test-placa --pas-aur --colsum").is_some_and(|r| r.is_err()));
    // P6-137: `--mm-tc` last, alone or after any other option (`--pas-aur` included).
    assert!(board_command("test-placa --mm-tc") == Some(Ok(String::from("c135 --mm-tc"))));
    assert!(board_command("test-placa --pas-aur --mm-tc") == Some(Ok(String::from("c135 --pas-aur --mm-tc"))));
    assert!(board_command("test-placa --tablou --p8 --colsum --pas-aur --mm-tc") == Some(Ok(String::from("c135 --tablou --p8 --colsum --pas-aur --mm-tc"))));
    assert!(board_command("test-placa --mm-tc --pas-aur").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc").is_some_and(|r| r.is_err()));
    // P6-197: `--mm-tc128` only right after `--mm-tc`.
    assert!(board_command("test-placa --mm-tc --mm-tc128") == Some(Ok(String::from("c135 --mm-tc --mm-tc128"))));
    assert!(board_command("test-placa --mm-tc --mm-tc128 --atentie-placi") == Some(Ok(String::from("c135 --mm-tc --mm-tc128 --atentie-placi"))));
    assert!(board_command("test-placa --mm-tc128").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-aur --mm-tc128").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc128 --mm-tc").is_some_and(|r| r.is_err()));
    // P6-207: `--mm-tc-pf` only right after `--mm-tc`, not with `--mm-tc128`.
    assert!(board_command("test-placa --mm-tc --mm-tc-pf") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --atentie-placi") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --atentie-placi"))));
    assert!(board_command("test-placa --mm-tc-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc128 --mm-tc-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc-pf --mm-tc").is_some_and(|r| r.is_err()));
    // P6-210: `--mm-tc-v4` right after `--mm-tc` or `--mm-tc-pf`, not with `--mm-tc128`, not alone.
    assert!(board_command("test-placa --mm-tc --mm-tc-v4") == Some(Ok(String::from("c135 --mm-tc --mm-tc-v4"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v4") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --mm-tc-v4"))));
    assert!(board_command("test-placa --mm-tc-v4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc128 --mm-tc-v4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-pf").is_some_and(|r| r.is_err()));
    // P6-212: `mm_tc128_v4` last, right after `mm_tc`, `mm_tc_pf` or `mm_tc_v4`.
    assert!(board_command("test-placa --mm-tc --mm-tc128-v4") == Some(Ok(String::from("c135 --mm-tc --mm-tc128-v4"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc128-v4") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc128-v4"))));
    assert!(board_command("test-placa --mm-tc128-v4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc128 --mm-tc128-v4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc128-v4 --mm-tc-v4").is_some_and(|r| r.is_err()));
    // P6-242: `mm_tc_v5` only right after `mm_tc_v4`, before `mm_tc128_v4` / `--mm-tc-64k`.
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc-v5 --mm-tc128-v4 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc-v5 --mm-tc128-v4 --mm-tc-64k"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v5").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v5").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v5 --mm-tc-v4").is_some_and(|r| r.is_err()));
    // P6-246: `mm_tc_v6` only right after `mm_tc_v5`, before `mm_tc128_v4` / `--mm-tc-64k`.
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-64k"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc128-v4 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v6").is_some_and(|r| r.is_err()));
    // P6-251 (P2zzm): v6 right after `mm_tc` too (the row without v5); still not after v4 alone, nor before v5.
    assert!(board_command("test-placa --mm-tc --mm-tc-v6") == Some(Ok(String::from("c135 --mm-tc --mm-tc-v6"))));
    // P6-251: the P2zzm row with the request held 1 800 s; `--viteza-1800` right after `--tablou-viteza` (or first), once.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw"))));
    assert!(board_command("test-placa --i9 c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --viteza-1800 --mm-tc --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --viteza-1800 --tablou-viteza --mm-tc --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --viteza-1800 --mm-tc --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --viteza-1800").is_some_and(|r| r.is_err()));
    // P6-253: Adrian's 1 800 s only for the long multiplication trial (`--mm-tc-dxdw` in the row).
    assert!(board_command("test-placa --viteza-1800 --mm-tc") == Some(Err(VITEZA_1800_SCOPE)));
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --antrenare-mini --vram --antrenare-513") == Some(Err(VITEZA_1800_SCOPE)));
    assert!(board_refusal_hint("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6") == Some(String::from(VITEZA_1800_SCOPE)));
    assert!(board_refusal_hint("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw").is_none());
    assert!(board_refusal_hint("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw").is_some_and(|h| h.contains("--mm-tc-v7")));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v6 --mm-tc-v5").is_some_and(|r| r.is_err()));
    // P6-248: `mm_tc_v7` only right after `mm_tc_v6`, before `mm_tc128_v4` / `--mm-tc-64k` (and `--mm-tc-dxdw` after it).
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-64k"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc128-v4 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v7").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v7").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v7 --mm-tc-v6").is_some_and(|r| r.is_err()));
    // P6-258 (P3a): `--mm-tc-v8` only right after `--mm-tc-v7`; the note's row without v6 stays refused (v7 needs v6).
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-64k --mm-tc-dxdw") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-64k --mm-tc-dxdw"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc128-v4 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v7 --mm-tc-v8 --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v8 --mm-tc-v7").is_some_and(|r| r.is_err()));
    // P6-263 (P3d): `--mm-tc-v8r` only right after `--mm-tc-v8`; the note's row without v6 stays refused (v7 needs v6).
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc128-v4 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8r").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8r --mm-tc-v8").is_some_and(|r| r.is_err()));
    // P6-270 (C-168 p.3, P3f): the companions only at 64 KiB, right after `--mm-tc-64k` or `--mm-tc-dxdw`; the note's row is taken.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-64k") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-64k --mm-tc-doar-64k").is_some_and(|r| r.is_ok()));
    // P6-274 (P3h): `--mm-tc-v9` only right after `--mm-tc-v8r`; the note's row without v6 / v7 stays refused (v8 needs v7).
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-64k") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc128-v4 --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v9 --mm-tc-v8r").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-doar-64k").is_some_and(|r| r.is_err()));
    // P6-277 (C-168 p.3, P3j): `--mm-tc-100k` only right after `--mm-tc-64k` and only with `--mm-tc-v9`; the board row is taken.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-100k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-100k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-dxdw --mm-tc-100k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-doar-64k").is_some_and(|r| r.is_ok()));
    // P6-284 (C-169 I2): `--mm-tc-s8` last of the mm_tc options, only with `--mm-tc`; the board row is taken.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-s8") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-s8"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-s8") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-s8"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-dw --mm-tc-s8").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc-s8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-s8 --mm-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-s8 --atentie-placi").is_some_and(|r| r.is_ok()));
    assert!(crate::drivers::gpu_i14::mm_s8_self_test());
    // P6-286 (C-169 I3): `--mm-tc-s8-v9` after `--mm-tc-s8`, only with `--mm-tc`; the board row is taken.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-doar-dw --mm-tc-s8 --mm-tc-s8-v9").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-s8-v9") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-s8-v9"))));
    assert!(board_command("test-placa --mm-tc-s8-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-s8-v9 --mm-tc-s8").is_some_and(|r| r.is_err()));
    assert!(crate::drivers::gpu_i14::mm_s8_v9_self_test());
    // P6-290 (C-168 v10 F2): `--mm-tc-f16` after `--mm-tc-s8-v9`, only with `--mm-tc`; the short row is taken.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-f16") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-f16"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-s8 --mm-tc-s8-v9 --mm-tc-f16").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc-f16").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-f16 --mm-tc-s8-v9").is_some_and(|r| r.is_err()));
    assert!(crate::drivers::gpu_i14::mm_tc_v10_self_test());
    // P6-294 (C-168 v10 F4a): `--mm-tc-f16-dxdw` after `--mm-tc-f16`, only with `--mm-tc`; the short row is taken.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-f16-dxdw") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-f16-dxdw"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-f16 --mm-tc-f16-dxdw").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc-f16-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-f16-dxdw --mm-tc-f16").is_some_and(|r| r.is_err()));
    assert!(crate::drivers::gpu_i14::mm_tc_v10_dxdw_self_test());
    // P6-297 (C-169 S2): `--q8-s2` after `--mm-tc-f16-dxdw`, only with `--mm-tc`; the short row is taken.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --q8-s2"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-f16-dxdw --q8-s2").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --q8-s2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --q8-s2 --mm-tc-f16-dxdw").is_some_and(|r| r.is_err()));
    // P6-336 (C-169 §63): `--mm-s8-desparte` last of the mm_tc options, only with `--mm-tc`; the board row is taken.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-s8-desparte") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-s8-desparte"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2 --q8-s2-viteza --mm-s8-desparte").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-s8-desparte").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-s8-desparte --q8-s2").is_some_and(|r| r.is_err()));
    // P6-340 (C-169 §70): `--mm-s8-d3` only right after `--mm-s8-desparte`.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-s8-desparte --mm-s8-d3") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-s8-desparte --mm-s8-d3"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-s8-d3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-s8-d3 --mm-s8-desparte").is_some_and(|r| r.is_err()));
    // P6-298: `--q8-s2-viteza` only right after `--q8-s2`, with `--tablou-viteza`.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2 --q8-s2-viteza") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --q8-s2 --q8-s2-viteza"))));
    assert!(board_command("test-placa --mm-tc --q8-s2 --q8-s2-viteza").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2-viteza").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --mm-tc --q8-s2 --q8-s2-viteza").is_some_and(|h| h.contains("--tablou-viteza")));
    // P6-299: `--q8-s2-invers` right after `--q8-s2` or `--q8-s2-viteza`.
    assert!(board_command("test-placa --mm-tc --q8-s2 --q8-s2-invers") == Some(Ok(String::from("c135 --mm-tc --q8-s2 --q8-s2-invers"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2 --q8-s2-viteza --q8-s2-invers") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --q8-s2 --q8-s2-viteza --q8-s2-invers"))));
    assert!(board_command("test-placa --mm-tc --q8-s2-invers").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --q8-s2 --q8-s2-invers --q8-s2-viteza").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --mm-tc --q8-s2-invers").is_some_and(|h| h.contains("--q8-s2-invers")));
    assert!(crate::drivers::gpu_i14::q8_s2_self_test());
    // P6-279 (C-168 p.3): the short dW row and the diagnostic row (note P3l) are taken; their rules hold.
    assert!(board_command("test-placa --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-doar-dw") == Some(Ok(String::from("c135 --tablou-viteza --viteza-1800 --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-doar-dw"))));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag --mm-tc-64k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-diag --mm-tc-64k --mm-tc-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag").is_some_and(|r| r.is_err()));
    // P6-347 (C-180 step 1): `--proba-d3h` right after `--mm-tc-64k` / `--mm-tc-100k`, only with `--mm-tc-diag`.
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k --proba-d3h") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k --proba-d3h"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag --mm-tc-64k --proba-d3h").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-v9 --mm-tc-64k --mm-tc-100k --proba-d3h").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag --proba-d3h --mm-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-100k --proba-d3h --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --proba-d3h").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc-diag --mm-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-diag --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-dw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-dw").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-doar-64k --mm-tc-doar-dw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-64k --mm-tc-dxdw --mm-tc-doar-dw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r --mm-tc-64k --mm-tc-doar-dw --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --viteza-1800 --mm-tc --mm-tc-diag --mm-tc-64k") == Some(Err(VITEZA_1800_SCOPE)));
    assert!(board_command("test-placa --mm-tc --mm-tc-v6 --mm-tc-64k --mm-tc-doar-64k --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc-doar-64k").is_some_and(|r| r.is_err()));
    // P6-214: `--mm-tc-64k` right after `mm_tc` or any of its companions.
    assert!(board_command("test-placa --mm-tc --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc-64k"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc128-v4 --mm-tc-64k") == Some(Ok(String::from("c135 --mm-tc --mm-tc-pf --mm-tc-v4 --mm-tc128-v4 --mm-tc-64k"))));
    assert!(board_command("test-placa --mm-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-64k --mm-tc-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-64k --atentie-placi") == Some(Ok(String::from("c135 --mm-tc --mm-tc-64k --atentie-placi"))));
    // P6-141: `--atentie-placi` last, alone or after any other option (`--mm-tc` included).
    assert!(board_command("test-placa --atentie-placi") == Some(Ok(String::from("c135 --atentie-placi"))));
    assert!(board_command("test-placa --mm-tc --atentie-placi") == Some(Ok(String::from("c135 --mm-tc --atentie-placi"))));
    assert!(board_command("test-placa --tablou --pas-aur --mm-tc --atentie-placi") == Some(Ok(String::from("c135 --tablou --pas-aur --mm-tc --atentie-placi"))));
    assert!(board_command("test-placa --atentie-placi --mm-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie-placi").is_some_and(|r| r.is_err()));
    // P6-149: `--atentie2` only right after `--atentie-placi`.
    assert!(board_command("test-placa --atentie-placi --atentie2") == Some(Ok(String::from("c135 --atentie-placi --atentie2"))));
    assert!(board_command("test-placa --mm-tc --atentie-placi --atentie2") == Some(Ok(String::from("c135 --mm-tc --atentie-placi --atentie2"))));
    assert!(board_command("test-placa --atentie2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --atentie2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie2 --atentie-placi").is_some_and(|r| r.is_err()));
    // P6-160: `--atentie3` only right after `--atentie2`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3"))));
    assert!(board_command("test-placa --atentie-placi --atentie3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie3 --atentie2").is_some_and(|r| r.is_err()));
    // P6-168: `--atentie4` only right after `--atentie3`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie4") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie4"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie4").is_some_and(|r| r.is_err()));
    // P6-227: `--atentie-tc` only right after `--atentie3` or `--atentie4`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie4 --atentie-tc") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie4 --atentie-tc"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-tc").is_some_and(|r| r.is_err()));
    // P6-233: v4 / v4pf only right after `--atentie-tc`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc16-v4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --ram-vram"))));
    // P6-234: dS on the tensor cores only right after `--atentie-tc` or `--atentie-tc16-v4`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc0").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0 --atentie-tc16-v4").is_some_and(|r| r.is_err()));
    // P6-235: v4 of the dS only right after `--atentie-tc0`.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0 --atentie-tc0-v4") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0 --atentie-tc0-v4"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0 --atentie-tc0-v4 --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0 --atentie-tc0-v4 --ram-vram"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc0-v4").is_some_and(|r| r.is_err()));
    // P6-238: the 64 KiB step only right after the tensor-core programs or their companions.
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc-64k") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc-64k"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc-64k") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc-64k"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0 --atentie-tc0-v4 --atentie-tc-64k --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc16-v4 --atentie-tc0 --atentie-tc0-v4 --atentie-tc-64k --ram-vram"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc-64k --atentie-tc0").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-64k --atentie-tc-64k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --ram-vram"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie4 --antrenare-mini --mixt") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie4 --antrenare-mini --mixt"))));
    // P6-262: `--atentie-fwd-tc` only in a row with `--atentie3`, after the attention options, before `--ram-vram`.
    assert!(board_command("test-placa --tablou-viteza --atentie-placi --atentie2 --atentie3 --atentie-fwd-tc") == Some(Ok(String::from("c135 --tablou-viteza --atentie-placi --atentie2 --atentie3 --atentie-fwd-tc"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc-64k --atentie-fwd-tc --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --atentie-tc --atentie-tc-64k --atentie-fwd-tc --ram-vram"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie-fwd-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-fwd-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --atentie-fwd-tc --atentie-tc").is_some_and(|r| r.is_err()));
    // P6-161: `--ram-vram` last, alone or after any other option.
    assert!(board_command("test-placa --ram-vram") == Some(Ok(String::from("c135 --ram-vram"))));
    assert!(board_command("test-placa --tablou --ram-vram") == Some(Ok(String::from("c135 --tablou --ram-vram"))));
    assert!(board_command("test-placa --atentie-placi --atentie2 --atentie3 --ram-vram") == Some(Ok(String::from("c135 --atentie-placi --atentie2 --atentie3 --ram-vram"))));
    assert!(board_command("test-placa --ram-vram --mm-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ram-vram --ram-vram").is_some_and(|r| r.is_err()));
    // P6-163: `--adam-ram` only right after `--ram-vram`, last.
    assert!(board_command("test-placa --ram-vram --adam-ram") == Some(Ok(String::from("c135 --ram-vram --adam-ram"))));
    assert!(board_command("test-placa --tablou --ram-vram --adam-ram") == Some(Ok(String::from("c135 --tablou --ram-vram --adam-ram"))));
    assert!(board_command("test-placa --adam-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-aur --adam-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --adam-ram --ram-vram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ram-vram --adam-ram --adam-ram").is_some_and(|r| r.is_err()));
    // P6-589: `--stare-ram` only right after `--ram-vram` or `--adam-ram`.
    assert!(board_command("test-placa --ram-vram --stare-ram") == Some(Ok(String::from("c135 --ram-vram --stare-ram"))));
    assert!(board_command("test-placa --ram-vram --adam-ram --stare-ram") == Some(Ok(String::from("c135 --ram-vram --adam-ram --stare-ram"))));
    assert!(board_command("test-placa --stare-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-aur --stare-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --stare-ram --ram-vram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ram-vram --stare-ram --adam-ram").is_some_and(|r| r.is_err()));
    // P6-597: `--p-comun` likewise, a probe of its own (not with `--stare-ram`).
    assert!(board_command("test-placa --ram-vram --p-comun") == Some(Ok(String::from("c135 --ram-vram --p-comun"))));
    assert!(board_command("test-placa --ram-vram --adam-ram --p-comun") == Some(Ok(String::from("c135 --ram-vram --adam-ram --p-comun"))));
    assert!(board_command("test-placa --p-comun").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ram-vram --stare-ram --p-comun").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ram-vram --p-comun --stare-ram").is_some_and(|r| r.is_err()));
    // P6-164: `--antrenare-mini` last, alone or after anything.
    assert!(board_command("test-placa --antrenare-mini") == Some(Ok(String::from("c135 --antrenare-mini"))));
    assert!(board_command("test-placa --pas-aur --antrenare-mini") == Some(Ok(String::from("c135 --pas-aur --antrenare-mini"))));
    assert!(board_command("test-placa --ram-vram --adam-ram --antrenare-mini") == Some(Ok(String::from("c135 --ram-vram --adam-ram --antrenare-mini"))));
    assert!(board_command("test-placa --antrenare-mini --pas-aur").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --antrenare-mini").is_some_and(|r| r.is_err()));
    // P6-167: `--mixt` only right after `--antrenare-mini`.
    assert!(board_command("test-placa --antrenare-mini --mixt") == Some(Ok(String::from("c135 --antrenare-mini --mixt"))));
    assert!(board_command("test-placa --pas-aur --antrenare-mini --mixt") == Some(Ok(String::from("c135 --pas-aur --antrenare-mini --mixt"))));
    assert!(board_command("test-placa --mixt").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-aur --mixt").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mixt --antrenare-mini").is_some_and(|r| r.is_err()));
    // P6-215: `--mixt-rapid` only right after `--mixt`; `--mixt-513-rapid` only right after `--mixt-513`.
    assert!(board_command("test-placa --antrenare-mini --mixt --mixt-rapid") == Some(Ok(String::from("c135 --antrenare-mini --mixt --mixt-rapid"))));
    assert!(board_command("test-placa --antrenare-mini --mixt-rapid").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt-rapid --mixt").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513-rapid").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt --mixt-513-rapid").is_some_and(|r| r.is_err()));
    // P6-216: `--lot-prin-ram` only right after `--mixt-513-rapid` (before `--lot-513 N`).
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --lot-513 6") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --lot-513 6"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --lot-prin-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --lot-prin-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt --mixt-rapid --lot-prin-ram").is_some_and(|r| r.is_err()));
    // P6-217: `--doua-locuri` only right after `--lot-prin-ram` (before `--lot-513 N`).
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri"))));
    // P6-231: `--atentie-tc16` only right after `--mixt-513-rapid`, `--lot-prin-ram` or `--doua-locuri`, last.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --atentie-tc16").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --lot-prin-ram").is_some_and(|r| r.is_err()));
    // P6-237: `--atentie-v4` only right after `--atentie-tc16`, last.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --lot-513 6") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --lot-513 6"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-v4").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-v4 --atentie-tc16").is_some_and(|h| h.contains("`--atentie-v4` nu poate sta dupa `--mixt-513-rapid`")));
    // P6-247: `--pas-v6` only right after `--pas-v5` (before `--lot-513 N`); `--mm-tc-dxdw` only right after `--mm-tc-64k`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v6 --pas-v5").is_some_and(|r| r.is_err()));
    // P6-271: `--pas-gelu-inainte-lipit` right after `--pas-gelu-lipit` (or `--pas-gelu-lipit --pas-v8r`), last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-gelu-inainte-lipit").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-inainte-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-v8r --pas-gelu-inainte-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-gelu-inainte-lipit --pas-v8r").is_some_and(|r| r.is_err()));
    // P6-282: `--pas-v9-plin` in the same place (right after `--pas-treapta`, instead of `--pas-dw-v9` / `--pas-dw-lat`), last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-plin").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-treapta --pas-v9-plin"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-plin --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust --pas-v9-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-v9-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-v9 --pas-v9-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-plin --pas-dw-lat").is_some_and(|r| r.is_err()));
    // P6-291 (C-170 U1 a): `--viteza-513` last (after `--date-reale`, before `--lot-513 N`), only with #513 and `--tablou-viteza`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --date-reale --viteza-513 --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --date-reale --viteza-513 --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --viteza-513").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --viteza-513 --date-reale").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --viteza-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --viteza-513").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --viteza-513").is_some_and(|h| h.contains("--tablou-viteza")));
    assert!(continuous_boost_found("- 2026-11-30 14:39 · Adrian: viteza maxima continua aprobata (cuvintele lui)"));
    assert!(!continuous_boost_found("## viteza maxima continua aprobata"));
    // P6-425: the decision as DECIZII.md writes it since 8 Dec (numbered, with diacritics) counts; a heading or a
    // sentence that is not a list item does not, nor a numbered item without the phrase.
    assert!(continuous_boost_found("14. Temperatura: în OS paza 80 / 85 / 70 °C rămâne pornită (27 nov); viteza maximă continuă doar cu ceasul termic pornit (30 nov 14:39). La Kronos, paznicul la 83 °C."));
    assert!(!continuous_boost_found("## viteza maximă continuă doar cu ceasul termic pornit"));
    assert!(!continuous_boost_found("Temperatura: viteza maximă continuă doar cu ceasul termic pornit"));
    assert!(!continuous_boost_found("14. Temperatura: în OS paza 80 / 85 / 70 °C rămâne pornită (27 nov)."));
    assert!(!continuous_boost_found("14.viteza maximă continuă doar cu ceasul termic pornit"));
    // P6-301: `--pas-q8` only right after `--pas-v9-nt-plin` (never with `--pas-v10`), `--pas-q8-v2` only right after it.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --date-reale").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v9-nt-plin --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-q8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-v2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-q8").is_some_and(|r| r.is_err()));
    // P6-302: `--pas-q8-v10` only right after `--pas-q8` or `--pas-q8-v2`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-v10 --date-reale").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-q8-v10").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-v10 --pas-q8").is_some_and(|r| r.is_err()));
    // P6-313: the f16 head by default after a bare `--pas-v10`, `-v2` by default after a bare `--pas-q8`; the old witnesses.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v9-nt-plin --pas-v10 --pas-v10-fara-cap --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-cap --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-fara-cap --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-dw").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap-dw --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-cap --pas-v10-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10-fara-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-v10-fara-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v1 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v10").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-v1").is_some_and(|r| r.is_err()));
    assert!(expand_defaults(&["--pas-v10", "--date-reale"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r3", "--pas-v10-opt2", "--date-reale"]);
    // P6-322: `--pas-v10-opt2` by default after a bare `--pas-v10`; the witness `--pas-v10-fara-opt2` keeps it out.
    assert!(expand_defaults(&["--pas-v10", "--pas-v10-fara-opt2", "--date-reale"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r3", "--pas-v10-fara-opt2", "--date-reale"]);
    assert!(expand_defaults(&["--pas-v10", "--pas-v10-opt"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r3", "--pas-v10-opt"]);
    assert!(expand_defaults(&["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16"]);
    // P6-315: `--pas-v10-cap-r` only right after `--pas-v10-cap-o16` (explicit or by default after a bare `--pas-v10`).
    // P6-330: a bare `--pas-v10` gets `xent_r3`; `--pas-v10 --pas-v10-cap-r` is the witness that keeps `xent_r`.
    assert!(expand_defaults(&["--pas-v10", "--pas-v10-cap-r", "--date-reale"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r", "--pas-v10-opt2", "--date-reale"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-r --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r --pas-v10-opt2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10-cap-o16 --pas-v10-cap-r --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-r").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-cap --pas-v10-cap-r").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-o16 --pas-v10-opt --pas-v10-cap-r").is_some_and(|r| r.is_err()));
    assert!(expand_defaults(&["--pas-q8"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax"]);
    // P6-316: `--pas-q8-v10` by default with `--pas-q8 [--pas-q8-v2]`; the old witness `--pas-q8-fara-v10`; F4q `--pas-q8-cap`.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-cap", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v2", "--pas-q8-fara-v10"]) == ["--pas-q8", "--pas-q8-v2", "--pas-q8-fara-v10"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v1"]) == ["--pas-q8", "--pas-q8-v1"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    // P6-319 (note C-157_OS558_q8-cap): `--pas-q8-cap` by default with every `--pas-q8-v10` over `-v2` / `-v3`; the witness
    // `--pas-q8-fara-cap` only right after `--pas-q8-v10`; the v1 witness keeps no default.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-cap", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-fara-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v10"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v1", "--pas-q8-v10"]) == ["--pas-q8", "--pas-q8-v1", "--pas-q8-v10"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v3", "--pas-q8-fara-cap"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-fara-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-fara-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-fara-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-fara-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v3 --pas-q8-fara-cap --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-fara-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-fara-cap").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-fara-cap --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --pas-q8-fara-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-fara-v10 --pas-q8-fara-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-fara-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-q8-fara-cap").is_some_and(|r| r.is_err()));
    // P6-317 (note C-169_S2c_q8-cols-t-v3): `--pas-q8-v3` in place of `-v2`, right after `--pas-q8`; v10 by default.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v3", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v3", "--pas-q8-v10"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax"]);
    // P6-320 (cyber-gpu `c65a349`, notes C-157_OS561_q8-v3 / C-169_S5B_q8-rows-cm): a bare `--pas-q8` gets `-v3`; the
    // old witness `--pas-q8 --pas-q8-fara-v10` stays on `-v2`; `--pas-q8-rcm` last of the 8-bit group, over v2 / v3 only.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-v10"]) == ["--pas-q8", "--pas-q8-v2", "--pas-q8-fara-v10"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-rcm", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-rcm", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-v2", "--pas-q8-rcm"]) == ["--pas-q8", "--pas-q8-v2", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-rcm"]);
    // P6-329: `--pas-q8-wq` at the place of `-rcm` (defaults `-v3 -v10 -cap` before it), `-pf` may follow; never with
    // `-rcm` / `-dy`, never over v1.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-wq", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--date-reale"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-fara-cap --pas-q8-wq").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-rcm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --pas-q8-wq").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-dy").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-wq").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pf --pas-q8-wq").is_some_and(|r| r.is_err()));
    // P6-334: `--pas-q8-wqa` only right after `--pas-q8-wq`; `-pf` may follow; never alone, never before `-wq`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-wqa --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-wq").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-pf --pas-q8-wqa").is_some_and(|r| r.is_err()));
    // P6-335: `-wq` and `--pas-atentie-v5` by default under `--pas-q8` (v5 under `--pas-v10` too); the witnesses
    // `--pas-q8-fara-wq` / `--pas-atentie-fara-v5`; `--pas-q8-cst` in the 8-bit group (before `-pf`).
    // P6-341: `--pas-q8-wqa` by default right after `--pas-q8-wq` (explicit or by default); the witness `--pas-q8-fara-wqa`
    // at its place (only right after `-wq`; never with `-wqa`; `-csw` needs `-wqa`, so never with the witness).
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-wqa"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-fara-wqa"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-wq", "--pas-q8-fara-wqa", "--pas-q8-cst"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-fara-wqa", "--pas-q8-cst"]);
    assert!(expand_defaults(&["--pas-q8", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--date-reale"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-wq --pas-q8-fara-wqa --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --pas-q8-cst --pas-q8-lns --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-fara-wqa --pas-q8-cst --pas-q8-lns --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-wqa --pas-q8-fara-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wq --pas-q8-fara-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --pas-q8-cst --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-wq"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-fara-wq"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-cst"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax"]);
    assert!(expand_defaults(&["--atentie-ds", "--pas-q8", "--pas-atentie-fara-v5"]) == ["--atentie-ds", "--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax", "--pas-atentie-fara-v5"]);
    assert!(expand_defaults(&["--atentie-ds", "--pas-v10", "--pas-atentie-v6"]) == ["--atentie-ds", "--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r3", "--pas-v10-opt2", "--pas-atentie-v6"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wq --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-fara-wq --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wq --pas-atentie-fara-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-fara-wq --pas-atentie-fara-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wq --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-fara-wq --pas-q8-cst --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cap --pas-q8-rcm --pas-q8-cst --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-atentie-fara-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10-opt2 --pas-atentie-fara-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --pas-q8-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pf --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    // P6-340: `--pas-q8-pp` right after any 8-bit option (over `-cst` / `-csw` / `-lns` as the note asks), never with `-pf`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pp --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pp --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pp --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pp --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-lns --pas-q8-pp --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-lns --pas-q8-pf --pas-q8-pp --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --pas-q8-pp").is_some_and(|r| r.is_err()));
    // P6-342: `--pas-q8-wsu` / `--pas-q8-wsf` right after `-cst` / `-csw` / `-lns` / `-pp`, over `-wqa` (explicit or by
    // default); never both, never with `-pf`, never with the witness without `-wqa`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-wsu --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-wsu --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pp --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-wsu --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --pas-q8-cst --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-wsu --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-fara-cst --pas-q8-wsu --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-fara-cst --pas-q8-pmax --pas-q8-wsu --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-fara-cst --pas-q8-fara-pmax --pas-q8-wsu --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --pas-q8-wsf").is_some_and(|r| r.is_err()));
    // P6-343: `--pas-q8-rw` right after any 8-bit option (the bare `--pas-q8` with its defaults, `-cst`, `-wsf`, `-pf`),
    // last of the 8-bit group; never before another 8-bit option, never twice, never without `--pas-q8`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pp --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-rw --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-rw --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --pas-q8-rw").is_some_and(|r| r.is_err()));
    // P6-345: `--pas-q8-pmax` over `-wqa` (by default too), right after `-wqa` / `-cst` / its witness / `-lns` / `-pp`;
    // `-wsu` and `-rw` may follow it; never with `-csw`, `-wsf`, `-pf`, never twice, never without `--pas-q8`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pp --pas-q8-pmax --pas-q8-wsu --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cst --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --pas-q8-cst --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rw --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --pas-q8-pmax").is_some_and(|r| r.is_err()));
    // P6-346: `--pas-q8-pmax2` at the place of `-pmax` (by default `-wqa -cst` before it); `-wsu` / `-rw` may follow it;
    // never with `-pmax`, `-csw`, `-wsf`, `-pf`, never without `--pas-q8`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --pas-q8-wsu --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-pp --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --pas-q8-pmax2").is_some_and(|r| r.is_err()));
    // P6-344: `--pas-q8-cst` by default right after `--pas-q8-wqa` (explicit or by default); the witness `--pas-q8-fara-cst`
    // at its place; no default without `-wqa`.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-cst"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-fara-cst", "--pas-q8-pmax"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-wqa"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-fara-wqa"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-cst", "--pas-q8-pp"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pp", "--pas-q8-pmax"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cst --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-fara-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cst --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-fara-cst --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --pas-q8-fara-cst --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    // P6-353 (cyber-gpu `4cf8145`, note C-157_OS595_pmax-implicit): `--pas-q8-pmax` by default after `-wqa` (at its place,
    // after `-cst` / its witness / `-lns` / `-pp`); never put with `-pmax2`, the witness `--pas-q8-fara-pmax`, `-wsf`,
    // `-csw`, `-pf`; the witness at its place, with `-wsu` / `-wsf` / `-rw` / `-pf` after it under the old rules.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-pmax"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-fara-pmax"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-pmax2"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pmax2"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-wsf"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-wsf"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-csw"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-csw"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-pf"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pf"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-lns"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-lns", "--pas-q8-pmax"]);
    // P6-366: `--pas-q8-adunare-2` after the 8-bit group (defaults included) and `--pas-atentie-v5`, only with `--doua-locuri`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --pas-q8-adunare-2 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rw --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-pmax --pas-q8-rw --pas-atentie-v5 --pas-q8-adunare-2 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fara-v5 --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-adunare-2 --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-pp", "--pas-q8-rw"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pp", "--pas-q8-pmax", "--pas-q8-rw"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-fara-wqa"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-fara-wqa"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-fara-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-pmax2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-wsf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-wsu --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cst --pas-q8-fara-pmax --pas-q8-wsu --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cst --pas-q8-fara-pmax --pas-q8-wsf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-rw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cst --pas-q8-fara-pmax --pas-q8-rw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-cst --pas-q8-fara-pmax --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pmax --pas-q8-fara-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-pmax --pas-q8-pmax2 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wqa --pas-q8-fara-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-csw --pas-q8-fara-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pp --pas-q8-fara-pmax --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wsf --pas-q8-pmax --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cst --pas-q8-wsf --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    // P6-337: `--pas-q8-csw` right after `-cst` over `-wqa`; `--pas-q8-lns` right after `-cst` or `-csw`; `-pf` after both.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-q8-lns --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-lns --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wqa --pas-q8-cst --pas-q8-lns --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --pas-q8-lns --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-lns --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    // P6-341: `-wqa` now comes by default, so `-csw` over a bare `--pas-q8` is accepted (refused with `--pas-q8-fara-wqa`).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-cst --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-csw --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-fara-cst --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wqa --pas-q8-cst --pas-q8-lns --pas-q8-csw --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-lns --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cst --pas-q8-lns --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-wq --pas-q8-fara-wq --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-wq --pas-q8-wqa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v5 --pas-atentie-fara-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-q8-cst --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-atentie-fara-v5").is_some_and(|r| r.is_err()));
    // P6-331: `--pas-atentie-v5` after the whole step group (under `--pas-q8` and `--pas-v10`), only with `--atentie-ds`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-atentie-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10-cap-r3 --pas-v10-opt2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-atentie-v5 --pas-q8 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --pas-atentie-v5").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-atentie-v5").is_some_and(|r| r.is_ok()));
    // P6-398: `--pas-atentie-f1` only with `--pas-atentie-fwd-tc`; `--pas-atentie-h16` only with `-v4` + `-ds`, never with
    // `-v6` or the witness; both may follow the (default) `-v5`, F1 before H16; the accumulation may follow them.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-f1 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-h16 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-f1 --pas-atentie-h16 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-h16 --pas-atentie-f1 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v6 --pas-atentie-h16 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fara-v5 --pas-atentie-h16 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v6 --pas-atentie-f1 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-h16 --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-atentie-f1").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-atentie-f1").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-atentie-h16").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-ds --pas-atentie-h16").is_some_and(|r| r.is_err()));
    // P6-405: `--pas-atentie-fa` only in a `--pas-q8` row with the whole attention on the f16 circuits, never with `-f1`,
    // `-h16`, `-v6` or `-pmax2` (P6-406: the accumulation is allowed after it).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fa --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fa --lot-513 12").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-f1 --pas-atentie-fa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-h16 --pas-atentie-fa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    // P6-406 (note C-173_Fe point 7): F7 with the accumulation, `--pas-q8-adunare-2` right after `--pas-atentie-fa` (never before).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fa --pas-q8-adunare-2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-pmax --pas-atentie-v5 --pas-atentie-fa --pas-q8-adunare-2 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-adunare-2 --pas-atentie-fa --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-atentie-fa --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-fa --lot-513 6").is_some_and(|r| r.is_err()));
    let e = expand_defaults(&["--atentie-ds", "--pas-q8", "--pas-atentie-f1", "--pas-atentie-h16", "--date-reale"]);
    let at = |o: &str| e.iter().position(|x| *x == o);
    assert!(at("--pas-atentie-v5").is_some() && at("--pas-atentie-v5") < at("--pas-atentie-f1") && at("--pas-atentie-f1") < at("--pas-atentie-h16") && at("--pas-atentie-h16") < at("--date-reale"));
    // P6-333: `--pas-atentie-v6` at the place of `-v5` (never both), only with `--atentie-ds`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v6 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.contains(" --pas-atentie-v6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v5 --pas-atentie-v6 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-atentie-v6 --pas-atentie-v5 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --pas-atentie-v6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-atentie-v6").is_some_and(|r| r.is_ok()));
    // P6-327: `--pas-q8-pf` last of the 8-bit group, after any of its options.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-pf", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-wq", "--pas-q8-wqa", "--pas-q8-cst", "--pas-q8-pf", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-rcm", "--pas-q8-dy", "--pas-q8-pf"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-rcm", "--pas-q8-dy", "--pas-q8-pf"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --pas-q8-dy --pas-q8-pf --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-rcm --pas-q8-dy --pas-q8-pf --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-pf").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-pf --pas-q8-dy").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-pf").is_some_and(|r| r.is_err()));
    // P6-326: `--pas-q8-dy` last of the 8-bit group (after `-cap`, `-fara-cap` or `-rcm`), over v2 / v3 only.
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-dy", "--date-reale"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-dy", "--date-reale"]);
    assert!(expand_defaults(&["--pas-q8", "--pas-q8-rcm", "--pas-q8-dy"]) == ["--pas-q8", "--pas-q8-v3", "--pas-q8-v10", "--pas-q8-cap", "--pas-q8-rcm", "--pas-q8-dy"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-dy --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-dy --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --pas-q8-dy --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-rcm --pas-q8-dy --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cap --pas-q8-dy").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-cap --pas-q8-dy").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-dy --pas-q8-rcm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-dy").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-rcm --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-rcm --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-v10 --pas-q8-cap --pas-q8-rcm --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-cap --pas-q8-rcm --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-fara-cap --pas-q8-rcm --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-fara-v10 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-cap --pas-q8-rcm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-v10 --pas-q8-rcm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-rcm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-rcm --pas-q8-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v3 --pas-q8-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v3 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v3 --pas-q8-v10 --pas-q8-cap --pas-q8-wq --pas-q8-wqa --pas-q8-cst --pas-q8-pmax --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-v3 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-v3 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-fara-v10 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v2 --pas-q8-fara-v10").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v2 --pas-q8-fara-v10 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-cap").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8 --pas-q8-v1 --pas-q8-v10 --pas-q8-cap --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-fara-v10 --pas-q8-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v1 --pas-q8-fara-v10").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-q8-v10 --pas-q8-fara-v10").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-q8-cap").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8-cap").is_some_and(|r| r.is_err()));
    // P6-310: `--pas-v10-cap-o16` only right after `--pas-v10-cap-x16`; then `--pas-v10-opt` may follow.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-o16").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-opt --pas-v10-cap-o16").is_some_and(|r| r.is_err()));
    // P6-309: `--pas-v10-cap-x16` only right after `--pas-v10-cap`; `--pas-v10-opt` last on the v10 step.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-opt").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-opt --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-x16").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-dw --pas-v10-cap-x16").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-v10-opt").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10-opt").is_some_and(|r| r.is_err()));
    // P6-318 (note C-168_V10_F3e_opt-h16-v2): `--pas-v10-opt2` in place of `--pas-v10-opt` (the cap defaults first),
    // never both, never without `--pas-v10`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-opt2").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-opt2 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-opt --pas-v10-opt2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10-opt2").is_some_and(|r| r.is_err()));
    // P6-308: `--pas-v10-cap` / `--pas-v10-cap-dw` only right after `--pas-v10` (one of them), before `--date-reale` / `--lot-513 N`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-dw").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap-dw --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10-cap --date-reale").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-dw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-q8 --pas-v10-cap").is_some_and(|r| r.is_err()));
    // P6-293: `--pas-v10` only right after `--pas-v9-nt-plin`, before `--date-reale` / `--viteza-513` / `--lot-513 N`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-opt2 --pas-atentie-v5"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-opt2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    // P6-322: the witness without `-opt2`; never with `-opt` / `-opt2`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-opt2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-fara-opt2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    // P6-323: `--pas-v10-cap-r3` in place of `-r` (the head and `-opt2` still by default); never both.
    assert!(expand_defaults(&["--pas-v10", "--pas-v10-cap-r3", "--date-reale"]) == ["--pas-v10", "--pas-v10-cap", "--pas-v10-cap-x16", "--pas-v10-cap-o16", "--pas-v10-cap-r3", "--pas-v10-opt2", "--date-reale"]);
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-r3 --date-reale --lot-513 6").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-opt2 --pas-atentie-v5 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-o16 --pas-v10-cap-r3 --pas-v10-fara-opt2 --date-reale --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap-r --pas-v10-cap-r3 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-cap --pas-v10-cap-x16 --pas-v10-cap-r3 --date-reale --lot-513 6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-opt2 --pas-v10-fara-opt2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-v10 --pas-v10-fara-opt2 --pas-v10-opt").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v10").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-lat --pas-v10").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v10 --pas-v9-nt-plin").is_some_and(|r| r.is_err()));
    // P6-285: `--pas-v9-nt-plin` in the same place (right after `--pas-treapta`, instead of `--pas-dw-v9` / `--pas-dw-lat`), last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-treapta --pas-v9-nt-plin"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust --pas-v9-nt-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-v9-nt-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-v9 --pas-v9-nt-plin").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-nt-plin --pas-dw-lat").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-v9-plin --pas-v9-nt-plin").is_some_and(|r| r.is_err()));
    // P6-281: `--pas-dw-v9` / `--pas-dw-lat` (one) right after `--pas-treapta`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-lat").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-treapta --pas-dw-lat"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-v9").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-treapta --pas-dw-v9"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-lat --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-v9 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust --pas-dw-lat").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-dw-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-v9 --pas-dw-lat").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-dw-lat --pas-dw-v9").is_some_and(|r| r.is_err()));
    // P6-280: `--pas-treapta` / `--pas-treapta-ingust` (one) right after `--pas-v9 --pas-100k`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v9 --pas-100k --pas-treapta"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-v9 --pas-100k --pas-treapta-ingust"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-100k --pas-treapta").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-treapta").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta --pas-treapta-ingust").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --pas-treapta-ingust --pas-treapta").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-treapta --pas-100k").is_some_and(|r| r.is_err()));
    // P6-278: `--pas-100k` right after `--pas-rezidual-inainte-lipit [--pas-coada-pf] [--pas-v9]`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-v9 --pas-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-100k").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-100k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-coada-pf --pas-100k").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-100k --pas-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-100k --pas-coada-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --pas-100k").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-coada-pf --pas-v9 --pas-100k"))));
    // P6-275: `--pas-v9` right after `--pas-rezidual-inainte-lipit` or `--pas-rezidual-inainte-lipit --pas-coada-pf`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --pas-v9 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-v9").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-v9 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-coada-pf --pas-v9").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-v9 --pas-coada-pf").is_some_and(|r| r.is_err()));
    // P6-273: `--pas-coada-pf` right after `--pas-rezidual-inainte-lipit`, `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` or `--pas-gelu-lipit --pas-v8r`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --pas-coada-pf --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-coada-pf").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-coada-pf --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-coada-pf").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-coada-pf").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-coada-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-v8r --pas-coada-pf").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-coada-pf --pas-gelu-inainte-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-coada-pf --pas-rezidual-inainte-lipit").is_some_and(|r| r.is_err()));
    // P6-272: `--pas-rezidual-inainte-lipit` right after `--pas-gelu-inainte-lipit`, `--pas-gelu-lipit` or `--pas-gelu-lipit --pas-v8r`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-gelu-inainte-lipit --pas-rezidual-inainte-lipit --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-rezidual-inainte-lipit").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --pas-rezidual-inainte-lipit").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-rezidual-inainte-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-v8r --pas-rezidual-inainte-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-rezidual-inainte-lipit --pas-gelu-inainte-lipit").is_some_and(|r| r.is_err()));
    // P6-269: `--pas-v8r` right after `--pas-v8` or a step option after it, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --pas-v8r --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8r").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-v8r").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8r").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8r --pas-rezidual-lipit").is_some_and(|r| r.is_err()));
    // P6-268: `--pas-gelu-lipit` only right after `--pas-rezidual-lipit`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --pas-gelu-lipit --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-rezidual-lipit --pas-gelu-lipit --date-reale").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-atentie-fwd-tc --pas-gelu-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-gelu-lipit --pas-rezidual-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-gelu-lipit").is_some_and(|r| r.is_err()));
    // P6-266: `--pas-rezidual-lipit` only right after `--pas-v8`, `--pas-v8-garda` or `--pas-atentie-fwd-tc`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --pas-rezidual-lipit --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-rezidual-lipit").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-rezidual-lipit").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-atentie-fwd-tc --pas-rezidual-lipit --date-reale").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-rezidual-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-rezidual-lipit --pas-atentie-fwd-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --pas-rezidual-lipit").is_some_and(|r| r.is_err()));
    // P6-264 / P6-265: `--pas-v8-garda` only right after `--pas-v8`; `--pas-atentie-fwd-tc` right after either.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-atentie-fwd-tc").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-v8-garda --pas-atentie-fwd-tc --date-reale").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8-garda").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-atentie-fwd-tc").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --pas-atentie-fwd-tc --pas-v8-garda").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --date-reale --pas-v8-garda").is_some_and(|r| r.is_err()));
    // P6-259: `--pas-v8` only right after `--pas-v7` (before `--lot-513 N`).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v8 --pas-v7").is_some_and(|r| r.is_err()));
    // P6-254: `--pas-v7` only right after `--pas-v6` (before `--lot-513 N`).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v5 --pas-v7").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v5 --pas-v7 --pas-v6").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-64k --mm-tc-dxdw") == Some(Ok(String::from("c135 --tablou-viteza --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-64k --mm-tc-dxdw"))));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-v6 --mm-tc-dxdw").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-tc --mm-tc-v4 --mm-tc-v5 --mm-tc-dxdw --mm-tc-64k").is_some_and(|r| r.is_err()));
    // P6-245: `--pas-v5` only right after `--atentie-tc16`, `--atentie-v4` or `--atentie-ds`, last (before `--lot-513 N`).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v5").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --lot-513 6").is_some_and(|r| r.is_ok()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --pas-v5").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --pas-v5 --atentie-ds").is_some_and(|r| r.is_err()));
    // P6-241: `--atentie-ds` only right after `--atentie-tc16` or `--atentie-v4`, last.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-ds") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-ds"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-ds").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-ds --atentie-v4").is_some_and(|r| r.is_err()));
    // P6-236 (centre note 26 Nov 17:50): the refused line says which word is out of place (os-465's first line).
    let os465 = "test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --lot-prin-ram --doua-locuri --lot-513 6";
    assert!(board_refusal_hint(os465).is_some_and(|h| h.contains("`--lot-prin-ram` e pus prea tarziu") && h.contains("inaintea lui `--atentie-tc16`")), "ciclu: indiciul os-465");
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --lot-513 6").is_none());
    assert!(board_refusal_hint("gpu lant").is_none() && board_refusal_hint("test-placa --bariera").is_none());
    assert!(board_refusal_hint("test-placa --bariera --atentie-tc17").is_some_and(|h| h.contains("`--atentie-tc17` nu e o optiune cunoscuta")));
    assert!(board_refusal_hint("test-placa --bariera --bariera").is_some_and(|h| h.contains("de doua ori")));
    assert!(board_refusal_hint("test-placa --atentie2").is_some_and(|h| h.contains("`--atentie2` nu poate sta dupa `test-placa`")));
    assert!(board_refusal_hint("test-placa --i9 c999 --bariera").is_some_and(|h| h.contains("dupa `--i9`")));
    assert!(board_refusal_hint("test-placa --bariera --lot-513 6").is_some_and(|h| h.contains("cere `--antrenare-513`")));
    assert!(board_refusal_hint("test-placa --lot-513 6 --bariera").is_some_and(|h| h.contains("la sfarsitul randului")));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --lot-513 6") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --lot-513 6"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --doua-locuri").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --doua-locuri").is_some_and(|r| r.is_err()));
    // P6-169: `--vram` only right after `--antrenare-mini`, not with `--mixt`.
    assert!(board_command("test-placa --antrenare-mini --vram") == Some(Ok(String::from("c135 --antrenare-mini --vram"))));
    assert!(board_command("test-placa --pas-aur --antrenare-mini --vram") == Some(Ok(String::from("c135 --pas-aur --antrenare-mini --vram"))));
    assert!(board_command("test-placa --vram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt --vram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --mixt").is_some_and(|r| r.is_err()));
    // P6-175: `--pas-lipit` only right after `--vram`.
    assert!(board_command("test-placa --antrenare-mini --vram --pas-lipit") == Some(Ok(String::from("c135 --antrenare-mini --vram --pas-lipit"))));
    assert!(board_command("test-placa --antrenare-mini --pas-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt --pas-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --pas-lipit --vram").is_some_and(|r| r.is_err()));
    // P6-172: `--antrenare-513` only right after `--vram`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513"))));
    assert!(board_command("test-placa --antrenare-mini --antrenare-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --pas-lipit --antrenare-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-513").is_some_and(|r| r.is_err()));
    // P6-185: `--placi3` only right after `--antrenare-513`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3"))));
    assert!(board_command("test-placa --antrenare-mini --vram --placi3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --lot-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --placi3").is_some_and(|r| r.is_err()));
    // P6-188: `--mm-placi` only right after `--placi3`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --mm-placi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --mm-placi --placi3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-placi").is_some_and(|r| r.is_err()));
    // P6-193: `--lipit-placi` only right after `--mm-placi`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --lipit-placi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi --colsum-impartit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi --cursa-mm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --lipit-placi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit-placi").is_some_and(|r| r.is_err()));
    // P6-189: `--colsum-impartit` only right after `--mm-placi`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --colsum-impartit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --colsum-impartit --mm-placi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --colsum-impartit").is_some_and(|r| r.is_err()));
    // P6-196: `--mm-alegere` only right after `--mm-placi` or `--colsum-impartit`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-alegere").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi --mm-alegere").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --cursa-mm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm --mm-alegere").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --colsum-impartit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-alegere").is_some_and(|r| r.is_err()));
    // P6-198: `--mixt-513` only right after `--mm-placi` or `--colsum-impartit`, last.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mixt-513") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mixt-513"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mixt-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mixt-513 --cursa-mm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mixt-513 --mm-alegere").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --lipit-placi --mixt-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --mixt-513").is_some_and(|r| r.is_err()));
    // P6-201: `--ocupare` only right after `--cursa-mm`, not with `--proba-64k8`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm --ocupare") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm --ocupare"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --ocupare").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm --proba-64k8 --ocupare").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm --ocupare --proba-64k8").is_some_and(|r| r.is_err()));
    // P6-205: `--treapta-pas` only right after `--mm-alegere`, last.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --treapta-pas") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --treapta-pas"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --treapta-pas").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --treapta-pas").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --treapta-pas --mm-alegere").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --treapta-pas --cursa-mm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --treapta-pas").is_some_and(|r| r.is_err()));
    // P6-213: `--mm-model` only right after `--treapta-pas`, last (before `--lot-513 N`).
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas --mm-model") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas --mm-model"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --treapta-pas --mm-model --lot-513 4") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --treapta-pas --mm-model --lot-513 4"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --mm-model").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-model").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --mm-alegere --mm-model --treapta-pas").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --mm-model").is_some_and(|r| r.is_err()));
    // P6-261 (C-168 p.2): `--date-reale` only with `--antrenare-513`, last (before `--lot-513 N`); the two board rows.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --date-reale") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --date-reale"))));
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --date-reale --lot-513 6") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mixt-513 --mixt-513-rapid --lot-prin-ram --doua-locuri --atentie-tc16 --atentie-v4 --atentie-ds --pas-v5 --pas-v6 --pas-v7 --pas-v8 --date-reale --lot-513 6"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --date-reale"))));
    assert!(board_command("test-placa --antrenare-mini --vram --date-reale").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --date-reale").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --date-reale").is_some_and(|h| h.contains("cere `--antrenare-513`")));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale --placi3").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 6 --date-reale").is_some_and(|r| r.is_err()));
    // P6-208: `--lot-513 N` = the last two words, only with `--antrenare-513`; carried with its number and split back.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas --lot-513 6") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --mm-alegere --treapta-pas --lot-513 6"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 8") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --lot-513 8"))));
    assert!(board_command("test-placa --antrenare-mini --vram --lot-513 4").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 0").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 17").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 4 --placi3").is_some_and(|r| r.is_err()));
    assert!(split_batch_513("c135 --antrenare-mini --vram --antrenare-513 --lot-513 6") == ("c135 --antrenare-mini --vram --antrenare-513", Some(6)));
    assert!(split_batch_513("c135 --antrenare-mini --vram --antrenare-513") == ("c135 --antrenare-mini --vram --antrenare-513", None));
    assert!(split_batch_513("c135 --lot-513 x") == ("c135 --lot-513 x", None));
    // P6-409: `--pasi-513 N` = the very last two words (after `--lot-513 N`), 10..=26000 (P6-425), only with `--antrenare-513`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 4000").is_some_and(|r| r.is_ok()), "ciclu: 4 000 de pasi trebuiau primiti (P6-423)");
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 26000").is_some_and(|r| r.is_ok()), "ciclu: 26 000 de pasi trebuiau primiti (P6-425)");
    assert!(board_command("test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 26000").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --date-reale --viteza-513 --lot-513 6 --pasi-513 26000"))), "ciclu: randul treptei 2 trebuia primit (P6-425)");
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 1000") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 1000"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 10") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --pasi-513 10"))));
    for bad in ["--pasi-513 9", "--pasi-513 600001", "--pasi-513", "--pasi-513 1000 --lot-513 6", "--pasi-513 x"] {
        assert!(board_command(&format!("test-placa --antrenare-mini --vram --antrenare-513 {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-409)", bad);
    }
    assert!(board_command("test-placa --antrenare-mini --vram --pasi-513 100").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 5").is_some_and(|h| h.contains("intre 10 si 600000")));
    // P6-426 (C191-7 step 3): `--punct-513 M` = the very last two words, right after `--pasi-513 N`, 10 <= M <= N; above
    // 26 000 steps the row needs it; not with `--norme-grupuri`.
    assert!(board_command("test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000"))), "ciclu: randul treptei 3 trebuia primit (P6-426)");
    // P6-427 (C191-7 step 4, a night): up to 600 000 steps, still only with `--punct-513 M`.
    assert!(board_command("test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 500000 --punct-513 10000").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --lot-513 6 --pasi-513 500000 --punct-513 10000"))), "ciclu: randul treptei 4 trebuia primit (P6-427)");
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --punct-513 10") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --pasi-513 100 --punct-513 10"))));
    for bad in ["--pasi-513 26001", "--pasi-513 600001 --punct-513 1000", "--pasi-513 500000", "--pasi-513 100 --punct-513 9", "--pasi-513 100 --punct-513 101", "--punct-513 10", "--lot-513 6 --punct-513 10", "--pasi-513 100 --norme-grupuri --punct-513 10", "--pasi-513 100 --punct-513 10 --norme-grupuri", "--pasi-513 100 --punct-513 x"] {
        assert!(board_command(&format!("test-placa --antrenare-mini --vram --antrenare-513 {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-426)", bad);
    }
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 30000").is_some_and(|h| h.contains("--punct-513")));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --punct-513 200").is_some_and(|h| h.contains("intre 10 si N")));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --punct-513 20").is_some_and(|h| h.contains("--punct-513")));
    // P6-441 (C-197, note 11 Dec 21:30): the C-197 thermal rule is on by default above 4 000 steps (the held long runs),
    // with Adrian's key on every test; the short rows (os-668's memory probe, 200 steps) keep today's rule.
    {
        use crate::drivers::gpu_golden::{c197_line_for, c197_on, C197_LONG_RUN_STEPS};
        assert!(C197_LONG_RUN_STEPS == TRAIN_513_STEPS_SHORT, "ciclu: pragul C-197 = pragul rularii lungi (P6-441)");
        let (_, steps_3a) = split_steps_513(split_ckpt_513("c135 --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000").0);
        assert!(c197_on(false, steps_3a) && c197_line_for(false, steps_3a).contains("PORNITA (implicit pe rularea lunga de 100000 pasi"), "ciclu: 3A bis = regula C-197 implicit (P6-441)");
        assert!(!c197_on(false, Some(200)) && !c197_on(false, Some(4000)) && !c197_on(false, None) && c197_on(false, Some(4001)));
        assert!(c197_on(true, None) && c197_on(true, Some(200)) && c197_line_for(true, Some(200)).contains("PORNITA (cheia"));
        assert!(c197_line_for(false, Some(200)).contains("regula de azi") && c197_line_for(false, None).contains("peste 4000 pasi"));
        crate::info!("test: ciclu: regula C-197 implicit pe rularile lungi (peste 4000 pasi), cu cheia pe toate, randurile scurte ca azi OK");
    }
    assert!(split_steps_513(split_ckpt_513("c135 --antrenare-513 --lot-513 6 --pasi-513 1000 --punct-513 100").0) == ("c135 --antrenare-513 --lot-513 6", Some(1000)));
    assert!(split_ckpt_513("c135 --antrenare-513 --pasi-513 1000") == ("c135 --antrenare-513 --pasi-513 1000", None));
    // P6-435: `--rata-kronos` = the very last word, after `--pasi-513 N` or `--punct-513 M`.
    assert!(board_command("test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000 --rata-kronos").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --lot-513 6 --pasi-513 100000 --punct-513 10000 --rata-kronos"))), "ciclu: randul treptei 3 cu rata Kronos trebuia primit (P6-435)");
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --rata-kronos") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --pasi-513 100 --rata-kronos"))));
    for bad in ["--rata-kronos", "--lot-513 6 --rata-kronos", "--pasi-513 100 --norme-grupuri --rata-kronos", "--rata-kronos --pasi-513 100", "--pasi-513 100 --rata-kronos --punct-513 10"] {
        assert!(board_command(&format!("test-placa --antrenare-mini --vram --antrenare-513 {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-435)", bad);
    }
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --rata-kronos").is_some_and(|h| h.contains("--rata-kronos")));
    // P6-435 b: `--start-pachet` = the very last word, after `--pasi-513 N`, `--punct-513 M` or `--rata-kronos`.
    assert!(board_command("test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet"))), "ciclu: randul cu startul pachetului trebuia primit (P6-435 b)");
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --start-pachet") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --pasi-513 100 --start-pachet"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --punct-513 10 --start-pachet").is_some_and(|r| r.is_ok()));
    for bad in ["--start-pachet", "--lot-513 6 --start-pachet", "--pasi-513 100 --norme-grupuri --start-pachet", "--pasi-513 100 --start-pachet --rata-kronos", "--start-pachet --pasi-513 100", "--pasi-513 100 --start-pachet --punct-513 10"] {
        assert!(board_command(&format!("test-placa --antrenare-mini --vram --antrenare-513 {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-435 b)", bad);
    }
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --start-pachet").is_some_and(|h| h.contains("--start-pachet")));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --start-pachet --rata-kronos").is_some_and(|h| h.contains("--start-pachet")));
    // P6-435 d: `--adunare-loturi` = the very last word, only in a long row with `--pas-q8-adunare-2`.
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --lot-513 12 --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet --adunare-loturi").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-adunare-2 --lot-513 12 --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet --adunare-loturi"))), "ciclu: randul cu loturi diferite in adunare trebuia primit (P6-435 d)");
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --date-reale --lot-513 6 --pasi-513 100 --adunare-loturi").is_some_and(|r| r.is_ok()));
    for bad in ["--baza --lot-513 6 --pasi-513 100 --adunare-loturi", "--baza --pas-q8-adunare-2 --lot-513 6 --adunare-loturi", "--baza --pas-q8-adunare-2 --pasi-513 100 --norme-grupuri --adunare-loturi", "--baza --pas-q8-adunare-2 --pasi-513 100 --adunare-loturi --start-pachet", "--baza --pas-q8-adunare-2 --adunare-loturi --pasi-513 100"] {
        assert!(board_command(&format!("test-placa {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-435 d)", bad);
    }
    assert!(board_refusal_hint("test-placa --baza --lot-513 6 --pasi-513 100 --adunare-loturi").is_some_and(|h| h.contains("--pas-q8-adunare-2")));
    // P6-447 (PLAN-OS 1.4): `--adunare-loturi-4` in the same place (lot 6 x 4 = 24 windows per step).
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --adunare-loturi-4").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --adunare-loturi-4"))), "ciclu: randul cu 4 loturi in adunare trebuia primit (P6-447)");
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 2000 --punct-513 1000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet").is_some_and(|r| r.is_ok()));
    for bad in ["--baza --lot-513 6 --pasi-513 100 --adunare-loturi-4", "--baza --pas-q8-adunare-2 --lot-513 6 --adunare-loturi-4", "--baza --pas-q8-adunare-2 --pasi-513 100 --norme-grupuri --adunare-loturi-4", "--baza --pas-q8-adunare-2 --pasi-513 100 --adunare-loturi-4 --start-pachet", "--baza --pas-q8-adunare-2 --pasi-513 100 --adunare-loturi --adunare-loturi-4"] {
        assert!(board_command(&format!("test-placa {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-447)", bad);
    }
    assert!(board_refusal_hint("test-placa --baza --lot-513 6 --pasi-513 100 --adunare-loturi-4").is_some_and(|h| h.contains("--pas-q8-adunare-2")));
    // P6-458 (PLAN-OS 2.4): `--ecran-ab` = the very last word of a long run.
    assert!(board_command("test-placa --baza --lot-513 6 --pasi-513 400 --ecran-ab").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --lot-513 6 --pasi-513 400 --ecran-ab"))), "ciclu: randul probei 2.4 trebuia primit (P6-458)");
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 2000 --punct-513 1000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --ecran-ab").is_some_and(|r| r.is_ok()));
    for bad in ["--baza --lot-513 6 --ecran-ab", "--baza --ecran-ab --lot-513 6 --pasi-513 400", "--baza --lot-513 6 --pasi-513 400 --ecran-ab --ecran-ab"] {
        assert!(board_command(&format!("test-placa {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-458)", bad);
    }
    assert!(board_refusal_hint("test-placa --baza --ecran-ab --lot-513 6 --pasi-513 400").is_some_and(|h| h.contains("--ecran-ab")));
    {
        let i9 = "c135 --antrenare-513 --lot-513 6 --pasi-513 400 --ecran-ab";
        assert!(i9.strip_suffix(TRAIN_513_SCREEN_AB) == Some("c135 --antrenare-513 --lot-513 6 --pasi-513 400"));
    }
    {
        let i9 = "c135 --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --adunare-loturi-4";
        assert!(i9.strip_suffix(TRAIN_513_MICRO_DISTINCT).is_none());
        let rest = i9.strip_suffix(TRAIN_513_MICRO_DISTINCT4).unwrap_or("");
        assert!(split_steps_513(split_ckpt_513(rest).0).1 == Some(200));
    }
    assert!(board_refusal_hint("test-placa --baza --pas-q8-adunare-2 --lot-513 6 --adunare-loturi").is_some_and(|h| h.contains("--adunare-loturi")));
    {
        let i9 = "c135 --pas-q8-adunare-2 --pasi-513 1000 --punct-513 100 --rata-kronos --start-pachet --adunare-loturi";
        let (rest, on) = match i9.strip_suffix(TRAIN_513_MICRO_DISTINCT) { Some(x) => (x, true), None => ("", false) };
        let (rest, sp) = match rest.strip_suffix(TRAIN_513_START_PACKAGE) { Some(x) => (x, true), None => ("", false) };
        let (rest, rk) = match rest.strip_suffix(TRAIN_513_LR_KRONOS) { Some(x) => (x, true), None => ("", false) };
        assert!(on && sp && rk && split_steps_513(split_ckpt_513(rest).0) == ("c135 --pas-q8-adunare-2", Some(1000)));
    }
    // P6-435 c: `--ferestre-pachet` = the very last word, on a long row, never with `--date-reale` or `--norme-grupuri`.
    assert!(board_command("test-placa --baza --pas-q8-adunare-2 --lot-513 12 --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet").is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --lot-513 12 --pasi-513 100000 --punct-513 10000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet"))), "ciclu: randul cu ferestrele pachetului trebuia primit (P6-435 c)");
    assert!(board_command("test-placa --baza --lot-513 6 --pasi-513 100 --ferestre-pachet").is_some_and(|r| r.is_ok()));
    for bad in ["--baza --date-reale --lot-513 6 --pasi-513 100 --ferestre-pachet", "--baza --lot-513 6 --ferestre-pachet", "--baza --pasi-513 100 --norme-grupuri --ferestre-pachet", "--baza --pas-q8-adunare-2 --pasi-513 100 --ferestre-pachet --adunare-loturi", "--baza --pasi-513 100 --ferestre-pachet --start-pachet"] {
        assert!(board_command(&format!("test-placa {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-435 c)", bad);
    }
    // P6-519 step 5: `--faza-bucati` right after `--ferestre-pachet`, with the recipe's clock, start and checkpoints.
    const PATCH_ROW: &str = "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 124810 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati";
    assert!(board_command(&format!("test-placa {}", PATCH_ROW)).is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --ferestre-pachet --faza-bucati"))), "ciclu: randul cu faza pe bucati (P6-519)");
    for (from, to) in [(" --ferestre-pachet --faza-bucati", " --faza-bucati --ferestre-pachet"), (" --ferestre-pachet", ""), (" --start-pachet", ""), (" --rata-kronos", ""), (" --punct-513 2000", ""), (" --faza-bucati", " --faza-bucati --faza-bucati"), (" --faza-bucati", " --faza-bucati --ecran-ab")] {
        let bad = format!("test-placa {}", PATCH_ROW.replace(from, to));
        assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-519)", bad);
        assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--faza-bucati")), "ciclu: `{}`: motivul (P6-519)", bad);
    }
    // P6-600 (C-210, VITEZA nr. 4): `--zone-comune [--greutati-o-data]` = the very last words of all, on a long run
    // with the accumulation; the I9 text carries them last and `board_test` reads them back.
    {
        const V4: &str = "--baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --punct-513 100 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet";
        for (tail, end) in [(" --zone-comune", " --ferestre-pachet --zone-comune"), (" --zone-comune --greutati-o-data", " --zone-comune --greutati-o-data"), (" --pierderi-ferestre --zone-comune --greutati-o-data", " --pierderi-ferestre --zone-comune --greutati-o-data")] {
            let row = format!("test-placa {}{}", V4, tail);
            assert!(board_command(&row).is_some_and(|r| r.is_ok_and(|t| t.ends_with(end))), "ciclu: `{}` trebuia primit (P6-600)", row);
        }
        for bad in [
            format!("{} --greutati-o-data", V4),
            format!("{} --greutati-o-data --zone-comune", V4),
            format!("{} --zone-comune --zone-comune", V4),
            format!("{} --zone-comune --pierderi-ferestre", V4),
            String::from("--baza --lot-513 6 --pasi-513 200 --zone-comune"),
            String::from("--baza --pas-q8-adunare-2 --lot-513 6 --zone-comune"),
        ] {
            let row = format!("test-placa {}", bad);
            assert!(board_command(&row).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-600)", row);
            assert!(board_refusal_hint(&row).is_some_and(|h| h.contains("--zone-comune")), "ciclu: `{}`: motivul (P6-600)", row);
        }
    }
    // P6-601 (C-210, the growth path): `--mareste-16` = the very last word, right after the shared zones, with the
    // package's start; the I9 text carries it last and `board_test` reads it back.
    {
        const DP: &str = "--baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet";
        for (tail, end) in [(" --zone-comune --mareste-16", " --zone-comune --mareste-16"), (" --zone-comune --greutati-o-data --mareste-16", " --greutati-o-data --mareste-16")] {
            let row = format!("test-placa {}{}", DP, tail);
            assert!(board_command(&row).is_some_and(|r| r.is_ok_and(|t| t.ends_with(end))), "ciclu: `{}` trebuia primit (P6-601)", row);
        }
        for bad in [
            format!("{} --mareste-16", DP),
            format!("{} --mareste-16 --zone-comune", DP),
            format!("{} --zone-comune --mareste-16 --mareste-16", DP),
            String::from("--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --adunare-loturi-4 --zone-comune --mareste-16"),
        ] {
            let row = format!("test-placa {}", bad);
            assert!(board_command(&row).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-601)", row);
            assert!(board_refusal_hint(&row).is_some_and(|h| h.contains("--mareste-16")), "ciclu: `{}`: motivul (P6-601)", row);
        }
    }
    // C-216 (e25-drum24): `--mareste-24` where `--mareste-16` stands, only on a probe (at most 26 000 steps), never both.
    {
        const P24: &str = "--baza --pas-q8-adunare-2 --viteza-513 --lot-513 3 --pasi-513 4000 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-8 --ferestre-pachet --faza-bucati";
        for (tail, end) in [(" --zone-comune --mareste-24", " --zone-comune --mareste-24"), (" --zone-comune --greutati-o-data --mareste-24 --fara-zone-moarte --p-impaturit", " --greutati-o-data --fara-zone-moarte --p-impaturit --mareste-24")] {
            let row = format!("test-placa {}{}", P24, tail);
            assert!(board_command(&row).is_some_and(|r| r.is_ok_and(|t| t.ends_with(end) && !t.contains(TRAIN_513_GROW16))), "ciclu: `{}` trebuia primit (C-216)", row);
        }
        for bad in [
            format!("{} --zone-comune --mareste-24", P24.replace("--pasi-513 4000 --punct-513 2000", "--pasi-513 26001 --punct-513 2000")),
            format!("{} --zone-comune --mareste-16 --mareste-24", P24),
            format!("{} --zone-comune --mareste-24 --mareste-16", P24),
            format!("{} --mareste-24", P24),
            format!("{} --zone-comune --mareste-24", P24.replace(" --start-pachet", "")),
        ] {
            let row = format!("test-placa {}", bad);
            assert!(board_command(&row).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (C-216)", row);
            assert!(board_refusal_hint(&row).is_some_and(|h| h.contains("--mareste-24")), "ciclu: `{}`: motivul (C-216)", row);
        }
    }
    // P6-602 (C-210, brațul B / DP (a)): `--adunare-loturi-8` where `-4` stands, only in a row ending with the shared zones.
    {
        const A8: &str = "--baza --pas-q8-adunare-2 --viteza-513 --lot-513 3 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-8 --ferestre-pachet";
        for (tail, end) in [(" --zone-comune", " --adunare-loturi-8 --ferestre-pachet --zone-comune"), (" --zone-comune --greutati-o-data", " --zone-comune --greutati-o-data"), (" --zone-comune --mareste-16", " --zone-comune --mareste-16")] {
            let row = format!("test-placa {}{}", A8, tail);
            assert!(board_command(&row).is_some_and(|r| r.is_ok_and(|t| t.ends_with(end) && t.contains(TRAIN_513_MICRO_DISTINCT8))), "ciclu: `{}` trebuia primit (P6-602)", row);
        }
        let row = format!("test-placa {}", A8);
        assert!(board_command(&row).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat fara zonele comune (P6-602)", row);
        assert!(board_refusal_hint(&row).is_some_and(|h| h.contains("--adunare-loturi-8") && h.contains("--zone-comune")), "ciclu: `{}`: motivul (P6-602)", row);
        for bad in ["--baza --pas-q8-adunare-2 --lot-513 3 --pasi-513 200 --adunare-loturi-8 --adunare-loturi-4 --zone-comune", "--baza --lot-513 3 --pasi-513 200 --adunare-loturi-8 --zone-comune", "--baza --pas-q8-adunare-2 --lot-513 3 --adunare-loturi-8 --zone-comune"] {
            assert!(board_command(&format!("test-placa {}", bad)).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-602)", bad);
        }
        let i9 = "c135 --pas-q8-adunare-2 --lot-513 3 --pasi-513 200 --adunare-loturi-8";
        assert!(i9.strip_suffix(TRAIN_513_MICRO_DISTINCT).is_none() && i9.strip_suffix(TRAIN_513_MICRO_DISTINCT4).is_none());
        assert!(i9.strip_suffix(TRAIN_513_MICRO_DISTINCT8).is_some_and(|r| split_steps_513(split_ckpt_513(r).0).1 == Some(200)));
    }
    // C-210 (centre notes 24 Dec 15:49 / 16:27): `--nefinit-unde` = the very last word of all, once, on a long run.
    {
        let row = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --nefinit-unde";
        let got = board_command(row);
        assert!(got.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.ends_with(" --faza-bucati --nefinit-unde"))), "ciclu: `{}` trebuia primit (C-210 --nefinit-unde)", row);
        let without = board_command(row.strip_suffix(" --nefinit-unde").unwrap_or(row));
        assert!(matches!((&got, &without), (Some(Ok(a)), Some(Ok(b))) if a.strip_suffix(TRAIN_513_NONFINITE_WHERE) == Some(b.as_str())), "ciclu: --nefinit-unde schimba doar sfarsitul randului");
        for bad in [
            "--baza --lot-513 6 --nefinit-unde",
            "--baza --lot-513 6 --pasi-513 100 --nefinit-unde --ferestre-pachet",
            "--baza --lot-513 6 --pasi-513 100 --nefinit-unde --nefinit-unde",
        ] {
            let bad = format!("test-placa {}", bad);
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (C-210 --nefinit-unde)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--nefinit-unde")), "ciclu: `{}`: motivul (C-210 --nefinit-unde)", bad);
        }
    }
    // C-210 (centre note 24 Dec 18:01): `--scara-513 S` = the very last two words, right after `--nefinit-unde`.
    {
        let a = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --nefinit-unde";
        let row = format!("{} --scara-513 8192", a);
        let got = board_command(&row);
        assert!(got.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.ends_with(" --nefinit-unde --scara-513 8192"))), "ciclu: `{}` trebuia primit (C-210 --scara-513)", row);
        assert!(matches!((&got, &board_command(a)), (Some(Ok(x)), Some(Ok(y))) if x.strip_suffix(" --scara-513 8192") == Some(y.as_str())), "ciclu: --scara-513 schimba doar sfarsitul randului");
        // Without the word the I9 text is byte for byte today's (`--nefinit-unde` last).
        assert!(board_command(a).is_some_and(|r| r.is_ok_and(|t| !t.contains("--scara-513"))));
        for bad in [
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --scara-513 8192",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --scara-513 12000",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --scara-513 512",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --scara-513 32768",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --scara-513",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --scara-513 8192 --nefinit-unde",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --scara-513 8192 --scara-513 8192",
        ] {
            let bad = format!("test-placa {}", bad);
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (C-210 --scara-513)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--scara-513")), "ciclu: `{}`: motivul (C-210 --scara-513)", bad);
        }
        // board_test: the word reaches the atomic only with `--nefinit-unde` (stripped, then reset at the end).
        let t = board_command(&row).and_then(|r| r.ok()).unwrap_or_default();
        assert!(t.rsplit_once(TRAIN_513_SCALE).is_some_and(|(h, v)| v == "8192" && h.ends_with(TRAIN_513_NONFINITE_WHERE)));
    }
    // P6-616 (C-210 notes 07:51 / 10:05): `--garda-scara` right before `--nefinit-unde` / `--rata-pe-pas` (or last), with the
    // accumulation, never with `--scara-513`; without the word the I9 text is byte for byte today's.
    {
        let a = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati";
        let r = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --zone-comune --greutati-o-data --fara-zone-moarte";
        for (row, ends) in [
            (format!("{} --garda-scara", a), " --faza-bucati --garda-scara"),
            (format!("{} --garda-scara --nefinit-unde", a), " --garda-scara --nefinit-unde"),
            (format!("{} --garda-scara --rata-pe-pas", r), " --fara-zone-moarte --garda-scara --rata-pe-pas"),
        ] {
            let got = board_command(&row);
            assert!(got.as_ref().is_some_and(|x| x.as_ref().is_ok_and(|t| t.ends_with(ends))), "ciclu: `{}` trebuia primit (P6-616 --garda-scara)", row);
            let without = board_command(&row.replacen(" --garda-scara", "", 1));
            assert!(matches!((&got, &without), (Some(Ok(x)), Some(Ok(y))) if x.replacen(TRAIN_513_SCALE_GUARD, "", 1) == *y), "ciclu: --garda-scara schimba doar cuvantul lui");
        }
        for bad in [
            "--baza --lot-513 6 --pasi-513 100 --garda-scara",
            "--baza --pas-q8-adunare-2 --lot-513 6 --garda-scara",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --nefinit-unde --garda-scara",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --garda-scara --garda-scara",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 100 --garda-scara --nefinit-unde --scara-513 8192",
        ] {
            let bad = format!("test-placa {}", bad);
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-616 --garda-scara)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--garda-scara") || h.contains("--nefinit-unde")), "ciclu: `{}`: motivul (P6-616 --garda-scara)", bad);
        }
    }
    // P6-657 (C-210 note 28 Dec 14:58 (1), PF-4): `--trecere-proba S` = the very last two words of all, only on a probe
    // (N at most 26 000) of the `--faza-bucati` row, S 60 ... 7 200; without them the I9 text is byte for byte today's.
    {
        let p = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 8000 --punct-513 1000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250";
        for s in [60u32, 600, 7200] {
            let row = format!("{} --trecere-proba {}", p, s);
            let got = board_command(&row);
            assert!(got.as_ref().is_some_and(|x| x.as_ref().is_ok_and(|t| t.ends_with(&format!(" --garda-creste 250{}{}", TRAIN_513_PATCH_END_PROBE, s)))), "ciclu: `{}` trebuia primit (P6-657 --trecere-proba)", row);
            assert!(matches!((&got, &board_command(p)), (Some(Ok(x)), Some(Ok(y))) if x.strip_suffix(&format!("{}{}", TRAIN_513_PATCH_END_PROBE, s)) == Some(y.as_str())), "ciclu: --trecere-proba schimba doar cuvintele lui");
            assert!(board_refusal_hint(&row).is_none(), "ciclu: `{}`: fara motiv de refuz (P6-657)", row);
        }
        let night = p.replace("--pasi-513 8000 --punct-513 1000", "--pasi-513 170000 --punct-513 4000");
        let no_patch = p.replace(" --faza-bucati", "");
        for bad in [
            format!("{} --trecere-proba 59", p),
            format!("{} --trecere-proba 7201", p),
            format!("{} --trecere-proba 0600", p),
            format!("{} --trecere-proba x", p),
            format!("{} --trecere-proba", p),
            format!("{} --trecere-proba 600 --trecere-proba 600", p),
            format!("{} --trecere-proba 600 --garda-scara", p.replace(" --garda-scara --garda-creste 250", "")),
            format!("{} --trecere-proba 600", night),
            format!("{} --trecere-proba 600", no_patch),
            format!("{} --nefinit-unde --trecere-proba 600", p),
        ] {
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-657 --trecere-proba)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--trecere-proba") || h.contains("--garda-scara") || h.contains("--nefinit-unde")), "ciclu: `{}`: motivul (P6-657 --trecere-proba)", bad);
        }
    }
    // P6-663 (C-216 E, PREDAREA Cyber-GPU 540): `--adunare-fara-acc` = the very last word of all, once, in a long row with
    // `--adunare-loturi-N` and `--zone-comune`, without `--faza-bucati` / `--nefinit-unde`; without it the I9 text is today's.
    {
        let m16 = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250";
        let v16 = format!("{} --adunare-fara-acc", m16);
        let got = board_command(&v16);
        assert!(matches!((&got, &board_command(m16)), (Some(Ok(x)), Some(Ok(y))) if x.strip_suffix(TRAIN_513_NO_ACC) == Some(y.as_str())), "ciclu: `{}` trebuia primit, doar cu cuvantul lui (P6-663)", v16);
        assert!(board_refusal_hint(&v16).is_none(), "ciclu: `{}`: fara motiv de refuz (P6-663)", v16);
        let patch = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 8000 --punct-513 1000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250";
        for bad in [
            format!("{} --adunare-fara-acc --adunare-fara-acc", m16),
            format!("{} --adunare-fara-acc", m16.replace(" --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250", "")),
            format!("{} --adunare-fara-acc", patch),
            format!("{} --adunare-fara-acc --garda-scara", m16.replace(" --garda-scara --garda-creste 250", "")),
        ] {
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-663 --adunare-fara-acc)", bad);
            assert!(board_refusal_hint(&bad).is_some(), "ciclu: `{}`: motivul (P6-663)", bad);
        }
    }
    // P6-670 (C-216 E b, PREDAREA Cyber-GPU R-4): `--act-comun` / `--ln-comun` (this order) right before
    // `--adunare-fara-acc` or at the very end, each once, in a long row over `--zone-comune`, never with `--faza-bucati`;
    // without them the I9 text is byte for byte today's.
    {
        let m16 = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250";
        for (tail, words) in [(" --act-comun", TRAIN_513_ACT_SHARED), (" --ln-comun", TRAIN_513_LN_SHARED), (" --act-comun --ln-comun", " --act-comun --ln-comun")] {
            for after in ["", " --adunare-fara-acc"] {
                let row = format!("{}{}{}", m16, tail, after);
                let got = board_command(&row);
                let base = board_command(&format!("{}{}", m16, after));
                assert!(
                    matches!((&got, &base), (Some(Ok(x)), Some(Ok(y))) if x.replacen(words, "", 1) == *y && x.contains(words)),
                    "ciclu: `{}` trebuia primit, doar cu cuvintele lui (P6-670)",
                    row
                );
                assert!(board_refusal_hint(&row).is_none(), "ciclu: `{}`: fara motiv de refuz (P6-670)", row);
            }
        }
        assert!(board_command(m16).is_some_and(|r| r.is_ok_and(|t| !t.contains("--act-comun") && !t.contains("--ln-comun"))));
        let patch = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 8000 --punct-513 1000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250";
        assert!(board_command(patch).is_some_and(|r| r.is_ok()), "ciclu: randul pe bucati de baza (P6-670)");
        for bad in [
            format!("{} --ln-comun --act-comun", m16),
            format!("{} --act-comun --act-comun", m16),
            format!("{} --ln-comun --ln-comun", m16),
            format!("{} --adunare-fara-acc --act-comun", m16),
            format!("{} --act-comun --garda-scara", m16.replace(" --garda-scara --garda-creste 250", "")),
            format!("{} --act-comun", m16.replace(" --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250", "")),
            format!("{} --act-comun", patch),
            format!("{} --ln-comun", patch),
        ] {
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-670 R-4)", bad);
            assert!(board_refusal_hint(&bad).is_some(), "ciclu: `{}`: motivul (P6-670)", bad);
        }
    }
    // P6-633 (C-210, PREDAREA Cyber-GPU 521, GU-1 ... GU-3): `--garda-creste N` = the two words right after `--garda-scara`,
    // N between 100 and 2 000; without them the I9 text is byte for byte today's (2 000).
    {
        let a = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati";
        let r = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --zone-comune --greutati-o-data --fara-zone-moarte";
        for (row, ends) in [
            (format!("{} --garda-scara --garda-creste 250", a), " --faza-bucati --garda-scara --garda-creste 250"),
            (format!("{} --garda-scara --garda-creste 100 --nefinit-unde", a), " --garda-scara --garda-creste 100 --nefinit-unde"),
            (format!("{} --garda-scara --garda-creste 2000 --rata-pe-pas", r), " --fara-zone-moarte --garda-scara --garda-creste 2000 --rata-pe-pas"),
        ] {
            let got = board_command(&row);
            assert!(got.as_ref().is_some_and(|x| x.as_ref().is_ok_and(|t| t.ends_with(ends))), "ciclu: `{}` trebuia primit (P6-633 --garda-creste)", row);
            let n = row.split(" --garda-creste ").nth(1).and_then(|t| t.split(' ').next()).unwrap_or("");
            let without = board_command(&row.replacen(&format!(" --garda-creste {}", n), "", 1));
            assert!(matches!((&got, &without), (Some(Ok(x)), Some(Ok(y))) if x.replacen(&format!("{} {}", TRAIN_513_GUARD_GROW, n), "", 1) == *y), "ciclu: --garda-creste schimba doar cuvintele lui");
            assert!(board_refusal_hint(&row).is_none(), "ciclu: `{}`: fara motiv de refuz (P6-633)", row);
        }
        for bad in [
            format!("{} --garda-creste 250", a),
            format!("{} --garda-creste 250 --garda-scara", a),
            format!("{} --garda-scara --garda-creste 99", a),
            format!("{} --garda-scara --garda-creste 2001", a),
            format!("{} --garda-scara --garda-creste 0250", a),
            format!("{} --garda-scara --garda-creste x", a),
            format!("{} --garda-scara --garda-creste", a),
            format!("{} --garda-scara --garda-creste 250 --garda-creste 250", a),
            format!("{} --garda-scara --nefinit-unde --garda-creste 250", a),
        ] {
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-633 --garda-creste)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--garda-creste") || h.contains("--garda-scara") || h.contains("--nefinit-unde")), "ciclu: `{}`: motivul (P6-633 --garda-creste)", bad);
        }
    }
    // P6-634 (C-210 note 26 Dec 20:52 (ii), PREDAREA Cyber-GPU 522): `--din-deoparte N` = the very last two words, right
    // after `--nefinit-unde`; the row of the short probe (cand-834i's row + `--garda-creste 250`) is taken whole.
    {
        let a = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati";
        for row in [
            format!("{} --garda-scara --garda-creste 250 --nefinit-unde --din-deoparte 88000", a),
            format!("{} --garda-scara --nefinit-unde --din-deoparte 1", a),
            format!("{} --nefinit-unde --din-deoparte 600000", a),
        ] {
            let got = board_command(&row);
            assert!(got.as_ref().is_some_and(|x| x.as_ref().is_ok_and(|t| t.rsplit_once(TRAIN_513_FROM_ASIDE).is_some_and(|(h, _)| h.ends_with(TRAIN_513_NONFINITE_WHERE)))), "ciclu: `{}` trebuia primit (P6-634 --din-deoparte)", row);
            let n = row.rsplit(' ').next().unwrap_or("");
            let without = board_command(&row.replacen(&format!(" --din-deoparte {}", n), "", 1));
            assert!(matches!((&got, &without), (Some(Ok(x)), Some(Ok(y))) if x.strip_suffix(&format!("{}{}", TRAIN_513_FROM_ASIDE, n)) == Some(y.as_str())), "ciclu: --din-deoparte schimba doar sfarsitul randului");
            assert!(board_refusal_hint(&row).is_none(), "ciclu: `{}`: fara motiv de refuz (P6-634)", row);
        }
        for bad in [
            format!("{} --din-deoparte 88000", a),
            format!("{} --din-deoparte 88000 --nefinit-unde", a),
            format!("{} --nefinit-unde --din-deoparte 0", a),
            format!("{} --nefinit-unde --din-deoparte 600001", a),
            format!("{} --nefinit-unde --din-deoparte 088000", a),
            format!("{} --nefinit-unde --din-deoparte x", a),
            format!("{} --nefinit-unde --din-deoparte", a),
            format!("{} --nefinit-unde --din-deoparte 88000 --din-deoparte 88000", a),
            format!("{} --nefinit-unde --scara-513 8192 --din-deoparte 88000", a),
            format!("{} --nefinit-unde --din-deoparte 88000 --scara-513 8192", a),
        ] {
            assert!(board_command(&bad).is_some_and(|x| x.is_err()), "ciclu: `{}` trebuia refuzat (P6-634 --din-deoparte)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--din-deoparte") || h.contains("--nefinit-unde") || h.contains("--scara-513")), "ciclu: `{}`: motivul (P6-634 --din-deoparte)", bad);
        }
    }
    // P6-612 (C-210 22:05 (a) / 22:39 (1)): `--rata-pe-pas` = the very last word of all, with `--rata-kronos`, no checkpoints.
    {
        let m = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4";
        for row in [String::from(m), format!("{} --zone-comune", m), format!("{} --zone-comune --greutati-o-data", m)] {
            let with = format!("{} --rata-pe-pas", row);
            let got = board_command(&with);
            assert!(got.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.ends_with(TRAIN_513_LR_PER_STEP))), "ciclu: `{}` trebuia primit (P6-612)", with);
            assert!(matches!((&got, &board_command(&row)), (Some(Ok(a)), Some(Ok(b))) if a.strip_suffix(TRAIN_513_LR_PER_STEP) == Some(b.as_str())), "ciclu: --rata-pe-pas schimba doar sfarsitul randului");
            assert!(board_refusal_hint(&with).is_none());
        }
        for bad in [
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --rata-pe-pas",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --start-pachet --rata-pe-pas",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 2000 --punct-513 1000 --rata-kronos --rata-pe-pas",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --rata-kronos --nefinit-unde --rata-pe-pas",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --rata-kronos --rata-pe-pas --start-pachet",
            "--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 200 --rata-kronos --rata-pe-pas --rata-pe-pas",
        ] {
            let bad = format!("test-placa {}", bad);
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-612)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--rata-pe-pas")), "ciclu: `{}`: motivul (P6-612)", bad);
        }
        // board_test strips it first of all: the rest is the I9 text without the word.
        let t = board_command(&format!("{} --zone-comune --rata-pe-pas", m)).and_then(|r| r.ok()).unwrap_or_default();
        assert!(t.strip_suffix(TRAIN_513_LR_PER_STEP).is_some_and(|h| h.ends_with(TRAIN_513_SHARED_ZONES)));
    }
    // P6-613 (C-210 R-3, PREDAREA Cyber-GPU d52979c): `--fara-zone-moarte` right after the shared zones' words, before
    // `--nefinit-unde` / `--rata-pe-pas`, never with `--mareste-16`; without it the I9 text is byte for byte today's.
    {
        let m = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4";
        for zones in [" --zone-comune", " --zone-comune --greutati-o-data"] {
            for tail in ["", " --rata-pe-pas", " --nefinit-unde"] {
                let without = format!("{}{}{}", m, zones, tail);
                let with = format!("{}{} --fara-zone-moarte{}", m, zones, tail);
                let got = board_command(&with);
                assert!(got.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.contains(&format!("{}{}", zones, TRAIN_513_DEAD_ZONES_OUT)))), "ciclu: `{}` trebuia primit (P6-613)", with);
                assert!(matches!((&got, &board_command(&without)), (Some(Ok(a)), Some(Ok(b))) if a.replacen(TRAIN_513_DEAD_ZONES_OUT, "", 1) == *b), "ciclu: --fara-zone-moarte adauga doar cuvantul ({})", with);
                assert!(board_command(&without).is_some_and(|r| r.is_ok_and(|t| !t.contains("--fara-zone-moarte"))));
                assert!(board_refusal_hint(&with).is_none(), "ciclu: `{}` fara motiv de refuz (P6-613)", with);
            }
        }
        for bad in [
            format!("{} --fara-zone-moarte", m),
            format!("{} --fara-zone-moarte --zone-comune", m),
            format!("{} --zone-comune --fara-zone-moarte --fara-zone-moarte", m),
            format!("{} --zone-comune --fara-zone-moarte --greutati-o-data", m),
            format!("{} --zone-comune --fara-zone-moarte --mareste-16", m),
            format!("{} --zone-comune --rata-pe-pas --fara-zone-moarte", m),
        ] {
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-613)", bad);
            assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--fara-zone-moarte") || h.contains("--mareste-16") || h.contains("--rata-pe-pas")), "ciclu: `{}`: motivul (P6-613)", bad);
        }
    }
    // P6-622 (C-210 R-8, PREDAREA Cyber-GPU b6f38fa): `--p-impaturit` right after the zone words (or `--fara-zone-moarte`),
    // before `--garda-scara` / `--nefinit-unde` / `--rata-pe-pas`, never with `--mareste-16`; without it the I9 text is
    // byte for byte today's.
    {
        let m = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4";
        for zones in [" --zone-comune", " --zone-comune --greutati-o-data", " --zone-comune --greutati-o-data --fara-zone-moarte"] {
            for tail in ["", " --rata-pe-pas", " --nefinit-unde", " --garda-scara", " --garda-scara --rata-pe-pas"] {
                let without = format!("{}{}{}", m, zones, tail);
                let with = format!("{}{} --p-impaturit{}", m, zones, tail);
                let got = board_command(&with);
                assert!(got.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.contains(&format!("{}{}", zones, TRAIN_513_P_FOLDED)))), "ciclu: `{}` trebuia primit (P6-622)", with);
                assert!(matches!((&got, &board_command(&without)), (Some(Ok(a)), Some(Ok(b))) if a.replacen(TRAIN_513_P_FOLDED, "", 1) == *b), "ciclu: --p-impaturit adauga doar cuvantul ({})", with);
                assert!(board_command(&without).is_some_and(|r| r.is_ok_and(|t| !t.contains("--p-impaturit"))));
                assert!(board_refusal_hint(&with).is_none(), "ciclu: `{}` fara motiv de refuz (P6-622)", with);
            }
        }
        for bad in [
            format!("{} --p-impaturit", m),
            format!("{} --p-impaturit --zone-comune", m),
            format!("{} --zone-comune --p-impaturit --p-impaturit", m),
            format!("{} --zone-comune --p-impaturit --greutati-o-data", m),
            format!("{} --zone-comune --p-impaturit --fara-zone-moarte", m),
            format!("{} --zone-comune --p-impaturit --mareste-16", m),
            format!("{} --zone-comune --garda-scara --p-impaturit", m),
            format!("{} --zone-comune --rata-pe-pas --p-impaturit", m),
        ] {
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-622)", bad);
            assert!(
                board_refusal_hint(&bad).is_some_and(|h| h.contains("--p-impaturit") || h.contains("--mareste-16") || h.contains("--rata-pe-pas") || h.contains("--garda-scara") || h.contains("--fara-zone-moarte")),
                "ciclu: `{}`: motivul (P6-622)",
                bad
            );
        }
        // the night's row of the probe: board_test reads the word back (the switch is set only with the zones)
        let row = format!("{} --zone-comune --greutati-o-data --p-impaturit --rata-pe-pas", m);
        assert!(board_command(&row).is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --zone-comune --greutati-o-data --p-impaturit --rata-pe-pas"))));
    }
    // P6-632 (I16, PREDAREA Cyber-GPU 3bf1cf6): the economies over the grown model: `--mareste-16` may be followed by
    // `--fara-zone-moarte` and / or `--p-impaturit` (then `--garda-scara` ...); the I9 text = today's words + the new ones.
    {
        let m = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4";
        for zones in [" --zone-comune", " --zone-comune --greutati-o-data"] {
            for (extra, words) in [
                (" --fara-zone-moarte", alloc::vec![TRAIN_513_DEAD_ZONES_OUT]),
                (" --p-impaturit", alloc::vec![TRAIN_513_P_FOLDED]),
                (" --fara-zone-moarte --p-impaturit", alloc::vec![TRAIN_513_DEAD_ZONES_OUT, TRAIN_513_P_FOLDED]),
            ] {
                for tail in ["", " --garda-scara", " --nefinit-unde", " --garda-scara --rata-pe-pas"] {
                    let without = format!("{}{} --mareste-16{}", m, zones, tail);
                    let with = format!("{}{} --mareste-16{}{}", m, zones, extra, tail);
                    let got = board_command(&with);
                    assert!(got.as_ref().is_some_and(|r| r.is_ok()), "ciclu: `{}` trebuia primit (P6-632)", with);
                    let mut t = got.and_then(|r| r.ok()).unwrap_or_default();
                    for w in words.iter() {
                        assert!(t.contains(w), "ciclu: `{}`: cuvantul {} (P6-632)", with, w);
                        t = t.replacen(w, "", 1);
                    }
                    assert!(board_command(&without).is_some_and(|r| r.is_ok_and(|b| b == t)), "ciclu: `{}` adauga doar cuvintele (P6-632)", with);
                    assert!(board_refusal_hint(&with).is_none(), "ciclu: `{}` fara motiv de refuz (P6-632)", with);
                }
            }
        }
        for bad in [
            format!("{} --zone-comune --p-impaturit --mareste-16", m),
            format!("{} --zone-comune --fara-zone-moarte --mareste-16", m),
            format!("{} --zone-comune --mareste-16 --p-impaturit --fara-zone-moarte", m),
            String::from("test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --adunare-loturi-4 --zone-comune --mareste-16 --p-impaturit"),
        ] {
            assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-632)", bad);
            assert!(board_refusal_hint(&bad).is_some(), "ciclu: `{}`: motivul (P6-632)", bad);
        }
        // the I16 row of the request, word for word
        let i16 = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara";
        assert!(board_command(i16).is_some_and(|r| r.is_ok_and(|t| t.ends_with(&format!("{}{}{}{}{}", TRAIN_513_WEIGHTS_ONCE, TRAIN_513_DEAD_ZONES_OUT, TRAIN_513_P_FOLDED, TRAIN_513_GROW16, TRAIN_513_SCALE_GUARD))) && board_refusal_hint(i16).is_none()), "ciclu: randul I16 (P6-632)");
    }
    // P6-587 (C-210): `--pierderi-ferestre` = the very last word, right after `--ferestre-pachet` or `--faza-bucati`.
    for row in [format!("{} --pierderi-ferestre", PATCH_ROW), String::from("--baza --pas-q8-adunare-2 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --pierderi-ferestre")] {
        assert!(board_command(&format!("test-placa {}", row)).is_some_and(|r| r.is_ok_and(|t| t.ends_with(" --ferestre-pachet --pierderi-ferestre") || t.ends_with(" --faza-bucati --pierderi-ferestre"))), "ciclu: `{}` trebuia primit (P6-587)", row);
    }
    {
        let i9 = "c135 --pasi-513 1000 --punct-513 100 --ferestre-pachet --faza-bucati --pierderi-ferestre";
        let rest = i9.strip_suffix(TRAIN_513_WINDOW_LOSSES).and_then(|r| r.strip_suffix(TRAIN_513_PATCH_PHASE)).and_then(|r| r.strip_suffix(TRAIN_513_WINDOWS_PACKAGE));
        assert!(rest == Some("c135 --pasi-513 1000 --punct-513 100"));
    }
    for bad in [
        "--baza --lot-513 6 --pasi-513 100 --pierderi-ferestre",
        "--baza --lot-513 6 --pasi-513 100 --pierderi-ferestre --ferestre-pachet",
        "--baza --lot-513 6 --pasi-513 100 --ferestre-pachet --pierderi-ferestre --pierderi-ferestre",
        "--baza --lot-513 6 --pasi-513 100 --ferestre-pachet --ecran-ab --pierderi-ferestre",
        "--baza --lot-513 6 --pasi-513 100 --ferestre-pachet --pierderi-ferestre --ecran-ab",
        "--baza --lot-513 6 --pierderi-ferestre",
    ] {
        let bad = format!("test-placa {}", bad);
        assert!(board_command(&bad).is_some_and(|r| r.is_err()), "ciclu: `{}` trebuia refuzat (P6-587)", bad);
        assert!(board_refusal_hint(&bad).is_some_and(|h| h.contains("--pierderi-ferestre")), "ciclu: `{}`: motivul (P6-587)", bad);
    }
    assert!(board_refusal_hint("test-placa --baza --date-reale --lot-513 6 --pasi-513 100 --ferestre-pachet").is_some_and(|h| h.contains("--date-reale")));
    assert!(board_refusal_hint("test-placa --baza --lot-513 6 --ferestre-pachet").is_some_and(|h| h.contains("--ferestre-pachet")));
    assert!(board_refusal_hint("test-placa --baza --pasi-513 100 --ferestre-pachet --start-pachet").is_some_and(|h| h.contains("--ferestre-pachet")));
    {
        let i9 = "c135 --pas-q8-adunare-2 --pasi-513 1000 --punct-513 100 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet";
        let (rest, fp) = match i9.strip_suffix(TRAIN_513_WINDOWS_PACKAGE) { Some(x) => (x, true), None => ("", false) };
        let (rest, on) = match rest.strip_suffix(TRAIN_513_MICRO_DISTINCT) { Some(x) => (x, true), None => ("", false) };
        let (rest, sp) = match rest.strip_suffix(TRAIN_513_START_PACKAGE) { Some(x) => (x, true), None => ("", false) };
        let (rest, rk) = match rest.strip_suffix(TRAIN_513_LR_KRONOS) { Some(x) => (x, true), None => ("", false) };
        assert!(fp && on && sp && rk && split_steps_513(split_ckpt_513(rest).0) == ("c135 --pas-q8-adunare-2", Some(1000)));
    }
    {
        let i9 = "c135 --antrenare-513 --pasi-513 1000 --punct-513 100 --rata-kronos --start-pachet";
        let (rest, on) = match i9.strip_suffix(TRAIN_513_START_PACKAGE) { Some(x) => (x, true), None => ("", false) };
        let (rest, rk) = match rest.strip_suffix(TRAIN_513_LR_KRONOS) { Some(x) => (x, true), None => ("", false) };
        assert!(on && rk && split_steps_513(split_ckpt_513(rest).0) == ("c135 --antrenare-513", Some(1000)));
    }
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --norme-grupuri --rata-kronos").is_some_and(|h| h.contains("--norme-grupuri")));
    {
        let (rest, on) = match "c135 --antrenare-513 --pasi-513 1000 --punct-513 100 --rata-kronos".strip_suffix(TRAIN_513_LR_KRONOS) { Some(x) => (x, true), None => ("", false) };
        assert!(on && split_steps_513(split_ckpt_513(rest).0) == ("c135 --antrenare-513", Some(1000)));
    }
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --pasi-513 100 --lot-513 6").is_some_and(|h| h.contains("--pasi-513")));
    assert!(split_steps_513("c135 --antrenare-513 --lot-513 6 --pasi-513 1000") == ("c135 --antrenare-513 --lot-513 6", Some(1000)));
    // P6-410: `--norme-grupuri` = the very last word, only right after `--pasi-513 N`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri"))));
    for bad in ["--norme-grupuri", "--lot-513 6 --norme-grupuri", "--norme-grupuri --pasi-513 1000", "--pasi-513 1000 --norme-grupuri --norme-grupuri"] {
        assert!(board_command(&format!("test-placa --antrenare-mini --vram --antrenare-513 {}", bad)).is_some_and(|r| r.is_err()));
    }
    assert!(board_command("test-placa --antrenare-mini --vram --pasi-513 100 --norme-grupuri").is_some_and(|r| r.is_err()));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --lot-513 6 --norme-grupuri").is_some_and(|h| h.contains("--norme-grupuri")));
    assert!(board_refusal_hint("test-placa --antrenare-mini --vram --antrenare-513 --norme-grupuri --pasi-513 100").is_some_and(|h| h.contains("--norme-grupuri")));
    assert!(split_batch_513(split_steps_513("c135 --antrenare-513 --lot-513 6 --pasi-513 1000").0) == ("c135 --antrenare-513", Some(6)));
    assert!(split_steps_513("c135 --antrenare-513 --lot-513 6") == ("c135 --antrenare-513 --lot-513 6", None));
    // P6-195: `--proba-64k8` only right after `--cursa-mm`.
    assert!(board_command("test-placa --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm --proba-64k8") == Some(Ok(String::from("c135 --tablou-viteza --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm --proba-64k8"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --proba-64k8").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --proba-64k8 --cursa-mm").is_some_and(|r| r.is_err()));
    // P6-190: `--cursa-mm` only right after `--mm-placi` or `--colsum-impartit`.
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm") == Some(Ok(String::from("c135 --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --colsum-impartit --cursa-mm"))));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --cursa-mm").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --placi3 --mm-placi --cursa-mm --colsum-impartit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --cursa-mm").is_some_and(|r| r.is_err()));
    // P6-178: `--lot-ram` only right after `--vram`, alone after it.
    assert!(board_command("test-placa --antrenare-mini --vram --lot-ram") == Some(Ok(String::from("c135 --antrenare-mini --vram --lot-ram"))));
    assert!(board_command("test-placa --antrenare-mini --lot-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --pas-lipit --lot-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --antrenare-mini --vram --antrenare-513 --lot-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lot-ram").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --pas-aur --pas-aur").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --simplu --p8 --ln-nou").is_some_and(|r| r.is_err()));
    // P6-120: `--ln-vechi` in the same place as `--ln-nou`, alone among the four list choices.
    assert!(board_command("test-placa --ln-vechi") == Some(Ok(String::from("c135 --ln-vechi"))));
    assert!(board_command("test-placa --tablou --ln-vechi --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --ln-vechi --dieta2 --p8"))));
    assert!(board_command("test-placa --ln-nou --ln-vechi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-vechi --lipit").is_some_and(|r| r.is_err()));
    // P6-122 (C-158 point 3): `--k651` after the list choice, before `--dieta2`; never with the plain list.
    assert!(board_command("test-placa --k651") == Some(Ok(String::from("c135 --k651"))));
    assert!(board_command("test-placa --tablou --ln-nou --k651 --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --ln-nou --k651 --dieta2 --p8"))));
    assert!(board_command("test-placa --ln-vechi --k651") == Some(Ok(String::from("c135 --ln-vechi --k651"))));
    assert!(board_command("test-placa --simplu --k651").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit --k651").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --k651 --ln-nou").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --dieta2 --k651").is_some_and(|r| r.is_err()));
    assert!(k651_args("/usb/kronos/kronos_651_q8_0.kgr").join(" ") == "kronos --gpu --model /usb/kronos/kronos_651_q8_0.kgr --n 16 Buna ziua");
    let b = k651_block("j.txt", "valoare kt median simbol fara verificare (us) = 0x000015e0\nvaloare kv simboluri pe secunda x100 (procesor) = 0x00004a38\n");
    assert!(b.contains("5600 us (in asteptari") && b.contains("simboluri/s cu driverul: 190.00"), "test: blocul #651: {}", b);
    assert!(k651_block("j.txt", "valoare kt median simbol fara verificare (us) = 0x00001b58\n").contains("PESTE ~6 ms"), "test: #651 lent");
    assert!(board_command("test-placa --ln-vechi --tablou").is_some_and(|r| r.is_err()));
    // P6-120: the reference print by the kind of LayerNorm (cyber-gpu note C-157_P2d, point 1).
    let jl = |kind: u32, print: u32| format!("x valoare {} = {:#010x}\nx valoare kt amprenta logit-urilor (FNV-1a, toate pozitiile) = {:#010x}\n", crate::drivers::gpu_i14::KT_LIST, kind, print);
    let d = diet_block("/x", &jl(4, 0x46a0_7914), "");
    assert!(d.contains("LayerNorm nou (referinta 0x46a07914): ACEEASI"), "test: amprenta ln nou: {}", d);
    let d = diet_block("/x", &jl(1, 0x46a0_7914), "");
    assert!(d.contains("LayerNorm vechi (referinta 0xda9ae084): ALTA"), "test: amprenta ln vechi: {}", d);
    let d = diet_block("/x", &jl(3, 0x46a0_7914), "kronos --gpu: kt rularile: 2 rulari\n");
    assert!(d.contains("ultima rulare = LayerNorm nou (referinta 0x46a07914): ACEEASI") && d.contains("ambele rulari"), "test: amprenta doua rulari: {}", d);
    // P6-123: `--argmax-placa` after `--k651`, before `--dieta2`.
    assert!(board_command("test-placa --argmax-placa") == Some(Ok(String::from("c135 --argmax-placa"))));
    assert!(board_command("test-placa --tablou --ln-nou --k651 --argmax-placa --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --ln-nou --k651 --argmax-placa --dieta2 --p8"))));
    assert!(board_command("test-placa --simplu --argmax-placa") == Some(Ok(String::from("c135 --simplu --argmax-placa"))));
    assert!(board_command("test-placa --argmax-placa --k651").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --dieta2 --argmax-placa").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-placa --argmax-placa").is_some_and(|r| r.is_err()));
    // P6-128: `--ln-32` in the place of the list choices, alone among them; before `--k651`; not with `--argmax-fara-copie`.
    assert!(board_command("test-placa --ln-32") == Some(Ok(String::from("c135 --ln-32"))));
    assert!(board_command("test-placa --tablou --ln-32 --k651 --argmax-placa --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --ln-32 --k651 --argmax-placa --dieta2 --p8"))));
    assert!(board_command("test-placa --sferturi --ln-32").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-32 --ln-vechi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --k651 --ln-32").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-32 --argmax-fara-copie").is_some_and(|r| r.is_err()));
    let d = diet_block("/x", &jl(6, 0x1234_5678), "kronos --gpu: kt rularile: 2 rulari\n");
    assert!(d.contains("ultima rulare = lipita-ln-32 (referinta 0x6c8501f0): ALTA"), "test: amprenta ln-32: {}", d);
    // P6-135 (note C-157_P2i): `lipita-ln-32` alone is the default; `--lipita-ln` = the default until now, a list choice;
    // the argmax without the copy goes with the default and with `--lipita-ln` (one run each).
    assert!(board_command("test-placa --lipita-ln") == Some(Ok(String::from("c135 --lipita-ln"))));
    assert!(board_command("test-placa --tablou --lipita-ln --k651 --argmax-fara-copie --p8 --colsum") == Some(Ok(String::from("c135 --tablou --lipita-ln --k651 --argmax-fara-copie --p8 --colsum"))));
    assert!(board_command("test-placa --lipita-ln --ln-32").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-vechi --lipita-ln").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --k651 --lipita-ln").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --k651 --argmax-fara-copie") == Some(Ok(String::from("c135 --k651 --argmax-fara-copie"))));
    let d = diet_block("/x", &jl(7, 0x6c85_01f0), "");
    assert!(d.contains("amprenta fata de referinta: lipita-ln-32 (referinta 0x6c8501f0): ACEEASI"), "test: amprenta ln-32 singura: {}", d);
    assert!(d.contains("bit cu bit cu referinta listei care a rulat (lipita-ln-32)? DA: amprenta 0x6c8501f0"), "test: bit cu bit ln-32: {}", d);
    let d = diet_block("/x", &jl(4, 0x1111_2222), "");
    assert!(d.contains("(lipita-ln)? NU -> de vazut de Cyber-GPU: amprenta 0x11112222, referinta 0x46a07914"), "test: bit cu bit ln: {}", d);
    // P6-126: `--argmax-fara-copie` in the place of `--argmax-placa`, not with the two-run lists; P6-138: with `--dieta2`.
    assert!(board_command("test-placa --argmax-fara-copie") == Some(Ok(String::from("c135 --argmax-fara-copie"))));
    assert!(board_command("test-placa --tablou --k651 --argmax-fara-copie --p8") == Some(Ok(String::from("c135 --tablou --k651 --argmax-fara-copie --p8"))));
    assert!(board_command("test-placa --ln-vechi --argmax-fara-copie") == Some(Ok(String::from("c135 --ln-vechi --argmax-fara-copie"))));
    assert!(board_command("test-placa --argmax-placa --argmax-fara-copie").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-fara-copie --argmax-placa").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --sferturi --argmax-fara-copie").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --ln-nou --argmax-fara-copie").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipit --argmax-fara-copie").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-fara-copie --dieta2") == Some(Ok(String::from("c135 --argmax-fara-copie --dieta2"))));
    assert!(board_command("test-placa --tablou --k651 --argmax-fara-copie --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --k651 --argmax-fara-copie --dieta2 --p8"))));
    assert!(board_command("test-placa --dieta2 --argmax-fara-copie").is_some_and(|r| r.is_err()));
    // P6-145: `--lot` after `--dieta2` (or after `--argmax-fara-copie`), before `--p8`; only with the argmax without the copy
    // and the default list.
    assert!(board_command("test-placa --argmax-fara-copie --dieta2 --lot") == Some(Ok(String::from("c135 --argmax-fara-copie --dieta2 --lot"))));
    assert!(board_command("test-placa --argmax-fara-copie --lot") == Some(Ok(String::from("c135 --argmax-fara-copie --lot"))));
    assert!(board_command("test-placa --tablou --argmax-fara-copie --dieta2 --lot --p8") == Some(Ok(String::from("c135 --tablou --argmax-fara-copie --dieta2 --lot --p8"))));
    assert!(board_command("test-placa --lot").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-placa --dieta2 --lot").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --lipita-ln --argmax-fara-copie --lot").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-fara-copie --lot --dieta2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-fara-copie --p8 --lot").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --argmax-placa --dieta2 --p8") == Some(Ok(String::from("c135 --argmax-placa --dieta2 --p8"))));
    // P6-124: `--sferturi` in the place of the list choices, alone among them; before `--k651`.
    assert!(board_command("test-placa --sferturi") == Some(Ok(String::from("c135 --sferturi"))));
    assert!(board_command("test-placa --tablou --sferturi --k651 --argmax-placa --dieta2 --p8") == Some(Ok(String::from("c135 --tablou --sferturi --k651 --argmax-placa --dieta2 --p8"))));
    assert!(board_command("test-placa --ln-nou --sferturi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --sferturi --ln-vechi").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --sferturi --lipit").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --k651 --sferturi").is_some_and(|r| r.is_err()));
    let d = diet_block("/x", &jl(5, 0x1234_5678), "kronos --gpu: kt rularile: 2 rulari\n");
    assert!(d.contains("ultima rulare = lista lipita pe sferturi (lipita-32): fara referinta inca"), "test: amprenta sferturi: {}", d);
    // P6-119: `--dieta2` after the list choice, before `--p8`.
    assert!(board_command("test-placa --dieta2") == Some(Ok(String::from("c135 --dieta2"))));
    assert!(board_command("test-placa --ln-nou --dieta2 --p8") == Some(Ok(String::from("c135 --ln-nou --dieta2 --p8"))));
    assert!(board_command("test-placa --p8 --dieta2").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --dieta2 --simplu").is_some_and(|r| r.is_err()));
    assert!(board_command("test-placa --i9 c999").is_some_and(|r| r.is_err()));
    let rec = |s: &str| alloc::vec![String::from("gpu0: Bus Master pornit"), String::from(s)];
    assert!(recovery_passed(&rec("gpu0: C-103: pregatirea I6 trece din nou: `gpu lant` poate rula in aceeasi pornire")));
    assert!(!recovery_passed(&rec("gpu0: C-103: pregatirea I6 NU trece: tot pornire rece (cablul scos 30 s)")));
    assert!(!recovery_passed(&rec("gpu0: gpu recupereaza: exista doar pe stick-ul de test (optiunea gpu-scrie)")));
    assert!(decision_found("# Decizii\n- 2026-11-20 — ciclu-test activat (Adrian)\n"));
    // P6-96 (C-143 point 1): the exact form of Adrian's line in the hub's DECIZII.md of 18 Nov (bold, long dash).
    assert!(decision_found(
        "## 2026-11-18 17:48 · Adrian · teste pe placă fără el (ciclul automat C-105)\n- 2026-11-18 17:48 — **ciclu-test activat** (Adrian: „Da chei”, după ce `os-306` a trecut tot lanțul I0→I14 pe placa reală): înlocuiește explicit regula\n"
    ));
    assert!(!decision_found("## 2026-11-18 17:48 · ciclu-test activat\n"), "ciclu: un titlu nu e o decizie");
    // P6-251: the 1 800 s request only with its own decision line.
    assert!(long_boost_found("# Decizii\n- 2026-11-27 — viteza maxima 1800 s aprobata (Adrian)\n"));
    assert!(!long_boost_found("## viteza maxima 1800 s aprobata\n"));
    assert!(!long_boost_found("- 2026-11-20 — ciclu-test activat (Adrian)\n- viteza maxima 600 s\n"));
    assert!(!decision_found("# Decizii\n- Teste complet automate: directia aprobata, fara activare\n"));
    assert!(!decision_found("ciclu-test activat\n"), "ciclu: doar un rand de decizie (`- `) conteaza");
    let s = State { phase: Phase::TestStarted, id: String::from("K-12"), tag: String::from("os-300"), i9: String::from("c133"), row: None, started: None };
    let text = state_text(&s);
    assert!(parse_state(&text) == Some(s.clone()), "ciclu: starea citita inapoi");
    // P6-351 step 3: a queue cycle keeps its row through the restart; a bad `rand=` line is dropped (then no row).
    let q = State { phase: Phase::Test, id: String::from("Q-4"), tag: String::from("cand-597a"), i9: String::from(I9_DEFAULT), row: Some(String::from("test-placa --tablou-viteza")), started: Some(1_796_000_000) };
    assert!(parse_state(&state_text(&q)) == Some(q.clone()), "ciclu: starea unui ciclu din coada citita inapoi");
    // P6-351 step 4: the cycle's start time and the longest it may take.
    assert!(state_text(&q).contains("inceput=1796000000\n"));
    assert!(parse_state("faza=test\ncomanda=Q-4\nversiune=os-1\ninceput=abc\n").is_some_and(|x| x.started.is_none()));
    assert_eq!(parse_max_min(""), MAX_MIN_DEFAULT);
    assert_eq!(parse_max_min("# coada\ntimp_maxim_min=120\n"), 120);
    assert_eq!(parse_max_min("timp_maxim_min=5\n"), MAX_MIN_DEFAULT, "ciclu: sub 15 min nu se primeste");
    assert_eq!(parse_max_min("timp_maxim_min=9000\ntimp_maxim_min=45\n"), 45);
    assert_eq!(parse_max_min("timp_maxim_min=-3\n"), MAX_MIN_DEFAULT);
    let t0 = 1_796_000_000u64;
    assert_eq!(too_long(Some(t0), Some(t0 + 90 * 60), 90), None, "ciclu: exact la limita nu e depasit");
    assert_eq!(too_long(Some(t0), Some(t0 + 91 * 60), 90), Some(91));
    assert_eq!(too_long(Some(t0), Some(t0 + 30 * 3600), 90), Some(1800), "ciclu: calculatorul oprit peste noapte");
    assert_eq!(too_long(Some(t0), Some(t0 - 600), 90), None, "ciclu: ceasul dat inapoi nu opreste ciclul");
    assert_eq!(too_long(None, Some(t0), 90), None);
    assert_eq!(too_long(Some(t0), None, 90), None);
    assert!(command_of(&q) == "coada Q-4: test-placa --tablou-viteza (cand-597a)");
    assert!(parse_state("faza=test\ncomanda=Q-4\nversiune=os-1\nrand=rm -r /\n").is_some_and(|x| x.row.is_none()));
    // P6-453: a line of the automatic list is kept as the row; a watchdog probe is not.
    assert!(parse_state("faza=test\ncomanda=Q-5\nversiune=os-1\nrand=antrenare model-513\n").is_some_and(|x| x.row.as_deref() == Some("antrenare model-513")));
    assert!(parse_state("faza=test\ncomanda=Q-5\nversiune=os-1\nrand=paznic proba\n").is_some_and(|x| x.row.is_none()));
    assert!(command_of(&s) == "ciclu-test os-300 --i9 c133");
    // A state written by os-306 (no i9 line) reads back with the default.
    let old = parse_state("faza=test\ncomanda=K-3\nversiune=os-306\n");
    assert!(old.as_ref().is_some_and(|o| o.i9 == "c135") && old.as_ref().is_some_and(|o| command_of(o) == "ciclu-test os-306"));
    assert!(parse_state("faza=altceva\ncomanda=K-1\nversiune=os-1\n").is_none() && parse_state("faza=test\n").is_none());
    use AtBoot::*;
    for (st, trial, ret, want) in [
        (None, false, false, Nothing),
        (None, true, true, Nothing),
        (Some(Phase::Update), false, false, UpdateCut),
        (Some(Phase::Update), true, false, UpdateCut),
        (Some(Phase::Test), true, false, WaitThenTest),
        (Some(Phase::Test), false, false, Test),
        (Some(Phase::Test), false, true, NotConfirmed),
        (Some(Phase::Test), true, true, NotConfirmed),
        (Some(Phase::TestStarted), false, false, FellDuringTest),
        (Some(Phase::TestStarted), true, false, FellDuringTest),
    ] {
        assert!(decide(st, trial, ret) == want, "ciclu: decide({:?}, {}, {})", st, trial, ret);
    }
    // P6-312 (Cyber-GPU note C-157_OS553): with `--pas-q8-v2` the profile names the roundings `q8_cols_t_v2`;
    // nothing else is renamed and the count stays.
    {
        use nvidia_ga104::q8_train::Q8Kind as K;
        // P6-314 (os-554): the weight copies on `q8_cols_t` (144 launches per step) are renamed too.
        let k = alloc::vec![K::Same, K::Weight { prog: "q8_rows" }, K::Weight { prog: "q8_cols_t" }, K::Round { prog: "q8_cols_t" }, K::Round { prog: "q8_rows" }, K::Product { prog: "q8_cols_t" }, K::LnQ8];
        let r = crate::drivers::gpu_i14::q8_label_v2(k);
        let want = [K::Same, K::Weight { prog: "q8_rows" }, K::Weight { prog: "q8_cols_t_v2" }, K::Round { prog: "q8_cols_t_v2" }, K::Round { prog: "q8_rows" }, K::Product { prog: "q8_cols_t" }, K::LnQ8];
        assert!(r.len() == want.len() && r.iter().zip(want.iter()).all(|(a, b)| a == b), "ciclu: eticheta q8_cols_t_v2 in profil (P6-312)");
    }
    crate::info!("test: ciclu-test: eticheta q8_cols_t_v2 in profil (P6-312, P6-314: si copiile greutatilor) OK");
    crate::info!("test: ciclu-test: forma (cu --i9, implicit c135), test-placa, recuperarea, randul real din DECIZII.md, starea si fazele dupa repornire OK");
}
