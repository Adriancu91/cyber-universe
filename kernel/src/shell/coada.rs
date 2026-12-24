//! P6-351 (command C-179): the OS's test queue in the hub. Step 1: reading it (pure functions). Step 3: `round`, called by
//! the `hub asculta` loop after the hub commands — only when Adrian's switch `/usb/hub/coada-pornita` is on the stick and
//! both cycle keys hold: it takes the next row, writes `PORNIT` in the hub and starts `ciclu::start_row`; the cycle's
//! report (`ciclu::report`, after the restart) writes `GATA` / `ESUAT` through `note_end` (plan `docs/plans/P6-351.md`).
//!
//! P6-549 (C-203): a row may also be a whole automatic list (`coada_lista.rs`), a night of training for instance.
//!
//! P6-550 (C-203 point 3): `- Q-<nr> · os-<N> · actualizare` runs nothing: the signed official release goes on the stick, the
//! machine restarts into it, and the row is GATA once it confirmed (with what changed), ESUAT when the old one came back.
//!
//! One writer per file (the hub's rule):
//! - `placa/coada-os.md`, written ONLY by the command centre, one test per line:
//!   `- Q-<nr> · os-<N> · test-placa <options>` (or `cand-<N><letter>`, a TUF candidate prerelease, P6-348);
//! - `placa/coada-os-stare.md`, written ONLY by the OS: `Q-<nr> · PORNIT HH:MM`, then `Q-<nr> · GATA …` or
//!   `Q-<nr> · ESUAT …`; the line `coada: OPRITA …` stops the queue until Adrian (through the centre) removes it.
//! The OS takes the first `Q-<nr>` of the queue that has no GATA / ESUAT in its state file. A `PORNIT` without an end
//! means the cycle was cut (a restart in the middle): that row is resumed, never started a second time from zero.
//! Two cycle failures in a row (ESUAT, wrong rows not counted) stop the queue.
//! P6-580 (C-206 p. 3): the bridge may pause the queue (`coada-opreste`: [`PAUSE`] beside Adrian's switch, no new row starts)
//! and let it go on (`coada-porneste`: only that file goes). Adrian's switch and a `coada: OPRITA` line stay his.
//! Idea: job queues of hardware test labs; our own code and format.
use super::{auto, ciclu, coada_lista, hubcmd};
use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

/// The centre's queue and the OS's state file, in the hub.
pub const QUEUE_HUB: &str = "placa/coada-os.md";
pub const STATE_HUB: &str = "placa/coada-os-stare.md";
/// At most this many wrong / lost rows noted in one round (then the next round goes on).
const MAX_NOTES_PER_ROUND: usize = 5;

/// Cycle failures in a row after which the queue stops by itself (C-179: "după 2 eșecuri la rând").
pub const STOP_AFTER: usize = 2;
/// The words of the state file's line that stops the queue.
const STOPPED: &str = "coada: OPRITA";
/// C-210 (15:49 p. 4): the start of the centre's restart line in the queue ([`restarted_after`]).
const RESTARTED: &str = "coada: REPORNITA dupa Q-";

/// One test row of the centre's queue.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Row {
    pub id: u32,
    /// `os-<N>` or `cand-<N><letter>`.
    pub release: String,
    /// The `test-placa …` line, checked by the same rules as `auto/teste.txt`.
    pub test: String,
    /// P6-549: the whole list of a `lista` row, checked; empty for the others.
    pub list: String,
}

/// What the OS should do next.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Next {
    /// Nothing left to run.
    Empty,
    /// The queue is stopped (the state file says so, or too many failures in a row): Adrian must look.
    Stopped(String),
    /// A row started before a restart and never ended: resume it.
    Resume(Row),
    /// A new row to start.
    Start(Row),
    /// A row the OS will not run (its id and why); the caller writes `ESUAT · rand gresit` and asks again.
    Wrong(u32, String),
}

/// P6-550: the command of a row that only updates the OS.
pub const UPDATE_ROW: &str = "actualizare";
/// The project's public key inside the OS (`/bin/actualizeaza` checks the releases with it).
const SIGN_KEY: &str = "/etc/cheie-actualizari.pub";

/// P6-461 (PLAN-OS 3.3): the release word of a queue row that is a Windows window, not a test.
pub const WINDOWS_ROW: &str = "windows";
/// The window's length, in minutes (the night 19:00-07:00 fits; longer is a decision for Adrian, not a row).
pub const WINDOWS_MIN: u32 = 10;
pub const WINDOWS_MAX: u32 = 960;
/// Adrian's key for leaving to Windows by itself (on the stick, next to the queue's switch).
pub const WINDOWS_KEY: &str = "permite-windows-o-data";

/// The minutes of a `windows` row.
pub fn windows_minutes(word: &str) -> Result<u32, String> {
    match word.parse::<u32>() {
        Ok(m) if (WINDOWS_MIN..=WINDOWS_MAX).contains(&m) && word.bytes().all(|b| b.is_ascii_digit()) => Ok(m),
        _ => Err(format!(
            "fereastra Windows: forma corecta `- Q-<nr> \u{b7} windows \u{b7} <minute>`, intre {} si {} de minute (nu `{}`)",
            WINDOWS_MIN, WINDOWS_MAX, word
        )),
    }
}

impl Row {
    /// P6-550: only an update of the OS.
    pub fn is_update(&self) -> bool {
        self.test == UPDATE_ROW && !self.is_windows()
    }

    /// P6-461: a Windows window (not a test).
    pub fn is_windows(&self) -> bool {
        self.release == WINDOWS_ROW
    }
}

/// `os-<N>` or `cand-<N><one letter a-z>`, N of 1 to 6 digits.
pub fn release_ok(tag: &str) -> bool {
    let digits = |n: &str| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = tag.strip_prefix("os-") {
        return digits(n);
    }
    tag.strip_prefix("cand-").is_some_and(|rest| {
        let (n, letter) = rest.split_at(rest.len().saturating_sub(1));
        letter.bytes().all(|b| b.is_ascii_lowercase()) && letter.len() == 1 && digits(n)
    })
}

/// P6-453 (PLAN-OS 3.1): what a queue row runs.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RowKind {
    /// A `test-placa …` row (Adrian's keys, the board's cycle); the chain's I9 option.
    Board(String),
    /// One line of the automatic list (`auto/teste.txt`), by the same allow-list (`auto::allowed`): `antrenare
    /// copiaza-pachet`, `antrenare model-513`, `run kronos --model … --note-kronos …`, `cpu …`, `hw`, …
    List,
    /// P6-550: `actualizare`: only the update itself.
    Update,
}

/// P6-453: a queue row's command: a `test-placa …` row (same rules as the list) or one allowed line of the automatic
/// list. Refused: the list's own words (`ceas`, `live`, `lucrare`, `telecomanda` only mean something inside a list) and
/// the watchdog probes, which restart the machine on purpose (the cycle would read that as a fall and go back to the old
/// version). `Err` = why, on one line.
pub fn row_kind(test: &str) -> Result<RowKind, String> {
    if let Some(board) = ciclu::board_command(test) {
        return board.map(RowKind::Board).map_err(|why| format!("randul de test refuzat: {}", why));
    }
    let words: Vec<&str> = test.split_whitespace().collect();
    match words.as_slice() {
        [UPDATE_ROW] => Ok(RowKind::Update),
        ["paznic", "proba" | "proba-nucleu", ..] => {
            Err(String::from("`paznic proba` reporneste calculatorul intentionat: doar in lista automata, nu in coada"))
        }
        ["ceas" | "live" | "lucrare" | "telecomanda", ..] => {
            Err(format!("`{}` are sens doar intr-o lista automata (teste.txt), nu intr-un rand al cozii", words[0]))
        }
        _ => auto::allowed(test)
            .map(|_| RowKind::List)
            .map_err(|why| format!("nici rand `test-placa ...`, nici rand al listei automate: {}", why)),
    }
}

/// `Q-<nr>` -> nr.
fn row_id(word: &str) -> Option<u32> {
    let n = word.strip_prefix("Q-")?;
    if n.is_empty() || n.len() > 6 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// The parts of a line split on `·`, trimmed.
fn parts(line: &str) -> Vec<&str> {
    line.split('\u{b7}').map(str::trim).collect()
}

/// The centre's queue: every `- Q-<nr> · …` line, in order, as a row or as (id, why it is wrong). Other lines
/// (titles, notes) are ignored; a line starting with `- Q-` that cannot even give an id is ignored too.
pub fn queue(text: &str) -> Vec<Result<Row, (u32, String)>> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        if coada_lista::belongs(line) {
            continue; // P6-549: a line of the list above it, never a row
        }
        let Some(rest) = line.trim().strip_prefix("- ") else { continue };
        let p = parts(rest);
        let Some(id) = p.first().and_then(|w| row_id(w)) else { continue };
        if out.iter().any(|r: &Result<Row, (u32, String)>| match r {
            Ok(row) => row.id == id,
            Err((i, _)) => *i == id,
        }) {
            out.push(Err((id, format!("Q-{} apare de doua ori in coada", id))));
            continue;
        }
        let row = match p.as_slice() {
            // P6-461 (PLAN-OS 3.3): a Windows window for Kronos, `- Q-<nr> · windows · <minutes>`.
            [_, WINDOWS_ROW, minutes] => windows_minutes(minutes)
                .map(|_| Row { id, release: String::from(WINDOWS_ROW), test: String::from(*minutes), list: String::new() }),
            [_, release, test] => {
                let below: Vec<&str> = lines[at + 1..].iter().take_while(|l| coada_lista::belongs(l)).copied().collect();
                if !release_ok(release) {
                    Err(format!("versiunea `{}` nu e os-<numar> sau cand-<numar><litera>", release))
                } else if *test == UPDATE_ROW && !release.starts_with("os-") {
                    Err(String::from("actualizare: doar o versiune oficiala, os-<numar> (candidatii nu sunt semnati)"))
                } else if *test == coada_lista::WORD {
                    coada_lista::check(id, &below).map(|list| Row { id, release: String::from(*release), test: String::from(*test), list })
                } else if !below.is_empty() {
                    Err(String::from("are randuri dedesubt, dar nu e un rand `lista`"))
                } else {
                    row_kind(test).map(|_| Row { id, release: String::from(*release), test: String::from(*test), list: String::new() })
                }
            }
            _ => Err(String::from("forma corecta: `- Q-<nr> · os-<N> · test-placa <optiuni>` (sau un rand al listei automate)")),
        };
        out.push(row.map_err(|why| (id, why)));
    }
    out
}

/// How a row ended in the OS's state file.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum End {
    Started,
    Done,
    Failed,
    /// ESUAT because the row itself was wrong: not a cycle failure.
    WrongRow,
}

/// The OS's state file, line by line in order: (whether a stop line holds, (id, what happened)). C-210 (centre note
/// 24 Dec 15:49 p. 4): with a centre's restart line, a stop line holds only if it came after a row newer than it
/// ([`restarted_after`]). Every row's end is kept (a row that ended is never started again).
fn state(text: &str, after: u32) -> (bool, Vec<(u32, End)>) {
    let mut stopped = false;
    let mut newest = 0u32;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches("- ");
        if line.starts_with(STOPPED) {
            // Without a restart line (after = 0) every stop line holds, as before.
            stopped = stopped || after == 0 || newest > after;
            continue;
        }
        let p = parts(line);
        let (Some(id), Some(what)) = (p.first().and_then(|w| row_id(w)), p.get(1)) else { continue };
        let end = if what.starts_with("PORNIT") {
            End::Started
        } else if what.starts_with("GATA") {
            End::Done
        } else if what.starts_with("ESUAT") {
            if p.get(2).is_some_and(|w| w.starts_with("rand gresit")) { End::WrongRow } else { End::Failed }
        } else {
            continue;
        };
        newest = newest.max(id);
        out.push((id, end));
    }
    (stopped, out)
}

/// C-210 (centre note 24 Dec 15:49 p. 4): the centre's line in ITS queue `coada: REPORNITA dupa Q-<nr> · <who, when>`
/// (written only with Adrian's "da", as a stop is lifted): the stop lines and the failures of rows up to `<nr>` no longer
/// stop the queue. The OS's state file is never touched by anyone else. The highest such number, 0 without one.
pub fn restarted_after(queue_text: &str) -> u32 {
    queue_text
        .lines()
        .filter_map(|l| l.trim().trim_start_matches("- ").strip_prefix(RESTARTED))
        .filter_map(|rest| row_id(&format!("Q-{}", rest.split(|c: char| !c.is_ascii_digit()).next().unwrap_or(""))))
        .max()
        .unwrap_or(0)
}

/// Cycle failures at the end of the state file, in a row (a GATA breaks the run; wrong rows are skipped).
pub fn failures_in_a_row(state_text: &str) -> usize {
    failures_in_a_row_after(state_text, 0)
}

/// [`failures_in_a_row`] without the rows up to `after` (the centre's restart line, [`restarted_after`]).
pub fn failures_in_a_row_after(state_text: &str, after: u32) -> usize {
    let (_, lines) = state(state_text, after);
    let mut n = 0;
    for (_, end) in lines.iter().rev().filter(|(id, _)| *id > after) {
        match end {
            End::Failed => n += 1,
            End::Done => break,
            End::Started | End::WrongRow => {}
        }
    }
    n
}

/// The next thing to do, from the centre's queue and the OS's own state file.
pub fn next(queue_text: &str, state_text: &str) -> Next {
    let after = restarted_after(queue_text);
    let (stopped, lines) = state(state_text, after);
    if stopped {
        return Next::Stopped(String::from("coada e OPRITA in coada-os-stare.md (o porneste doar Adrian, prin centru)"));
    }
    let failures = failures_in_a_row_after(state_text, after);
    if failures >= STOP_AFTER {
        return Next::Stopped(format!("{} esecuri la rand: coada se opreste, trebuie Adrian", failures));
    }
    let ended = |id: u32| lines.iter().any(|(i, e)| *i == id && *e != End::Started);
    let started = |id: u32| lines.iter().any(|(i, e)| *i == id && *e == End::Started);
    for row in queue(queue_text) {
        match row {
            Ok(r) if !ended(r.id) => return if started(r.id) { Next::Resume(r) } else { Next::Start(r) },
            Err((id, why)) if !ended(id) => return Next::Wrong(id, why),
            _ => {}
        }
    }
    Next::Empty
}

/// The line the OS appends to its state file.
pub fn state_line(id: u32, what: &str, hhmm: &str, note: &str) -> String {
    if note.is_empty() {
        format!("Q-{} \u{b7} {} {}\n", id, what, hhmm)
    } else {
        format!("Q-{} \u{b7} {} {} \u{b7} {}\n", id, what, hhmm, note)
    }
}

/// P6-351 step 3: how a cycle's text ended, for the state file: (`GATA` | `ESUAT`, a short note on one line).
pub fn end_of(body: &str) -> (&'static str, String) {
    let line = |start: &str| body.lines().find(|l| l.trim_start().starts_with(start)).map(|l| String::from(l.trim()));
    let (what, raw) = if let Some(l) = line("CICLU GATA") {
        ("GATA", String::from(l.split_once("): ").map(|(_, r)| r).unwrap_or(l.as_str())))
    } else if let Some(l) = line("CICLU OPRIT").or_else(|| line("CICLU ESUAT")) {
        ("ESUAT", l)
    } else {
        ("ESUAT", String::from("ciclul nu a spus cum s-a terminat (vezi raportul)"))
    };
    // One line, no `·` (the separator of the state file), at most 160 characters.
    let mut note: String = raw.replace('\u{b7}', "-").chars().filter(|c| *c != '\n' && *c != '\r').take(160).collect();
    if note.is_empty() {
        note = String::from("-");
    }
    (what, note)
}

fn switch_path() -> String {
    format!("{}/coada-pornita", hubcmd::dir())
}

/// P6-580: the bridge's own pause, next to Adrian's switch; written and taken away only by [`pause`].
pub const PAUSE: &str = "coada-oprita-prin-punte";

fn pause_path() -> String {
    format!("{}/{}", hubcmd::dir(), PAUSE)
}

/// P6-580: the queue is paused through the bridge.
pub fn paused() -> bool {
    fs::kind(&pause_path()).is_ok()
}

/// P6-580: the queue may start rows now (Adrian's switch on, no pause by the bridge). The hub's `coada: OPRITA` is not read here.
pub fn active() -> bool {
    fs::kind(&switch_path()).is_ok() && !paused()
}

/// P6-580: one line for the bridge's `stare`.
pub fn state_text() -> String {
    let switch = fs::kind(&switch_path()).is_ok();
    match (switch, paused()) {
        (true, false) => String::from("coada din hub: pornita (comutatorul lui Adrian e pus)"),
        (true, true) => String::from("coada din hub: oprita prin punte (coada-porneste o lasa din nou)"),
        (false, p) => format!("coada din hub: oprita (lipseste comutatorul lui Adrian coada-pornita){}", if p { "; si oprita prin punte" } else { "" }),
    }
}

/// P6-580: `false` = no new row starts (the row in progress goes on); `true` = the bridge's pause goes. `Ok(what now)`.
pub fn pause(on: bool) -> Result<String, String> {
    let path = pause_path();
    let switch = fs::kind(&switch_path()).is_ok();
    if !on {
        if !paused() {
            let stamp = crate::drivers::rtc::now().map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)).unwrap_or_default();
            let text = format!("oprita prin punte {}\n", stamp);
            fs::create_dirs(hubcmd::dir()).map_err(|e| String::from(e.message()))?;
            let written = fs::create(&path, Kind::File).and_then(|_| fs::write(&path, 0, text.as_bytes())).and_then(|_| fs::flush(&path));
            if let Err(e) = written {
                return Err(format!("{}: {}", path, e.message()));
            }
        }
        let running = if ciclu::in_progress() { " Randul in curs merge mai departe (oprirea lui e oprirea de urgenta)." } else { "" };
        let before = if switch { "" } else { " (Comutatorul lui Adrian lipsea: coada era deja oprita.)" };
        return Ok(format!("coada oprita prin punte: niciun rand nou nu porneste.{}{}", running, before));
    }
    if !paused() {
        return Ok(format!("coada nu era oprita prin punte. {}", state_text()));
    }
    // The bridge's own marker, never another file (the bridge deletes nothing else).
    fs::remove(&path).map_err(|e| format!("{}: {}", path, e.message()))?;
    let _ = fs::flush(hubcmd::dir());
    Ok(if switch {
        String::from("coada merge din nou: ia urmatorul rand la urmatoarea runda din hub. Un rand `coada: OPRITA` din hub il ridica doar Adrian, prin centru.")
    } else {
        format!("oprirea prin punte s-a ridicat, dar coada tot nu merge: lipseste comutatorul lui Adrian {}", switch_path())
    })
}

fn hhmm() -> String {
    crate::drivers::rtc::now().map(|t| format!("{:02}:{:02}", t.hour, t.minute)).unwrap_or_else(|| String::from("--:--"))
}

/// One hub file through `/bin/gh-ia --hub-ia`: `Ok(None)` = not in the hub (exit code 4), `Err` = could not ask.
pub(super) fn fetch(hub_path: &str, local: &str) -> Result<Option<String>, String> {
    let code = match crate::proc::spawn_path("/bin/gh-ia", &["gh-ia", "--hub-ia", hub_path, local]) {
        Ok(id) => crate::proc::wait(id),
        Err(e) => return Err(format!("/bin/gh-ia nu porneste: {}", e.message())),
    };
    match code {
        0 => Ok(Some(String::from_utf8_lossy(&fs::read_all(local).unwrap_or_default()).into_owned())),
        4 => Ok(None),
        c => Err(format!("{} nu s-a putut lua din hub (codul {})", hub_path, c)),
    }
}

/// Appends one line to the state file in the hub (read again first: the newest copy). `Err` = nothing changed there.
fn append_state(line: &str) -> Result<(), String> {
    let d = hubcmd::dir();
    if fs::kind(d).is_err() && fs::create(d, Kind::Dir).is_err() {
        return Err(format!("nu pot face {}", d));
    }
    let local = format!("{}/coada-os-stare.md", d);
    let mut text = fetch(STATE_HUB, &local)?
        .unwrap_or_else(|| String::from("# Starea cozii de teste OS (scrisa doar de Cyber Universe OS; coada o scrie centrul in coada-os.md)\n\n"));
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    let _ = fs::remove(&local);
    fs::create(&local, Kind::File).map_err(|e| format!("{}: {}", local, e.message()))?;
    fs::write(&local, 0, text.as_bytes()).map_err(|e| format!("{}: {}", local, e.message()))?;
    let _ = fs::flush(&local);
    let code = match crate::proc::spawn_path("/bin/gh-trimite", &["gh-trimite", "--coada-stare", &local]) {
        Ok(id) => crate::proc::wait(id),
        Err(e) => return Err(format!("/bin/gh-trimite nu porneste: {}", e.message())),
    };
    if code == 0 { Ok(()) } else { Err(format!("gh-trimite --coada-stare: codul {}", code)) }
}

/// The end of a queue cycle (`ciclu::report` / `round`): `GATA` or `ESUAT` in the hub. Returns what happened, for the log.
pub fn note_end(id: &str, body: &str) -> String {
    let Some(nr) = id.strip_prefix("Q-").and_then(|n| n.parse::<u32>().ok()) else {
        return format!("NU ({} nu e un rand al cozii)", id);
    };
    let (what, note) = end_of(body);
    let mut line = state_line(nr, what, &hhmm(), &note);
    // P6-549: somebody stopped the machine on purpose: the next row must not start by itself at the next boot.
    if coada_lista::outcome(id).is_some_and(|(what, ..)| what == coada_lista::EMERGENCY) {
        line.push_str(&format!("{} (oprire de urgenta la {}; o porneste doar Adrian, prin centru)\n", STOPPED, id));
    }
    match append_state(&line) {
        Ok(()) => format!("da ({} {})", what, note),
        Err(e) => format!("NU ({}); runda urmatoare il noteaza ESUAT fara capat", e),
    }
}

/// P6-461: whether the OS may leave for Windows now: Adrian's key on the stick and the board free. P6-578: the bridge too.
pub fn windows_ready() -> Result<(), String> {
    let key = format!("{}/{}", hubcmd::dir(), WINDOWS_KEY);
    if fs::kind(&key).is_err() {
        return Err(format!("lipseste {} (cheia lui Adrian: fara ea OS-ul nu pleaca singur in Windows)", key));
    }
    if crate::net::telecomanda::board_running() {
        return Err(String::from("ruleaza o comanda pe placa video; plec dupa ea"));
    }
    Ok(())
}

/// P6-549: on the stick only once the BIOS starts the OS first (before that a restart ends in Windows): the queue may then
/// restart the machine when this power-on has no board test left for the next row.
const RESTART_KEY: &str = "coada-reporneste";
/// The row whose wait was already written in the hub in this power-on.
static WAITING: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Said in the hub once in this power-on: row `r` waits, and what it waits for. It is not started and not failed.
fn wait(r: &Row, why: &str, next: &str) {
    if WAITING.swap(r.id, core::sync::atomic::Ordering::SeqCst) != r.id {
        let sent = append_state(&state_line(r.id, "ASTEAPTA", &hhmm(), &format!("{}; {}", why.replace('\u{b7}', "-"), next)));
        auto::say(&format!("coada: Q-{} asteapta: {}; {} (scris in hub: {})\n", r.id, why, next, if sent.is_ok() { "da" } else { "NU" }));
    }
}

fn may_restart() -> bool {
    fs::kind(&format!("{}/{}", hubcmd::dir(), RESTART_KEY)).is_ok()
}

/// P6-549: whether the board tests of `r` fit in this power-on. If not: a restart (with the key), or ASTEAPTA in the hub,
/// once; either way the row is not started and not failed.
fn board_free(r: &Row) -> bool {
    let Err((why, cold)) = ciclu::slots_for(coada_lista::boards_in(if r.list.is_empty() { &r.test } else { &r.list })) else { return true };
    let restart = !cold && may_restart();
    wait(r, &why, if restart { "repornesc" } else { "trebuie o repornire in OS (centrul)" });
    if restart {
        let _ = fs::flush_all();
        crate::sched::sleep_ms(1000);
        crate::power::reboot(None);
    }
    false
}

/// P6-550: whether an `actualizare` row may start now: the signing key in the OS, a restart that comes back into the OS,
/// nothing long running. If not: ASTEAPTA, once.
fn update_free(r: &Row) -> bool {
    let Some((why, next)) = update_blocked() else { return true };
    wait(r, &why, next);
    false
}

/// P6-550, P6-584 (C-206 p. 4, the bridge's `actualizeaza` too): why a signed update cannot start now, and what follows.
pub fn update_blocked() -> Option<(String, &'static str)> {
    Some(if fs::kind(SIGN_KEY).is_err() {
        (String::from("OS-ul nu are cheia de semnare a proiectului"), "o face doar Adrian (tools/cheie-actualizari.py nou)")
    } else if !may_restart() {
        (format!("lipseste {}/{}", hubcmd::dir(), RESTART_KEY), "o repornire ar duce in Windows cat BIOS-ul nu porneste intai OS-ul")
    } else if let Some(job) = super::lucrare::running_job() {
        (format!("lucrarea {} e in curs", job), "actualizez dupa ea")
    } else if crate::net::telecomanda::board_running() {
        (String::from("ruleaza o comanda pe placa video"), "actualizez dupa ea")
    } else {
        return None;
    })
}

/// P6-569: which OS read the queue, for the state file. A row is checked by the version that RUNS, before the one it asks for
/// is put in place; with an OS on the stick and one on the own disk, the centre has to see which one that was.
fn reader() -> String {
    reader_words(crate::versiune::running().as_deref(), fs::started_from_own_disk())
}

fn reader_words(version: Option<&str>, own_disk: bool) -> String {
    let version: String = version.unwrap_or("versiune necunoscuta").trim_start_matches("commit ").chars().filter(|c| *c != '\u{b7}').take(20).collect();
    format!("citit de OS-ul {} pornit de pe {}", version, if own_disk { "discul propriu" } else { "stick" })
}

/// `HH:MM` of the board's clock plus `minutes`.
fn hhmm_plus(minutes: u32) -> String {
    match crate::drivers::rtc::now() {
        Some(t) => {
            let m = (t.hour as u32 * 60 + t.minute as u32 + minutes) % (24 * 60);
            format!("{:02}:{:02}", m / 60, m % 60)
        }
        None => String::from("--:--"),
    }
}

/// P6-461: PORNIT is in the hub; the request goes on the stick and the machine restarts into Windows (Limine's
/// `efi_boot_entry`, once). When that fails, ESUAT with why, and the OS stays.
fn leave(r: &Row) {
    let m = windows_minutes(&r.test).unwrap_or(WINDOWS_MIN);
    match crate::pornire::leave_for_windows("/usb", r.id, m) {
        Ok(()) => {
            auto::say(&format!("coada: Q-{}: PLEC IN WINDOWS pentru {} min; intoarcerea: bucla-automata.ps1 inapoi\n", r.id, m));
            crate::sched::sleep_ms(2000);
            crate::power::reboot(None);
        }
        Err(e) => {
            let note = format!("nu pot pleca in Windows: {}", e.replace('\u{b7}', "-"));
            let r2 = append_state(&state_line(r.id, "ESUAT", &hhmm(), &note));
            auto::say(&format!("coada: Q-{}: {} (scris in hub: {})\n", r.id, note, if r2.is_ok() { "da" } else { "NU" }));
        }
    }
}

/// One look at the queue (the `hub asculta` loop, after the hub commands). Does nothing without the switch on the stick
/// or while a cycle is in progress. A started row restarts the machine when its version is not the one on the stick.
pub fn round() {
    // P6-580: nor while the bridge paused it, nor while an automatic list runs (one started through the bridge, say).
    if !active() || ciclu::in_progress() || super::urgenta::stop_asked() || auto::list_in_loop() {
        return;
    }
    if crate::revenire::confirming("/usb") {
        return; // P6-550: this version's first minute: nothing starts (or updates again) before it is confirmed
    }
    let d = hubcmd::dir();
    let local_q = format!("{}/coada-os.md", d);
    let local_s = format!("{}/coada-os-stare.md.citit", d);
    for _ in 0..MAX_NOTES_PER_ROUND {
        let queue = match fetch(QUEUE_HUB, &local_q) {
            Ok(Some(t)) => t,
            Ok(None) => return, // the centre has not made a queue yet
            Err(e) => {
                auto::say(&format!("coada: {}; incerc la runda urmatoare\n", e));
                return;
            }
        };
        let state = match fetch(STATE_HUB, &local_s) {
            Ok(t) => t.unwrap_or_default(),
            Err(e) => {
                auto::say(&format!("coada: {}; incerc la runda urmatoare\n", e));
                return;
            }
        };
        let (line, start) = match next(&queue, &state) {
            Next::Empty => return,
            Next::Stopped(why) => {
                if !self::state(&state, restarted_after(&queue)).0 {
                    let r = append_state(&format!("{} ({}; o porneste doar Adrian, prin centru)\n", STOPPED, why));
                    auto::say(&format!("coada: OPRITA: {} (scris in hub: {})\n", why, if r.is_ok() { "da" } else { "NU" }));
                }
                return;
            }
            Next::Wrong(id, why) => (state_line(id, "ESUAT", &hhmm(), &format!("rand gresit: {}; {}", why.replace('\u{b7}', "-"), reader())), None),
            // P6-461: a Windows window that started: back through the Windows script = GATA, else ESUAT with why.
            Next::Resume(r) if r.is_windows() => match crate::pornire::back_from_windows("/usb", r.id) {
                crate::pornire::Trip::Back(l) => (state_line(r.id, "GATA", &hhmm(), &format!("intors din Windows: {}", l)), None),
                crate::pornire::Trip::NotBack(why) => (state_line(r.id, "ESUAT", &hhmm(), &why), None),
                crate::pornire::Trip::None => (state_line(r.id, "ESUAT", &hhmm(), "fara capat: nicio plecare in Windows pe stick"), None),
            },
            // P6-549: a list cut off and ended at a later boot (or whose end did not reach the hub): its end is on the stick.
            Next::Resume(r) if !r.list.is_empty() => {
                let id = format!("Q-{}", r.id);
                ciclu::finish_row(&id, &r.release, &r.test, &coada_lista::end_text(&id, &r.release));
                return;
            }
            // P6-550: the update ended but its line never reached the hub: the stick says how.
            Next::Resume(r) if r.is_update() => match crate::revenire::updated("/usb", &r.release) {
                Ok(what) => (state_line(r.id, "GATA", &hhmm(), &end_of(&format!("CICLU GATA ({}): {}", r.release, what)).1), None),
                Err(why) => (state_line(r.id, "ESUAT", &hhmm(), &format!("actualizarea: {}", why)), None),
            },
            // PORNIT without an end and no cycle on the stick: the cycle ended but its line never reached the hub.
            Next::Resume(r) => (state_line(r.id, "ESUAT", &hhmm(), "fara capat in hub (raportul ciclului e in rezultate/os-automat)"), None),
            Next::Start(r) if r.is_windows() => {
                if let Err(e) = windows_ready() {
                    auto::say(&format!("coada: Q-{} (fereastra Windows) asteapta: {}\n", r.id, e));
                    return;
                }
                let m = windows_minutes(&r.test).unwrap_or(WINDOWS_MIN);
                let note = format!("PLEC IN WINDOWS pentru {} min (pana la ~{} ora placii)", m, hhmm_plus(m));
                (state_line(r.id, "PORNIT", &hhmm(), &note), Some(r))
            }
            Next::Start(r) => {
                if let Err(e) = ciclu::keys() {
                    auto::say(&format!("coada: Q-{} asteapta: {}\n", r.id, e));
                    return;
                }
                if !(if r.is_update() { update_free(&r) } else { board_free(&r) }) {
                    return;
                }
                (state_line(r.id, "PORNIT", &hhmm(), &format!("{}; {}", r.release, reader())), Some(r))
            }
        };
        if let Err(e) = append_state(&line) {
            auto::say(&format!("coada: starea nu s-a scris in hub ({}); nimic pornit; incerc la runda urmatoare\n", e));
            return;
        }
        let Some(r) = start else { continue };
        if r.is_windows() {
            leave(&r);
            return;
        }
        let id = format!("Q-{}", r.id);
        auto::say(&format!("coada: {} pornit: {} pe {}\n", id, r.test, r.release));
        let row = if r.list.is_empty() { Ok(r.test.clone()) } else { coada_lista::store(&r.list) };
        let text = match row {
            Ok(row) => ciclu::start_row(&id, &r.release, &row), // restarts the machine when a new version was put in place
            Err(e) => format!("CICLU OPRIT: lista nu se poate scrie pe stick ({}); nimic pornit\n", e),
        };
        auto::say(&text);
        ciclu::finish_row(&id, &r.release, &r.test, &text);
        return;
    }
}

/// Boot-time self test (every test build).
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let t = "test-placa --tablou-viteza";
    let q = format!(
        "# Coada OS\n- Q-1 \u{b7} os-596 \u{b7} {t}\n- Q-2 \u{b7} cand-597a \u{b7} {t}\n- Q-3 \u{b7} os-59x \u{b7} {t}\n- Q-4 \u{b7} os-598 \u{b7} rm -r /\nnota\n- Q-5 \u{b7} os-599 \u{b7} {t}\n"
    );
    for ok in ["os-1", "os-596", "cand-596a", "cand-1z"] {
        assert!(release_ok(ok), "coada: `{}` trebuia primit", ok);
    }
    for bad in ["os-", "os-59x", "cand-596", "cand-596ab", "cand-a", "cand-596A", "os-1234567", "596"] {
        assert!(!release_ok(bad), "coada: `{}` trebuia refuzat", bad);
    }
    let rows = queue(&q);
    assert_eq!(rows.len(), 5, "coada: {:?}", rows);
    // 1. Empty state: the first row starts.
    assert!(matches!(next(&q, ""), Next::Start(ref r) if r.id == 1 && r.release == "os-596" && r.test == t));
    // 2. A row started and never ended (a restart in the middle): resumed, not started again.
    let s = state_line(1, "PORNIT", "10:00", "");
    assert!(matches!(next(&q, &s), Next::Resume(ref r) if r.id == 1), "coada: reluare {:?}", next(&q, &s));
    // 3. Done -> the candidate is next.
    let s = format!("{}{}", s, state_line(1, "GATA", "10:40", "trece"));
    assert!(matches!(next(&q, &s), Next::Start(ref r) if r.id == 2 && r.release == "cand-597a"));
    // 4. A failure, then the wrong release name: refused, not started.
    let s = format!("{}{}{}", s, state_line(2, "PORNIT", "10:41", ""), state_line(2, "ESUAT", "12:11", "timp depasit"));
    assert_eq!(failures_in_a_row(&s), 1);
    assert!(matches!(next(&q, &s), Next::Wrong(3, _)), "coada: {:?}", next(&q, &s));
    // 5. Wrong rows do not count as failures; a row that is not `test-placa` is refused too.
    let s = format!("{}{}", s, state_line(3, "ESUAT", "12:11", "rand gresit"));
    assert!(matches!(next(&q, &s), Next::Wrong(4, ref why) if why.contains("test-placa")), "coada: {:?}", next(&q, &s));
    let s = format!("{}{}", s, state_line(4, "ESUAT", "12:11", "rand gresit"));
    assert_eq!(failures_in_a_row(&s), 1);
    assert!(matches!(next(&q, &s), Next::Start(ref r) if r.id == 5));
    // 6. A second cycle failure in a row stops the queue.
    let s2 = format!("{}{}{}", s, state_line(5, "PORNIT", "12:12", ""), state_line(5, "ESUAT", "13:42", "paznicul a repornit"));
    assert_eq!(failures_in_a_row(&s2), 2);
    assert!(matches!(next(&q, &s2), Next::Stopped(_)));
    // 7. A GATA breaks the run of failures; everything ended -> empty.
    let s3 = format!("{}{}", s, state_line(5, "GATA", "13:00", ""));
    assert_eq!(failures_in_a_row(&s3), 0);
    assert_eq!(next(&q, &s3), Next::Empty);
    // 8. The stop line written by the OS holds even with rows left.
    assert!(matches!(next(&q, "coada: OPRITA (2 esecuri la rand, trebuie Adrian)\n"), Next::Stopped(_)));
    // 8b. C-210 (15:49 p. 4): the centre's restart line in the queue lifts the stop and the two failures before it.
    let stop = format!("{}coada: OPRITA (2 esecuri la rand: coada se opreste, trebuie Adrian)\n", s2);
    assert!(matches!(next(&q, &stop), Next::Stopped(_)), "coada: oprita inainte");
    let q5 = format!("{}coada: REPORNITA dupa Q-5 \u{b7} Adrian prin centru\n", q);
    assert_eq!(restarted_after(&q5), 5);
    assert_eq!(failures_in_a_row_after(&stop, 5), 0);
    assert_eq!(queue(&q5).len(), 5, "coada: randul repornirii nu e un rand de test");
    assert_eq!(next(&q5, &stop), Next::Empty, "coada: repornita, nimic ramas");
    let q4 = format!("{}coada: REPORNITA dupa Q-4\n", q);
    assert!(matches!(next(&q4, &stop), Next::Stopped(_)), "coada: o repornire mai veche nu ridica oprirea de dupa Q-5");
    let again = format!("{}{}{}{}", stop, state_line(6, "ESUAT", "14:00", "x"), state_line(7, "ESUAT", "15:00", "y"), "coada: OPRITA (2)\n");
    assert!(matches!(next(&q5, &again), Next::Stopped(_)), "coada: doua esecuri noi o opresc iar");
    // 9. The same Q twice: the second is wrong.
    let dup = format!("- Q-7 \u{b7} os-1 \u{b7} {t}\n- Q-7 \u{b7} os-2 \u{b7} {t}\n");
    assert!(matches!(queue(&dup).as_slice(), [Ok(_), Err((7, _))]));
    // 10. (step 3) How a cycle's text ends in the state file; the note never carries the separator or a new line.
    assert_eq!(end_of("== ciclu-test os-1 ==\nCICLU GATA (os-1): kronos --gpu: antrenare TRECE \u{b7} 3 ms\n"), ("GATA", String::from("kronos --gpu: antrenare TRECE - 3 ms")));
    assert_eq!(end_of("x\nCICLU OPRIT la actualizare: versiunea veche\n").0, "ESUAT");
    assert!(end_of("\nCICLU ESUAT: calculatorul a repornit\n").1.starts_with("CICLU ESUAT"));
    assert_eq!(end_of("nimic").0, "ESUAT");
    let (_, long) = end_of(&format!("CICLU OPRIT: {}", "x".repeat(400)));
    assert!(long.chars().count() == 160 && !long.contains('\n'));
    let line = state_line(9, end_of("CICLU GATA (os-9): TRECE").0, "14:00", &end_of("CICLU GATA (os-9): TRECE").1);
    assert!(matches!(next(&format!("- Q-9 \u{b7} os-9 \u{b7} {t}\n"), &line), Next::Empty), "coada: GATA scris de end_of inchide randul");
    // 11. (P6-453, PLAN-OS 3.1) Lines of the automatic list are rows too; the list's own words and the watchdog probes are not.
    for (line, want) in [
        ("antrenare copiaza-pachet", Ok(RowKind::List)),
        ("antrenare model-513", Ok(RowKind::List)),
        ("antrenare model-pe-stick 32990 66480", Ok(RowKind::List)),
        ("run kronos --model /disk/antrenare/punct-513/model_513_pas_400000.kgr --note-kronos /usb/antrenare", Ok(RowKind::List)),
        ("cpu proba-rezervare 500", Ok(RowKind::List)),
    ] {
        assert_eq!(row_kind(line), want, "coada: `{}`", line);
    }
    assert!(matches!(row_kind("test-placa --tablou-viteza"), Ok(RowKind::Board(_))));
    for (line, why) in [
        ("paznic proba", "reporneste"),
        ("paznic proba-nucleu", "reporneste"),
        ("ceas 120", "lista automata"),
        ("lucrare noapte", "lista automata"),
        ("live 30", "lista automata"),
        ("run kronos --gpu", "Adrian de fata"),
        ("gpu lant", "Adrian de fata"),
        ("antrenare model-513 --scrie", "Adrian de fata"),
        ("test-placa --nimic", "refuzat"),
        ("rm -r /", "test-placa"),
    ] {
        assert!(matches!(row_kind(line), Err(ref w) if w.contains(why)), "coada: `{}` -> {:?}", line, row_kind(line));
    }
    let lq = format!("- Q-11 \u{b7} os-690 \u{b7} antrenare copiaza-pachet\n- Q-12 \u{b7} os-690 \u{b7} paznic proba\n");
    assert!(matches!(next(&lq, ""), Next::Start(ref r) if r.id == 11 && r.test == "antrenare copiaza-pachet"));
    assert!(matches!(next(&lq, &state_line(11, "GATA", "14:00", "-")), Next::Wrong(12, _)));
    // 12. (P6-461, PLAN-OS 3.3) A Windows window is a row too: `windows · <minutes>`, 10..960; anything else is wrong.
    let wq = format!("- Q-20 \u{b7} windows \u{b7} 150\n- Q-21 \u{b7} windows \u{b7} 5\n- Q-22 \u{b7} windows \u{b7} doua-ore\n- Q-23 \u{b7} windows \u{b7} 961\n- Q-24 \u{b7} windows \u{b7} 960\n");
    assert!(matches!(next(&wq, ""), Next::Start(ref r) if r.id == 20 && r.is_windows() && r.test == "150"), "coada: windows {:?}", next(&wq, ""));
    let s = state_line(20, "PORNIT", "18:58", "PLEC IN WINDOWS pentru 150 min");
    assert!(matches!(next(&wq, &s), Next::Resume(ref r) if r.id == 20 && r.is_windows()), "coada: windows reluare");
    let s = format!("{}{}", s, state_line(20, "GATA", "21:32", "intors din Windows"));
    for id in [21, 22, 23] {
        assert!(matches!(queue(&wq)[id as usize - 20], Err((i, ref w)) if i == id && w.contains("windows")), "coada: Q-{} trebuia refuzat", id);
    }
    assert!(matches!(next(&wq, &s), Next::Wrong(21, _)));
    assert!(matches!(queue(&wq)[4], Ok(ref r) if r.is_windows() && windows_minutes(&r.test) == Ok(960)));
    assert!(windows_minutes("+30").is_err() && windows_minutes("10").is_ok());
    // 13. (P6-549) A whole list is one row; a wrong line refuses it; indented lines are never rows of their own.
    let nq = format!("- Q-40 \u{b7} cand-1a \u{b7} lista\n  ceas 60\n  uptime\n  - Q-99 \u{b7} os-1 \u{b7} {t}\n\n- Q-41 \u{b7} cand-1a \u{b7} lista\n  ceas 60\n  {t}\n  mem\n- Q-42 \u{b7} os-1 \u{b7} uptime\n  mem\n- Q-43 \u{b7} os-1 \u{b7} lista {}\n", "a".repeat(64));
    let rows = queue(&nq);
    assert!(rows.len() == 4 && matches!(rows[0], Err((40, _))) && matches!(rows[2], Err((42, _))) && matches!(rows[3], Err((43, _))), "coada: liste {:?}", rows);
    assert!(matches!(rows[1], Ok(ref r) if r.test == "lista" && coada_lista::boards_in(&r.list) == 1 && r.list.ends_with("ceas 60\ntest-placa --tablou-viteza\nmem\n")), "coada: {:?}", rows[1]);
    assert!(matches!(next("- Q-5 \u{b7} os-1 \u{b7} lista\n  mem\n", &state_line(5, "ASTEAPTA", "08:00", "x")), Next::Start(ref r) if r.id == 5), "coada: ASTEAPTA nu e un capat");
    // 14. (P6-550) `actualizare`: only an official release, never inside a list, no board test in it.
    let uq = "- Q-50 \u{b7} os-770 \u{b7} actualizare\n- Q-51 \u{b7} cand-766a \u{b7} actualizare\n- Q-52 \u{b7} os-770 \u{b7} actualizare --forteaza\n- Q-53 \u{b7} os-770 \u{b7} lista\n  actualizare\n";
    assert!(matches!(next(uq, ""), Next::Start(ref r) if r.id == 50 && r.is_update() && coada_lista::boards_in(&r.test) == 0), "coada: actualizare {:?}", next(uq, ""));
    let rows = queue(uq);
    assert!(rows.len() == 4 && matches!(rows[1], Err((51, ref w)) if w.contains("oficiala")) && rows[2].is_err() && rows[3].is_err(), "coada: actualizare {:?}", rows);
    // 15. (P6-569) The state says which OS read the row; PORNIT with it is still a start, a wrong row still a wrong row.
    let who = reader_words(Some("commit 5ab06b267f305964fef62303799ed8e104d7c789"), true);
    assert_eq!(who, "citit de OS-ul 5ab06b267f305964fef6 pornit de pe discul propriu");
    assert_eq!(reader_words(None, false), "citit de OS-ul versiune necunoscuta pornit de pe stick");
    let lq = format!("- Q-60 \u{b7} cand-1a \u{b7} uptime\n");
    assert!(matches!(next(&lq, &state_line(60, "PORNIT", "09:59", &format!("cand-1a; {}", who))), Next::Resume(ref r) if r.id == 60));
    let wrong = state_line(60, "ESUAT", "09:33", &format!("rand gresit: x; {}", who));
    assert!(failures_in_a_row(&wrong) == 0 && next(&lq, &wrong) == Next::Empty, "coada: P6-569");
    crate::info!("test: coada OS (P6-550): randul `actualizare` primit doar pentru os-<numar>, niciodata in lista OK");
    coada_lista::self_test();
    crate::info!("test: coada OS (P6-461): fereastra Windows `windows \u{b7} <minute>` primita, formele gresite refuzate OK");
    crate::info!("test: coada OS (P6-351): citire, reluare, randuri gresite, oprire dupa {} esecuri, capatul ciclului OK", STOP_AFTER);
    crate::info!("test: coada OS (P6-453): randurile listei automate primite, paznicul si cuvintele listei refuzate OK");
}
