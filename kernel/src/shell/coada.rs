//! P6-351 step 1 (command C-179): the OS's test queue in the hub — READING ONLY. Nothing here runs a test, touches the
//! board or writes a file; the loop that acts on the answer comes in a later step (plan `docs/plans/P6-351.md`).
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
// Used only by the self test until the queue loop (P6-351 step 3) calls it.
#![cfg_attr(not(feature = "qemu-test"), allow(dead_code))]

use super::ciclu;
use alloc::{format, string::String, vec::Vec};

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
            [_, release, test] => {
                if !release_ok(release) {
                    Err(format!("versiunea `{}` nu e os-<numar> sau cand-<numar><litera>", release))
                } else {
                    match ciclu::board_command(test) {
                        Some(Ok(_)) => Ok(Row { id, release: String::from(*release), test: String::from(*test) }),
                        Some(Err(why)) => Err(format!("randul de test refuzat: {}", why)),
                        None => Err(String::from("testul trebuie sa fie un rand `test-placa ...`")),
                    }
                }
            }
            _ => Err(String::from("forma corecta: `- Q-<nr> · os-<N> · test-placa <optiuni>`")),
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
    crate::info!("test: coada OS (P6-351): citire, reluare, randuri gresite, oprire dupa {} esecuri OK", STOP_AFTER);
}
