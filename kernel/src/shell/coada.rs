//! P6-351 (command C-179): the OS's test queue in the hub. Step 1: reading it (pure functions). Step 3: `round`, called by
//! the `hub asculta` loop after the hub commands — only when Adrian's switch `/usb/hub/coada-pornita` is on the stick and
//! both cycle keys hold: it takes the next row, writes `PORNIT` in the hub and starts `ciclu::start_row`; the cycle's
//! report (`ciclu::report`, after the restart) writes `GATA` / `ESUAT` through `note_end` (plan `docs/plans/P6-351.md`).
//!
//! One writer per file (the hub's rule):
//! - `placa/coada-os.md`, written ONLY by the command centre, one test per line:
//!   `- Q-<nr> · os-<N> · test-placa <options>` (or `cand-<N><letter>`, a TUF candidate prerelease, P6-348);
//! - `placa/coada-os-stare.md`, written ONLY by the OS: `Q-<nr> · PORNIT HH:MM`, then `Q-<nr> · GATA …` or
//!   `Q-<nr> · ESUAT …`; the line `coada: OPRITA …` stops the queue until Adrian (through the centre) removes it.
//! The OS takes the first `Q-<nr>` of the queue that has no GATA / ESUAT in its state file. A `PORNIT` without an end
//! means the cycle was cut (a restart in the middle): that row is resumed, never started a second time from zero.
//! Two cycle failures in a row (ESUAT, wrong rows not counted) stop the queue.
//! Idea: job queues of hardware test labs; our own code and format.
use super::{auto, ciclu, hubcmd};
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

/// One test row of the centre's queue.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Row {
    pub id: u32,
    /// `os-<N>` or `cand-<N><letter>`.
    pub release: String,
    /// The `test-placa …` line, checked by the same rules as `auto/teste.txt`.
    pub test: String,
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
    for line in text.lines() {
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
                .map(|_| Row { id, release: String::from(WINDOWS_ROW), test: String::from(*minutes) }),
            [_, release, test] => {
                if !release_ok(release) {
                    Err(format!("versiunea `{}` nu e os-<numar> sau cand-<numar><litera>", release))
                } else {
                    row_kind(test).map(|_| Row { id, release: String::from(*release), test: String::from(*test) })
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

/// The OS's state file, line by line in order: (id, what happened).
fn state(text: &str) -> (bool, Vec<(u32, End)>) {
    let mut stopped = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches("- ");
        if line.starts_with(STOPPED) {
            stopped = true;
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
        out.push((id, end));
    }
    (stopped, out)
}

/// Cycle failures at the end of the state file, in a row (a GATA breaks the run; wrong rows are skipped).
pub fn failures_in_a_row(state_text: &str) -> usize {
    let (_, lines) = state(state_text);
    let mut n = 0;
    for (_, end) in lines.iter().rev() {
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
    let (stopped, lines) = state(state_text);
    if stopped {
        return Next::Stopped(String::from("coada e OPRITA in coada-os-stare.md (o porneste doar Adrian, prin centru)"));
    }
    let failures = failures_in_a_row(state_text);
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
    match append_state(&state_line(nr, what, &hhmm(), &note)) {
        Ok(()) => format!("da ({} {})", what, note),
        Err(e) => format!("NU ({}); runda urmatoare il noteaza ESUAT fara capat", e),
    }
}

/// P6-461: whether the OS may leave for Windows now: Adrian's key on the stick and the board free.
fn windows_ready() -> Result<(), String> {
    let key = format!("{}/{}", hubcmd::dir(), WINDOWS_KEY);
    if fs::kind(&key).is_err() {
        return Err(format!("lipseste {} (cheia lui Adrian: fara ea OS-ul nu pleaca singur in Windows)", key));
    }
    if crate::net::telecomanda::board_running() {
        return Err(String::from("ruleaza o comanda pe placa video; plec dupa ea"));
    }
    Ok(())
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
    if fs::kind(&switch_path()).is_err() || ciclu::in_progress() {
        return;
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
                if !state.lines().any(|l| l.trim_start_matches("- ").starts_with(STOPPED)) {
                    let r = append_state(&format!("{} ({}; o porneste doar Adrian, prin centru)\n", STOPPED, why));
                    auto::say(&format!("coada: OPRITA: {} (scris in hub: {})\n", why, if r.is_ok() { "da" } else { "NU" }));
                }
                return;
            }
            Next::Wrong(id, why) => (state_line(id, "ESUAT", &hhmm(), &format!("rand gresit: {}", why.replace('\u{b7}', "-"))), None),
            // P6-461: a Windows window that started: back through the Windows script = GATA, else ESUAT with why.
            Next::Resume(r) if r.is_windows() => match crate::pornire::back_from_windows("/usb", r.id) {
                crate::pornire::Trip::Back(l) => (state_line(r.id, "GATA", &hhmm(), &format!("intors din Windows: {}", l)), None),
                crate::pornire::Trip::NotBack(why) => (state_line(r.id, "ESUAT", &hhmm(), &why), None),
                crate::pornire::Trip::None => (state_line(r.id, "ESUAT", &hhmm(), "fara capat: nicio plecare in Windows pe stick"), None),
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
                (state_line(r.id, "PORNIT", &hhmm(), &r.release), Some(r))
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
        let text = ciclu::start_row(&id, &r.release, &r.test); // restarts the machine when a new version was put in place
        auto::say(&text);
        auto::say(&format!("coada: {}: capatul in hub: {}\n", id, note_end(&id, &text)));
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
    crate::info!("test: coada OS (P6-461): fereastra Windows `windows \u{b7} <minute>` primita, formele gresite refuzate OK");
    crate::info!("test: coada OS (P6-351): citire, reluare, randuri gresite, oprire dupa {} esecuri, capatul ciclului OK", STOP_AFTER);
    crate::info!("test: coada OS (P6-453): randurile listei automate primite, paznicul si cuvintele listei refuzate OK");
}
