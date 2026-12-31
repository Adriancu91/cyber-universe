//! P6-463 (command C-200, Adrian 14 Dec 07:36-07:38): the emergency stop through the hub. A kernel thread, started at
//! every boot in the OS (before the automatic list, whatever the list, the board agent or the live channel do), reads
//! `live/urgenta.md` of the hub (branch `main`, written ONLY by the command centre) about every 2 minutes with the
//! stick's token, and answers on the same line, like the agent's channel (`user/src/agent_cmds.rs`):
//!
//! ```text
//! - 7 · nou · opreste · temperatura          (the centre)
//! - 7 · preluat · opreste · temperatura · 2026-12-14 09:10            (the OS, before it acts)
//! - 7 · gata · opreste · temperatura · 2026-12-14 09:12 · rezultat: …  (the OS, before the restart)
//! ```
//!
//! The three levels (C-200). NONE switches the computer off: each ends with a RESTART, so the workstation comes back
//! to Windows (the BIOS's first choice today), to Kronos and to the bridge; a failed restart tries again, never "halt".
//!  1. `opreste` — the safe stop: the #513 training ends after the step in progress, at its checkpoint (the same path
//!     as the recipe's budget, P6-435 f: `stop_asked` is read where the budget is), the board command writes its report,
//!     the automatic list runs no further row and is closed; then the reports go to the hub, `gata`, restart.
//!     If the work has not ended after 6 min, the Esc path (`telecomanda::request_training_stop`); after 9 min the OS
//!     ends as level 2 (the centre's level 3 comes only after 10 min).
//!  2. `opreste-acum` — no new checkpoint (the last good one stays): the Esc path for a running board step (at most
//!     20 s), a line "oprit de urgenta" on the stick (the list's report, the journal), the list closed, every disk
//!     flushed, `gata`, restart.
//!  3. `reporneste` — the journal line, then the immediate restart through 0xCF9 first (nothing waits for the network);
//!     its `gata` is written at the next boot in the OS (the journal says it was taken).
//!
//! No signature (the three only stop and restart: nothing starts, nothing writes to the board, nothing is deleted).
//! A number runs once: the stick journal `urgenta.txt` (kernel-only, like `agent-placa.txt`) gets `<nr> <nivel> incepe`
//! BEFORE anything else, and a `nou` line whose number is not larger than every number taken is `refuzat`. Any other
//! level word is `refuzat`. Without the token or the network the thread says so on the screen, in the log and in the
//! list's report at boot (so the centre knows at once that the board is not covered).
//!
//! In a virtual machine (the hypervisor bit of CPUID, e.g. the OS in QEMU on TUF) the thread does not listen unless
//! `<hub>/urgenta-si-in-vm` is on the stick: a request for the workstation must not restart another machine.
//! P6-582 (C-206 p. 6, Adrian 22 Dec 12:09-12:13): the same levels 1 and 2 asked through the Claude bridge (`opreste-urgent`,
//! [`from_bridge`]), for when the hub is slow or the centre speaks through claude.ai: no hub number (the journal line says
//! `punte`), nothing written to `live/urgenta.md`; it starts 2 s after the bridge's answer, in its own thread (so it ends even
//! when this file's listener is off: no token, a virtual machine), and ends as a hub request does: the list closed, the
//! reports to the hub, every disk flushed, restart. Refused when nothing works (that is `reporneste`) or a stop is in progress.
//!
//! Idea: the remote kill switches of unattended labs and the agent channel's line format; our own code.

#![cfg_attr(feature = "qemu-test", allow(dead_code))]

use super::{auto, coada, raport};
use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// The centre's file in the hub (branch main).
pub const HUB_FILE: &str = "live/urgenta.md";
/// The stick journal of the numbers taken (kernel-only: `proc::rights::KERNEL_ONLY_NAMES`).
pub const JOURNAL: &str = "urgenta.txt";
/// The stick file that lets the thread listen inside a virtual machine too.
pub const IN_VM: &str = "urgenta-si-in-vm";
const SEP: &str = " \u{b7} ";
/// The pause between two reads of the hub (C-200: "~2 min"); 1 min while a level-1 stop is in progress.
const ROUND_MS: u64 = 120_000;
const ROUND_STOPPING_MS: u64 = 60_000;
/// Level 1: the Esc path after this long, and the end as level 2 after this long (C-200: target 5 min; level 3 at 10).
const STOP_ESC_MS: u64 = 6 * 60_000;
const STOP_FORCE_MS: u64 = 9 * 60_000;
/// Level 2: at most this long for a running board step to stop by the Esc path.
const NOW_WAIT_MS: u64 = 20_000;
const RESULT_MAX: usize = 240;

/// P6-582: a stop asked through the bridge is in progress (its number is 0) and its level (1 or 2).
static BY_BRIDGE: AtomicBool = AtomicBool::new(false);
static BRIDGE_LEVEL: AtomicU32 = AtomicU32::new(0);
/// P6-582: the bridge's answer leaves first.
const BRIDGE_AFTER_MS: u64 = 2_000;

/// The three levels of C-200.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Stop,
    StopNow,
    Restart,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Stop => "opreste",
            Level::StopNow => "opreste-acum",
            Level::Restart => "reporneste",
        }
    }
    pub fn from_word(w: &str) -> Option<Level> {
        match w {
            "opreste" => Some(Level::Stop),
            "opreste-acum" => Some(Level::StopNow),
            "reporneste" => Some(Level::Restart),
            _ => None,
        }
    }
}

/// One request line of the file: `- <nr> · <stare> · <nivel>[ · <motiv>][ · …]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Req {
    /// The index of the line in the file.
    pub line: usize,
    pub nr: u32,
    pub state: String,
    pub level: String,
    pub reason: String,
}

/// The request lines of `md`; every other line (titles, notes, examples in ``` blocks) is ignored.
pub fn parse(md: &str) -> Vec<Req> {
    let mut out = Vec::new();
    let mut in_code = false;
    for (i, l) in md.lines().enumerate() {
        if l.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let Some(rest) = l.trim_end().strip_prefix("- ") else { continue };
        let mut parts = rest.split('\u{b7}').map(str::trim);
        let (Some(nr), Some(state), Some(level)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(nr) = nr.trim_matches('`').parse::<u32>().ok().filter(|n| *n > 0) else { continue };
        let reason = parts.next().unwrap_or("");
        out.push(Req { line: i, nr, state: String::from(state), level: String::from(level.trim_matches('`')), reason: String::from(reason) });
    }
    out
}

/// The largest number in the journal (lines `<nr> …`), 0 for none.
pub fn last_taken(journal: &str) -> u32 {
    journal.lines().filter_map(|l| l.split_whitespace().next()?.parse::<u32>().ok()).max().unwrap_or(0)
}

/// The journal's last line for `nr` (what happened to it), if it was taken.
pub fn journal_note(journal: &str, nr: u32) -> Option<String> {
    journal.lines().filter(|l| l.split_whitespace().next().and_then(|w| w.parse::<u32>().ok()) == Some(nr)).last().map(|l| String::from(l.trim()))
}

/// What to do with one line.
#[derive(Debug, PartialEq)]
pub enum Decision {
    /// Not ours to touch (done, refused, or the one this boot is working on).
    Skip,
    /// A new request: act on it.
    Take(Level),
    /// Refused, with the reason (written back as `refuzat`).
    Refuse(String),
    /// Taken before a restart and never marked `gata` in the hub: mark it now (the journal's note).
    DoneEarlier(String),
}

/// The decision for one line, from the stick journal (`active` = the number this boot is working on now).
pub fn decide(r: &Req, journal: &str, active: u32) -> Decision {
    if r.nr == active {
        return Decision::Skip;
    }
    match r.state.as_str() {
        "nou" | "preluat" => {}
        _ => return Decision::Skip,
    }
    if let Some(note) = journal_note(journal, r.nr) {
        // Taken here before a restart and never marked in the hub (level 3, or a write that failed): `gata` now. A line
        // put back to `nou` after its `gata` is a copy: refused, it never runs twice.
        let finished = note.split_whitespace().nth(1) == Some("gata");
        if r.state == "nou" && finished {
            return Decision::Refuse(format!("numar deja folosit: {} a rulat ({}); o cerere ruleaza o singura data", r.nr, short(&note)));
        }
        return Decision::DoneEarlier(note);
    }
    if r.state == "preluat" {
        // Taken by nobody we know (the journal has no line for it): a hand edit; left alone.
        return Decision::Skip;
    }
    let Some(level) = Level::from_word(&r.level) else {
        return Decision::Refuse(format!("nivel necunoscut `{}`: doar opreste, opreste-acum, reporneste", short(&r.level)));
    };
    let last = last_taken(journal);
    if r.nr <= last {
        return Decision::Refuse(format!("numar vechi sau repetat: {} (ultimul luat: {}); o cerere ruleaza o singura data", r.nr, last));
    }
    Decision::Take(level)
}

/// A result on one line, short, without the separator.
pub fn short(text: &str) -> String {
    let one: String = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ").replace('\u{b7}', "-");
    if one.len() <= RESULT_MAX {
        return one;
    }
    let mut end = RESULT_MAX;
    while !one.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} \u{2026}", &one[..end])
}

/// `md` with the line of request `nr` (state `from`) rewritten to `state` (+ time and result). None when that line is
/// no longer there in that state (the centre changed it meanwhile): then nothing is written.
pub fn set_state(md: &str, nr: u32, from: &str, state: &str, stamp: &str, result: Option<&str>) -> Option<String> {
    let reqs = parse(md);
    let r = reqs.iter().find(|r| r.nr == nr)?;
    if r.state != from {
        return None;
    }
    let mut line = format!("- {}{}{}{}{}", nr, SEP, state, SEP, r.level);
    if !r.reason.is_empty() {
        line.push_str(SEP);
        line.push_str(&r.reason);
    }
    line.push_str(SEP);
    line.push_str(stamp);
    if let Some(res) = result {
        line.push_str(SEP);
        line.push_str("rezultat: ");
        line.push_str(&short(res));
    }
    let mut out = String::new();
    for (i, l) in md.lines().enumerate() {
        out.push_str(if i == r.line { &line } else { l });
        out.push('\n');
    }
    if !md.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------------------------------
// The thread.

/// A level-1 stop is in progress (read by the #513 training loop where the recipe's budget is, and by the list).
static STOP: AtomicBool = AtomicBool::new(false);
/// The number this boot is working on (0 = none), and since when (uptime ms).
static ACTIVE: AtomicU32 = AtomicU32::new(0);
static SINCE_MS: AtomicU64 = AtomicU64::new(0);
/// The Esc path was asked once (level 1 after 6 min).
static ESC_ASKED: AtomicBool = AtomicBool::new(false);
/// The end (gata + restart) is being written: one caller only.
static FINISHING: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
/// What the boot line says (`activa` / why not), for `urgenta stare`.
static STATUS: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);

/// Whether a level-1 stop asks the running work to end at its next safe point.
pub fn stop_asked() -> bool {
    STOP.load(Ordering::Acquire)
}

/// The stick folder of the hub (`/etc/hub` in the QEMU test).
fn dir() -> &'static str {
    #[cfg(feature = "test-urgenta")]
    return "/etc/hub";
    #[cfg(not(feature = "test-urgenta"))]
    return super::hubcmd::dir();
}

fn token_path() -> &'static str {
    #[cfg(feature = "test-urgenta")]
    return "/etc/github.token";
    #[cfg(not(feature = "test-urgenta"))]
    return raport::hub_paths().1;
}

fn stamp() -> String {
    crate::drivers::rtc::now()
        .map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("ora necitita"))
}

fn now_ms() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

/// The CPUID hypervisor bit (leaf 1, ECX bit 31): set inside QEMU / KVM / other virtual machines.
fn in_vm() -> bool {
    // CPUID leaf 1 exists on every x86_64 processor; it only reads identification bits.
    let ecx = core::arch::x86_64::__cpuid(1).ecx;
    ecx & (1 << 31) != 0
}

fn journal_path() -> String {
    format!("{}/{}", dir(), JOURNAL)
}

fn journal_text() -> String {
    String::from_utf8_lossy(&fs::read_all(&journal_path()).unwrap_or_default()).into_owned()
}

/// One line in the stick journal, flushed at once (before the action it announces).
fn journal_add(line: &str) {
    let d = dir();
    if fs::kind(d).is_err() {
        let _ = fs::create(d, Kind::Dir);
    }
    let path = journal_path();
    if fs::kind(&path).is_err() {
        let _ = fs::create(&path, Kind::File);
    }
    let at = fs::size(&path).unwrap_or(0);
    let _ = fs::write(&path, at, format!("{}\n", line).as_bytes());
    let _ = fs::flush(&path);
}

fn set_status(text: &str) {
    *STATUS.lock() = Some(String::from(text));
}

/// The boot line (`urgenta stare` shows it again).
pub fn status() -> String {
    STATUS.lock().clone().unwrap_or_else(|| String::from("oprire de urgenta: se porneste (astept reteaua si hub-ul)"))
}

/// Screen, serial, log, and the running list's report.
fn tell(text: &str) {
    auto::say(&format!("{}\n", text));
    auto::progress(text);
}

/// At boot, before the automatic list (`main.rs`): the listening thread, once.
pub fn start_at_boot() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::sched::spawn_system(listen);
}

/// Whether the board or the automatic list still works.
fn work_running() -> bool {
    crate::net::telecomanda::board_running() || auto::list_in_loop()
}

fn listen() {
    if in_vm() && fs::kind(&format!("{}/{}", dir(), IN_VM)).is_err() {
        let t = format!("oprire de urgenta: NU asculta: masina virtuala (fara {}/{}); placa reala o are pornita", dir(), IN_VM);
        set_status(&t);
        crate::info!("{}", t);
        return;
    }
    if fs::kind(token_path()).is_err() {
        let t = format!("oprire de urgenta: NU e activa: lipseste {} (hub-ul nu se poate citi; pasii: docs/USB.md)", token_path());
        set_status(&t);
        tell(&t);
        return;
    }
    // The network: DHCP gets at most 60 s before the first line says it is missing (then it keeps trying).
    let deadline = now_ms() + 60_000;
    while !crate::net::ready() && now_ms() < deadline {
        crate::sched::sleep_ms(500);
    }
    if !crate::net::ready() {
        let t = "oprire de urgenta: NU e activa inca: reteaua nu are adresa (incerc din nou la fiecare runda)";
        set_status(t);
        tell(t);
    }
    let mut said_active = false;
    let mut last_err = String::new();
    let mut next_round = 0u64;
    let mut missed = 0u32;
    loop {
        if now_ms() >= next_round {
            let got = round();
            // P6-472 (C-201 p.2 d): the rounds missed in a row show in the report (`pe parcurs`): at the 3rd, then every
            // 10th, and once more when the hub is read again.
            match &got {
                Ok(()) if missed >= MISSED_ROUNDS_SAY => {
                    tell(&format!("oprire de urgenta: hub-ul citit din nou dupa {} runde ratate la rand (~{} min neacoperiti)", missed, missed as u64 * ROUND_MS / 60_000));
                    missed = 0;
                }
                Ok(()) => missed = 0,
                Err(e) => {
                    missed += 1;
                    if missed_say(missed) {
                        tell(&format!("oprire de urgenta: NEACOPERIT: hub-ul necitit {} runde la rand (~{} min; ultima: {}); ore-max si limitele listei merg si fara hub", missed, missed as u64 * ROUND_MS / 60_000, e));
                    }
                }
            }
            match got {
                Ok(()) => {
                    if !said_active {
                        said_active = true;
                        let t = format!("oprire de urgenta: activa (hub {}, la ~{} min) \u{b7} ore-max: {}", HUB_FILE, ROUND_MS / 60_000, ore_max_text());
                        set_status(&t);
                        tell(&t);
                    }
                    last_err.clear();
                }
                Err(e) => {
                    if e != last_err {
                        let t = format!("oprire de urgenta: hub-ul nu s-a citit: {} (incerc la runda urmatoare)", e);
                        if !said_active {
                            set_status(&t);
                        }
                        tell(&t);
                        last_err = e;
                    }
                }
            }
            next_round = now_ms() + if stop_asked() { ROUND_STOPPING_MS } else { ROUND_MS };
        }
        tick();
        crate::sched::sleep_ms(test_tick_ms());
    }
}

#[cfg(feature = "test-urgenta")]
fn test_tick_ms() -> u64 {
    100
}
#[cfg(not(feature = "test-urgenta"))]
fn test_tick_ms() -> u64 {
    2_000
}

/// The level-1 stop in progress: done when the work ended; the Esc path at 6 min; the end as level 2 at 9 min.
fn tick() {
    if !stop_asked() || FINISHING.load(Ordering::Acquire) {
        return;
    }
    let nr = ACTIVE.load(Ordering::Acquire);
    let elapsed = now_ms().saturating_sub(SINCE_MS.load(Ordering::Acquire));
    if !work_running() {
        finish(nr, Level::Stop, &format!("oprire sigura dupa {} s: lucrul s-a incheiat (punctul de control si raportul scrise de el)", elapsed / 1000));
        return;
    }
    if elapsed >= STOP_ESC_MS && !ESC_ASKED.swap(true, Ordering::AcqRel) {
        let r = crate::net::telecomanda::request_training_stop();
        tell(&format!("oprire de urgenta ({}): dupa {} min lucrul nu s-a incheiat: calea Esc ({})", who(nr), STOP_ESC_MS / 60_000, if r.is_ok() { "ceruta" } else { "nu ruleaza nimic pe placa" }));
    }
    if elapsed >= STOP_FORCE_MS {
        tell(&format!("oprire de urgenta ({}): dupa {} min lucrul tot nu s-a incheiat: inchei ca la nivelul 2 (fara punct nou)", who(nr), STOP_FORCE_MS / 60_000));
        stop_now_end(nr, "nivelul 1 nu s-a incheiat in 9 min: incheiat ca nivelul 2");
    }
}

/// One read of the hub file and the answers. `Err` = the file could not be read.
fn round() -> Result<(), String> {
    if !crate::net::ready() {
        return Err(String::from("reteaua nu are adresa"));
    }
    let d = dir();
    if fs::kind(d).is_err() && fs::create(d, Kind::Dir).is_err() {
        return Err(format!("nu pot face {}", d));
    }
    let local = format!("{}/urgenta.md", d);
    let Some(md) = coada::fetch(HUB_FILE, &local)? else {
        return Ok(()); // not in the hub yet: nothing asked
    };
    let active = ACTIVE.load(Ordering::Acquire);
    let mut reqs: Vec<Req> = parse(&md);
    reqs.sort_by_key(|r| r.nr);
    let mut seen: Vec<u32> = Vec::new();
    for r in reqs {
        if seen.contains(&r.nr) {
            continue; // a number twice: only its first line counts
        }
        seen.push(r.nr);
        match decide(&r, &journal_text(), active) {
            Decision::Skip => {}
            Decision::Refuse(why) => {
                tell(&format!("oprire de urgenta: cererea {} REFUZATA: {}", r.nr, why));
                let _ = write_state(r.nr, &r.state, "refuzat", Some(&why));
            }
            Decision::DoneEarlier(note) => {
                let _ = write_state(r.nr, &r.state, "gata", Some(&format!("(scris dupa repornire) {}", note)));
            }
            Decision::Take(level) => take(r.nr, level, &r.reason),
        }
    }
    Ok(())
}

/// The line of request `nr` in the hub, read again first (the newest copy), from `from` to `state`.
fn write_state(nr: u32, from: &str, state: &str, result: Option<&str>) -> Result<(), String> {
    let local = format!("{}/urgenta.md", dir());
    let md = coada::fetch(HUB_FILE, &local)?.ok_or_else(|| format!("{} nu e in hub", HUB_FILE))?;
    let Some(new) = set_state(&md, nr, from, state, &stamp(), result) else {
        return Err(format!("randul {} nu mai e `{}` in hub (l-a schimbat centrul)", nr, from));
    };
    let out = format!("{}/urgenta-trimis.md", dir());
    let _ = fs::remove(&out);
    fs::create(&out, Kind::File).map_err(|e| format!("{}: {}", out, e.message()))?;
    fs::write(&out, 0, new.as_bytes()).map_err(|e| format!("{}: {}", out, e.message()))?;
    let _ = fs::flush(&out);
    let code = match crate::proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "--urgenta", &out]) {
        Ok(id) => crate::proc::wait(id),
        Err(e) => return Err(format!("/bin/gh-trimite nu porneste: {}", e.message())),
    };
    if code == 0 { Ok(()) } else { Err(format!("gh-trimite --urgenta: codul {}", code)) }
}

fn take(nr: u32, level: Level, reason: &str) {
    // The journal first: a line copied again, or put back to `nou`, never runs twice.
    journal_add(&format!("{} {} incepe {} {}", nr, level.word(), stamp(), short(reason)));
    let busy = work_running();
    tell(&format!(
        "OPRIRE DE URGENTA (C-200) ceruta din hub: cererea {}, nivelul {}, motiv: {}{}",
        nr,
        level.word(),
        if reason.is_empty() { "-" } else { reason },
        if busy { " (lucreaza: placa sau lista)" } else { " (nimic nu lucreaza)" }
    ));
    if level != Level::Restart {
        if let Err(e) = write_state(nr, "nou", "preluat", None) {
            tell(&format!("oprire de urgenta {}: `preluat` nu s-a scris in hub: {} (continui)", nr, e));
        }
    }
    match level {
        Level::Stop => {
            if stop_asked() {
                // A second level-1 request while one is in progress joins it.
                let first = ACTIVE.load(Ordering::Acquire);
                journal_add(&format!("{} gata {} alaturata opririi {}", nr, stamp(), first));
                let _ = write_state(nr, "preluat", "gata", Some(&format!("alaturata opririi {} in curs", first)));
                return;
            }
            ACTIVE.store(nr, Ordering::Release);
            SINCE_MS.store(now_ms(), Ordering::Release);
            STOP.store(true, Ordering::Release);
            tick();
        }
        Level::StopNow => {
            ACTIVE.store(nr, Ordering::Release);
            stop_now_end(nr, "fara punct de control nou (ramane ultimul bun)");
        }
        Level::Restart => {
            ACTIVE.store(nr, Ordering::Release);
            crate::warn!("oprire de urgenta {}: repornire imediata (0xCF9), fara alt pas", nr);
            restart(nr, Level::Restart);
        }
    }
}

/// Level 2 (and level 1 after 9 min): the Esc path for a running step (at most 20 s), the line on the stick, the list
/// closed, every disk flushed, `gata`, restart.
fn stop_now_end(nr: u32, what: &str) {
    if crate::net::telecomanda::request_training_stop().is_ok() {
        let until = now_ms() + NOW_WAIT_MS;
        while crate::net::telecomanda::board_running() && now_ms() < until {
            crate::sched::sleep_ms(200);
        }
    }
    let line = format!("oprit de urgenta (C-200, {}): {}", who(nr), what);
    auto::progress(&line);
    auto::close_for_emergency(&line);
    finish(nr, Level::StopNow, &line);
}

/// The common end: the journal, the reports to the hub, `gata`, every disk flushed, restart.
fn finish(nr: u32, level: Level, text: &str) {
    if FINISHING.swap(true, Ordering::AcqRel) {
        park();
    }
    // nr 0 = an automatic limit of the list (P6-464): no request number, nothing in the journal or the hub file.
    if nr > 0 {
        journal_add(&format!("{} gata {} {}", nr, stamp(), short(text)));
    } else if BY_BRIDGE.load(Ordering::Acquire) {
        journal_add(&format!("punte gata {} {}", stamp(), short(text)));
    }
    if level == Level::Stop {
        auto::close_for_emergency(&format!("oprire de urgenta (C-200, {}): {}", who(nr), text));
    }
    if cfg!(not(any(feature = "test-urgenta", feature = "test-auto"))) {
        super::emit_capture_begin();
        raport::send_to_hub();
        let _ = super::emit_capture_end();
    }
    if nr > 0 {
        let sent = write_state(nr, "preluat", "gata", Some(&format!("{}; repornesc (Windows revine)", text)));
        tell(&format!("oprire de urgenta {}: gata ({}); `gata` in hub: {}", nr, text, match &sent { Ok(()) => String::from("da"), Err(e) => format!("NU ({}; se scrie la urmatoarea pornire in OS)", e) }));
    } else {
        tell(&format!("oprire de urgenta ({}): gata ({}); repornesc (Windows revine)", who(nr), text));
    }
    restart(nr, level);
}

/// Restart, never a power-off: every disk flushed (not for level 3), then the reset paths, 0xCF9 first for level 3.
fn restart(nr: u32, level: Level) {
    if level != Level::Restart {
        crate::info!("oprire de urgenta ({}): {}", who(nr), fs::flush_all());
    }
    #[cfg(feature = "test-urgenta")]
    {
        crate::info!("test: urgenta: AS REPORNI acum ({}, nivelul {}, {})", who(nr), level.word(), if level == Level::Restart { "0xCF9 intai" } else { "repornire normala" });
        test_reset_after_restart();
        return;
    }
    #[cfg(not(feature = "test-urgenta"))]
    {
        crate::info!("oprire de urgenta ({}): repornesc ({})", who(nr), level.word());
        if level == Level::Restart {
            crate::power::reboot_cf9_first()
        } else {
            crate::power::reboot(None)
        }
    }
}

/// The words for who asked: a hub request or the list's automatic limit.
fn who(nr: u32) -> String {
    if nr > 0 {
        format!("cererea {}", nr)
    } else if BY_BRIDGE.load(Ordering::Acquire) {
        String::from("cererea prin punte")
    } else {
        String::from("limita automata a listei")
    }
}

/// A second caller of `finish` waits for the restart the first one does.
fn park() -> ! {
    loop {
        crate::sched::sleep_ms(1000);
    }
}

/// P6-582 (C-206 p. 6): `opreste-urgent` through the bridge. `now` = level 2, else level 1. Checks, writes the journal line
/// and starts the stop in its own thread [`BRIDGE_AFTER_MS`] later (the answer leaves first). `Ok(what happens now)`.
pub fn from_bridge(now: bool, reason: &str) -> Result<String, String> {
    if FINISHING.load(Ordering::Acquire) {
        return Err(String::from("o oprire de urgenta se incheie deja (urmeaza repornirea)"));
    }
    if stop_asked() || BY_BRIDGE.load(Ordering::Acquire) {
        return Err(format!("o oprire de urgenta e deja in curs ({})", who(ACTIVE.load(Ordering::Acquire))));
    }
    if !work_running() {
        return Err(String::from("nimic nu lucreaza (nici placa, nici o lista automata): nimic de oprit; pentru o repornire: `reporneste`"));
    }
    if BY_BRIDGE.swap(true, Ordering::AcqRel) {
        return Err(String::from("o oprire prin punte e deja ceruta"));
    }
    let level = if now { Level::StopNow } else { Level::Stop };
    journal_add(&format!("punte {} incepe {} {}", level.word(), stamp(), short(reason)));
    tell(&format!(
        "OPRIRE DE URGENTA (C-206 p. 6) ceruta prin punte: nivelul {}, motiv: {}",
        level.word(),
        if reason.is_empty() { "-" } else { reason }
    ));
    BRIDGE_LEVEL.store(if now { 2 } else { 1 }, Ordering::Release);
    crate::sched::spawn_system(bridge_stop);
    Ok(String::from(if now {
        "oprirea de urgenta, nivelul 2 (opreste-acum): in cateva secunde rularea de pe placa se opreste fara punct nou (ramane ultimul bun, cel mult 20 s), \
lista se inchide, rapoartele pleaca in hub, apoi calculatorul reporneste (BIOS-ul alege unde: Windows sau stick-ul). Legatura cade la repornire."
    } else {
        "oprirea de urgenta, nivelul 1 (opreste): antrenarea se incheie la punctul ei de control, lista dupa randul in curs (calea Esc dupa 6 min, \
nivelul 2 dupa 9 min); apoi rapoartele pleaca in hub si calculatorul reporneste (BIOS-ul alege unde). Puntea ramane legata pana atunci: `stare` arata mersul."
    }))
}

/// P6-582: the bridge's stop, in its own thread (the listener may be off).
fn bridge_stop() {
    crate::sched::sleep_ms(BRIDGE_AFTER_MS);
    ACTIVE.store(0, Ordering::Release);
    if BRIDGE_LEVEL.load(Ordering::Acquire) == 2 {
        stop_now_end(0, "fara punct de control nou (ramane ultimul bun)");
        return;
    }
    SINCE_MS.store(now_ms(), Ordering::Release);
    STOP.store(true, Ordering::Release);
    while stop_asked() && !FINISHING.load(Ordering::Acquire) {
        tick();
        crate::sched::sleep_ms(1000);
    }
}

/// The automatic list's end after a level-1 stop (`auto.rs`, on the boot thread): the same end as the thread's.
pub fn finish_from_list() {
    let nr = ACTIVE.load(Ordering::Acquire);
    let elapsed = now_ms().saturating_sub(SINCE_MS.load(Ordering::Acquire));
    finish(nr, Level::Stop, &format!("oprire sigura dupa {} s: lista oprita dupa randul in lucru (punctul de control si raportul scrise)", elapsed / 1000));
    #[cfg(not(feature = "test-urgenta"))]
    park();
}

/// `urgenta [stare]` in the shell: the boot line again, the journal's last lines.
pub fn command(args: &[&str]) {
    match args {
        [] | ["stare"] => {
            let j = journal_text();
            let tail: Vec<&str> = j.lines().rev().take(5).collect();
            super::emit(&format!(
                "{}\noprire in curs: {}\njurnalul {} (ultimele {}):\n{}\n",
                status(),
                if stop_asked() { format!("da (cererea {})", ACTIVE.load(Ordering::Acquire)) } else { String::from("nu") },
                journal_path(),
                tail.len(),
                if tail.is_empty() { String::from("  (gol)") } else { tail.iter().rev().map(|l| format!("  {}", l)).collect::<Vec<_>>().join("\n") }
            ));
        }
        _ => super::emit("folosire: urgenta [stare]   (oprirea de urgenta prin hub, C-200: cererile le scrie doar centrul)\n"),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// P6-464 (C-200, "limite automate"): the list's own level-1 stop, even with no network / hub.
//  (a) `ore-max N` in `auto/teste.txt` (1-168 hours), REQUIRED on a list with a long run (#513 above
//      `ciclu::TRAIN_513_STEPS_SHORT` steps): past N hours from the list's start, level 1 by itself;
//  (b) the #513 steps per hour below half of the first hour's for 60 minutes in a row: level 1 by itself + why;
//  (c) the boot line says `oprire de urgenta: … · ore-max: N`.

/// The most hours `ore-max` accepts (a week).
pub const ORE_MAX_MAX: u64 = 168;
const HOUR_MS: u64 = 3_600_000;
/// The list's `ore-max`, in ms (0 = none), and its deadline (uptime ms; 0 = none).
static ORE_MAX_MS: AtomicU64 = AtomicU64::new(0);
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static LIMITS_STARTED: AtomicBool = AtomicBool::new(false);
/// The last #513 step done and when (uptime ms), written by the training loop (`note_step`).
static LAST_STEP: AtomicU64 = AtomicU64::new(0);
static LAST_STEP_MS: AtomicU64 = AtomicU64::new(0);

fn ore_max_text() -> String {
    match ORE_MAX_MS.load(Ordering::Acquire) {
        0 => String::from("-"),
        ms if ms % HOUR_MS == 0 => format!("{} h", ms / HOUR_MS),
        ms => format!("{} s", ms / 1000),
    }
}

/// The boot line with the list's limit (the list's report and screen, P6-464 c).
pub fn status_with_limit() -> String {
    let st = status();
    if st.contains("ore-max:") { st } else { format!("{} \u{b7} ore-max: {}", st, ore_max_text()) }
}

/// A list row that is a long run (#513 with more than `TRAIN_513_STEPS_SHORT` steps): it needs `ore-max` in the list.
pub fn long_row(cmd: &str) -> bool {
    let w: Vec<&str> = cmd.split_whitespace().collect();
    if !w.first().is_some_and(|f| f.starts_with("test-placa")) {
        return false;
    }
    w.windows(2).any(|p| p[0] == "--pasi-513" && p[1].parse::<usize>().is_ok_and(|n| n > super::ciclu::TRAIN_513_STEPS_SHORT))
}

/// Called by the #513 training loop after every step (one atomic store each).
pub fn note_step(step: u64) {
    LAST_STEP.store(step, Ordering::Release);
    LAST_STEP_MS.store(now_ms(), Ordering::Release);
}

/// P6-496: the last finished step of a #513 run, when it ended less than 2 minutes ago (the remote screen's `stare`).
pub fn fresh_step() -> Option<u64> {
    let at = LAST_STEP_MS.load(Ordering::Acquire);
    (at != 0 && now_ms().saturating_sub(at) < 120_000).then(|| LAST_STEP.load(Ordering::Acquire))
}

/// (b) on samples (uptime ms, steps done) of ONE run, oldest first, about one a minute: after 2 h, the steps of the last
/// 60 min below half of the first hour's. `Some(why)` = stop.
pub fn slow(samples: &[(u64, u64)]) -> Option<String> {
    let &(t0, s0) = samples.first()?;
    let &(tn, sn) = samples.last()?;
    if tn < t0 + 2 * HOUR_MS {
        return None;
    }
    let first = samples.iter().find(|(t, _)| *t >= t0 + HOUR_MS)?;
    let back = samples.iter().rev().find(|(t, _)| *t <= tn - HOUR_MS)?;
    let per_h = |steps: u64, ms: u64| if ms == 0 { 0 } else { steps.saturating_mul(HOUR_MS) / ms };
    let base = per_h(first.1.saturating_sub(s0), first.0 - t0);
    let now = per_h(sn.saturating_sub(back.1), tn - back.0);
    if base > 0 && now.saturating_mul(2) < base {
        Some(format!("pasii pe ora au scazut sub jumatate din prima ora timp de 60 min: {} pe ora acum, {} pe ora in prima ora", now, base))
    } else {
        None
    }
}

/// The list's limits (`auto.rs`, at the list's start): `ore_max_ms` = 0 for none. Starts the watching thread once.
pub fn start_limits(ore_max_ms: u64) {
    ORE_MAX_MS.store(ore_max_ms, Ordering::Release);
    DEADLINE_MS.store(if ore_max_ms > 0 { now_ms() + ore_max_ms } else { 0 }, Ordering::Release);
    if !LIMITS_STARTED.swap(true, Ordering::AcqRel) {
        crate::sched::spawn_system(watch_limits);
    }
}

/// The list ended normally: the limits no longer apply.
pub fn stop_limits() {
    DEADLINE_MS.store(0, Ordering::Release);
}

/// A level-1 stop asked by the list's own limit (no request number): the same path as `opreste` from the hub.
pub fn stop_by_limit(why: &str) {
    if stop_asked() || FINISHING.load(Ordering::Acquire) {
        return;
    }
    ACTIVE.store(0, Ordering::Release);
    SINCE_MS.store(now_ms(), Ordering::Release);
    ESC_ASKED.store(false, Ordering::Release);
    STOP.store(true, Ordering::Release);
    tell(&format!("OPRIRE DE URGENTA (C-200, limita automata a listei): {}; nivelul 1 (pasul in lucru, punctul de control, raportul, repornire)", why));
}

/// P6-472 (C-201 p.2 d): whether `missed` rounds in a row get a row: the 3rd, then every 10th after it.
fn missed_say(missed: u32) -> bool {
    missed == MISSED_ROUNDS_SAY || (missed > MISSED_ROUNDS_SAY && (missed - MISSED_ROUNDS_SAY).is_multiple_of(10))
}

/// P6-472: the most step samples the limits thread keeps (taken whole at its start).
const SAMPLES_MAX: usize = 20_000;
/// P6-472 (C-201 p.2 d): this many rounds in a row without reading the hub = a `pe parcurs` row (we are not covered).
const MISSED_ROUNDS_SAY: u32 = 3;

#[cfg(any(feature = "test-auto", feature = "test-urgenta"))]
const LIMIT_TICK_MS: u64 = 200;
#[cfg(not(any(feature = "test-auto", feature = "test-urgenta")))]
const LIMIT_TICK_MS: u64 = 60_000;

fn watch_limits() {
    // P6-472 (C-201 p.2 c): the whole window taken at the thread's start, so the watching asks no new memory later
    // (the `ore-max` path reads only atomics; the 9-minute forcing in `tick` neither).
    let mut samples: Vec<(u64, u64)> = Vec::with_capacity(SAMPLES_MAX);
    loop {
        crate::sched::sleep_ms(LIMIT_TICK_MS);
        if stop_asked() {
            // Also without the hub's thread (no token / network): the escalation of level 1.
            tick();
            continue;
        }
        let deadline = DEADLINE_MS.load(Ordering::Acquire);
        if deadline > 0 && now_ms() >= deadline {
            stop_by_limit(&format!("ore-max {} depasit (de la inceputul listei)", ore_max_text()));
            continue;
        }
        // (b) only while a board command runs and its steps move (a run ended / another row: the series starts again).
        // NOTE (P6-725, R78-3 of e25-revizie-motor): `board_running()` follows `board_busy`, which on the production path is
        // taken only by `dispatch` in `shell/mod.rs`; a `test-placa` row of the automatic list (`auto.rs` -> `ciclu::board_test`)
        // does not go through it, so this guard does not watch list rows (the hub's emergency stop still does). Before making
        // it watch them: restart the series at the bucati -> simboluri switch (steps per hour drop ~3x there), otherwise it
        // would stop a good night ~45 min after the switch. Test: `test-placa-sim --faza-bucati` with sparser steps after it.
        let step = LAST_STEP.load(Ordering::Acquire);
        let fresh = now_ms().saturating_sub(LAST_STEP_MS.load(Ordering::Acquire)) < 2 * HOUR_MS;
        if !crate::net::telecomanda::board_running() || !fresh || samples.last().is_some_and(|&(_, s)| step < s) {
            samples.clear();
            if !crate::net::telecomanda::board_running() {
                continue;
            }
        }
        if samples.len() >= SAMPLES_MAX {
            samples.remove(0);
        }
        samples.push((now_ms(), step));
        if let Some(why) = slow(&samples) {
            stop_by_limit(&why);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Tests.

#[cfg(feature = "test-urgenta")]
fn test_reset_after_restart() {
    // In QEMU "the restart" is a log line: the state goes back to a fresh boot (the stick journal stays, as on a stick).
    STOP.store(false, Ordering::Release);
    ACTIVE.store(0, Ordering::Release);
    ESC_ASKED.store(false, Ordering::Release);
    FINISHING.store(false, Ordering::Release);
    BY_BRIDGE.store(false, Ordering::Release);
    BRIDGE_LEVEL.store(0, Ordering::Release);
    RESTARTS.fetch_add(1, Ordering::AcqRel);
}

#[cfg(feature = "test-urgenta")]
pub static RESTARTS: AtomicU32 = AtomicU32::new(0);

/// The QEMU scenario's driver: one round as the thread does it, then the level-1 ticks (with a fast clock).
#[cfg(feature = "test-urgenta")]
pub fn test_round() -> Result<(), String> {
    round()
}

#[cfg(feature = "test-urgenta")]
pub fn test_tick() {
    tick()
}

/// The thread's boot checks without the loop (the token missing).
#[cfg(feature = "test-urgenta")]
pub fn test_boot_check() -> String {
    if fs::kind(token_path()).is_err() {
        let t = format!("oprire de urgenta: NU e activa: lipseste {} (hub-ul nu se poate citi; pasii: docs/USB.md)", token_path());
        set_status(&t);
        tell(&t);
    }
    status()
}

/// Pure checks (every test build that runs `shell::self_tests`, and `urgenta`).
pub fn self_test() {
    let md = "# Oprire de urgenta (C-200)\n\nFormat: `- <nr> · nou · opreste|opreste-acum|reporneste · <motiv scurt>`\n\
              ```\n- 9 · nou · reporneste · exemplu\n```\n\
              - 1 · gata · opreste · veche · 2026-12-14 08:00 · rezultat: ok\n\
              - 2 · nou · opreste-tot · gresit\n\
              - 3 · nou · opreste · temperatura 86 C\n\
              - 4 · nou · rm -rf /disk\n\
              - x · nou · opreste\n\
              - 5 · nou · reporneste\n";
    let r = parse(md);
    let nrs: Vec<u32> = r.iter().map(|q| q.nr).collect();
    assert!(nrs == [1, 2, 3, 4, 5], "urgenta: parse: {:?}", nrs);
    assert!(r[2].level == "opreste" && r[2].reason == "temperatura 86 C" && r[4].reason.is_empty(), "urgenta: parse: {:?}", r);
    let j = "1 opreste incepe 2026-12-14 08:00 veche\n1 gata 2026-12-14 08:02 ok\n";
    assert!(last_taken(j) == 1 && last_taken("") == 0);
    assert!(decide(&r[0], j, 0) == Decision::Skip, "urgenta: o cerere gata nu se atinge");
    assert!(matches!(decide(&r[1], j, 0), Decision::Refuse(ref w) if w.contains("nivel necunoscut")), "urgenta: nivel gresit");
    assert!(decide(&r[2], j, 0) == Decision::Take(Level::Stop));
    assert!(decide(&r[2], j, 3) == Decision::Skip, "urgenta: cererea in lucru nu se ia a doua oara");
    assert!(matches!(decide(&r[3], j, 0), Decision::Refuse(_)), "urgenta: text strain");
    assert!(decide(&r[4], j, 0) == Decision::Take(Level::Restart));
    // A number not larger than the last taken (a copied line) is refused; one taken and never marked = gata now.
    let j2 = "7 opreste-acum incepe 2026-12-14 09:00 x\n";
    assert!(matches!(decide(&r[2], j2, 0), Decision::Refuse(ref w) if w.contains("repetat")), "urgenta: numar vechi");
    let r7 = parse("- 7 · preluat · opreste-acum · x · 2026-12-14 09:00\n");
    assert!(matches!(decide(&r7[0], j2, 0), Decision::DoneEarlier(_)), "urgenta: preluat inainte de repornire");
    let r7n = parse("- 7 · nou · opreste-acum · x\n");
    assert!(matches!(decide(&r7n[0], j2, 0), Decision::DoneEarlier(_)), "urgenta: reporneste luat, inca nou in hub");
    let j3 = "7 opreste-acum incepe 2026-12-14 09:00 x\n7 gata 2026-12-14 09:01 oprit\n";
    assert!(matches!(decide(&r7n[0], j3, 0), Decision::Refuse(ref w) if w.contains("deja folosit")), "urgenta: rand copiat dupa gata");
    let r8 = parse("- 8 · preluat · opreste · x\n");
    assert!(decide(&r8[0], j2, 0) == Decision::Skip, "urgenta: preluat fara jurnal");
    // The line rewritten in place; the rest of the file unchanged; a race (state changed) writes nothing.
    let taken = set_state(md, 3, "nou", "preluat", "2026-12-14 09:10", None).expect("urgenta: set_state");
    assert!(taken.contains("\n- 3 \u{b7} preluat \u{b7} opreste \u{b7} temperatura 86 C \u{b7} 2026-12-14 09:10\n"), "urgenta: preluat: {}", taken);
    let done = set_state(&taken, 3, "preluat", "gata", "2026-12-14 09:12", Some("linia 1\nlinia \u{b7} 2")).expect("urgenta: gata");
    assert!(done.contains("- 3 \u{b7} gata \u{b7} opreste \u{b7} temperatura 86 C \u{b7} 2026-12-14 09:12 \u{b7} rezultat: linia 1 / linia - 2\n"), "urgenta: gata: {}", done);
    assert!(done.lines().count() == md.lines().count() && done.contains("- 2 \u{b7} nou \u{b7} opreste-tot \u{b7} gresit\n"));
    assert!(set_state(md, 3, "preluat", "gata", "x", None).is_none() && set_state(md, 42, "nou", "gata", "x", None).is_none());
    let back = parse(&done);
    assert!(back.iter().find(|q| q.nr == 3).is_some_and(|q| q.state == "gata" && q.level == "opreste"), "urgenta: recitire");
    assert!(Level::from_word("opreste-acum") == Some(Level::StopNow) && Level::from_word("halt").is_none());
    // P6-472 (C-201 p.2 d): the rounds missed in a row are said at the 3rd, the 13th, the 23rd, ...
    let said: Vec<u32> = (1..=30).filter(|&m| missed_say(m)).collect();
    assert!(said == [3, 13, 23], "urgenta: runde ratate: {:?}", said);
    // P6-464: the long row, the slowdown rule.
    assert!(long_row("test-placa --baza --lot-513 6 --pasi-513 400000 --punct-513 4000") && !long_row("test-placa --baza --lot-513 6 --pasi-513 4000"));
    assert!(!long_row("uptime --pasi-513 9000") && long_row("test-placa-sim --antrenare-513 --pasi-513 4001"));
    const M: u64 = 60_000;
    let steady: Vec<(u64, u64)> = (0..=180).map(|m| (m * M, m * 145)).collect();
    assert!(slow(&steady).is_none() && slow(&steady[..100]).is_none(), "urgenta: ritm constant");
    // 8 700 steps an hour, then a third of it from minute 100: by minute 180 the last hour is below half.
    let drop: Vec<(u64, u64)> = (0..=180).map(|m| (m * M, if m <= 100 { m * 145 } else { 100 * 145 + (m - 100) * 48 })).collect();
    assert!(slow(&drop[..=130]).is_none(), "urgenta: scaderea abia incepuse");
    assert!(slow(&drop).is_some_and(|w| w.contains("sub jumatate")), "urgenta: scaderea sub jumatate 60 min");
    let stuck: Vec<(u64, u64)> = (0..=125).map(|m| (m * M, (m.min(60)) * 145)).collect();
    assert!(slow(&stuck).is_some(), "urgenta: pasii opriti de tot");
    crate::info!("test: oprirea de urgenta (C-200): citirea, deciziile, numarul o singura data, randul rescris OK");
    crate::info!("test: limitele automate (C-200): randul lung, scaderea pasilor pe ora OK");
}
