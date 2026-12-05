//! P6-TUF-64 (coada #62 of the TUF lab): the scheduled tasks. What runs at a fixed time, and the changes asked for with
//! "Sigur?" first.
//!
//! The list is `<config>/planificate.txt` (the stick's config first, else the test disk's), one task a line:
//!
//! ```text
//! # nume | cand | ce face | pornit|oprit
//! pastile | zilnic 08:00 | amintire ia pastilele | pornit
//! copie-seara | vineri 20:30 | copii | pornit
//! agenda | la 4 ore | porneste agenda | oprit
//! ```
//!
//! When: `zilnic HH:MM`, a day of the week (`luni` … `duminica`) with `HH:MM`, or `la N ore` (1-168). Times are the
//! clock shown on the bar (the computer's clock + `fus_orar`).
//! What (only these three, nothing else from the shell): `copii` (a backup, as `copii fa`), `amintire <text>` (a notice
//! on the desktop's bar until clicked: `<stick>/amintire.txt`), `porneste <program> [args]` (one of the OS's own programs
//! from /bin; installed apps and the system's own pieces are refused).
//!
//! The last run of each task is kept in `planificate.stare` next to the list (`nume <seconds> <result>`). A task seen for
//! the first time starts counting from then (nothing runs the moment it is added); a run missed while the machine was
//! off is made once at the first chance, as the scheduled backups do. A system thread looks every 30 seconds.
//! The Settings app's start-up list and `copii` keep their own schedule; it is shown here as "sistem", never changed.
//!
//! Idea: the task scheduler of every desktop OS (a time, a repeat, an action, on / off); our own code.

use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

#[path = "../../user/src/planificare.rs"]
mod reguli;
pub use reguli::*;

/// The clock shown on the bar, in seconds since 1970; 0 without a clock.
pub fn local_now() -> u64 {
    let Some(t) = crate::drivers::rtc::now() else { return 0 };
    let days = crate::shell::copii::days_from_civil(t.year as i64, t.month as i64, t.day as i64);
    let s = days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64 + crate::ui::time_zone() as i64 * 3600;
    s.max(0) as u64
}

// ---- the files ----

const DIRS: [&str; 2] = ["/usb/config", "/disk/config"];

/// The config folder in use: the one that has the list, else the first one that exists.
fn dir() -> &'static str {
    DIRS.iter().find(|d| fs::kind(&format!("{}/planificate.txt", d)).is_ok()).or_else(|| DIRS.iter().find(|d| fs::kind(d).is_ok())).copied().unwrap_or(DIRS[0])
}

fn read_text(path: &str) -> String {
    fs::read_all(path).map(|t| String::from_utf8_lossy(&t).into_owned()).unwrap_or_default()
}

/// Writes `text` whole: `<path>.nou` first, then it takes the old file's place (a full disk never leaves half a list).
fn write_whole(path: &str, text: &str) -> Result<(), String> {
    let parent = &path[..path.rfind('/').unwrap_or(0)];
    let _ = fs::create(parent, Kind::Dir);
    let new = format!("{}.nou", path);
    let _ = fs::remove(&new);
    match fs::create(&new, Kind::File).and_then(|_| fs::write(&new, 0, text.as_bytes())) {
        Ok(n) if n == text.len() => {}
        Ok(_) => {
            let _ = fs::remove(&new);
            return Err(String::from("scriere incompleta (discul e plin?)"));
        }
        Err(e) => {
            let _ = fs::remove(&new);
            return Err(format!("nu pot scrie {}: {:?}", path, e));
        }
    }
    fs::remove(path).or_else(|e| if e == fs::FsError::NotFound { Ok(()) } else { Err(e) }).and_then(|_| fs::rename(&new, path)).map_err(|e| format!("nu pot inlocui {}: {:?}", path, e))?;
    let _ = fs::flush(path);
    Ok(())
}

fn list_path() -> String {
    format!("{}/planificate.txt", dir())
}

fn state_path() -> String {
    format!("{}/planificate.stare", dir())
}

pub fn tasks() -> (Vec<Task>, Vec<String>) {
    parse(&read_text(&list_path()))
}

/// The kept last runs: (name, seconds, result).
fn state() -> Vec<(String, u64, String)> {
    read_text(&state_path())
        .lines()
        .filter_map(|l| {
            let mut w = l.splitn(3, ' ');
            let (n, t) = (w.next()?, w.next()?.parse().ok()?);
            Some((String::from(n), t, String::from(w.next().unwrap_or(""))))
        })
        .collect()
}

fn save_state(s: &[(String, u64, String)]) -> Result<(), String> {
    let text: String = s.iter().map(|(n, t, r)| format!("{} {} {}\n", n, t, r)).collect();
    write_whole(&state_path(), &text)
}

fn set_state(s: &mut Vec<(String, u64, String)>, name: &str, t: u64, result: &str) {
    s.retain(|(n, ..)| n != name);
    s.push((String::from(name), t, String::from(result)));
}

/// Where the reminder for the desktop's bar goes: next to the stick's config (or the test disk's).
fn remind_path() -> String {
    format!("{}/amintire.txt", dir().trim_end_matches("/config"))
}

/// Does what a task says, now; the short result kept in the state.
pub fn run(t: &Task, now: u64) -> Result<String, String> {
    match &t.action {
        Action::Backup => crate::shell::copii::make(),
        Action::Remind(text) => {
            let body = format!("{}\n{}\n{}\n", text, date_text(now), t.name);
            write_whole(&remind_path(), &body)?;
            Ok(format!("amintirea e pe bara: {}", text))
        }
        Action::Start(prog, args) => {
            program_ok(prog)?;
            let path = format!("/bin/{}", prog);
            if crate::modmgr::owner_of(&path).is_some() {
                return Err(format!("{} e o aplicatie instalata; programul porneste doar programele OS-ului", prog));
            }
            let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            crate::proc::spawn_path(&path, &a).map(|pid| format!("{} pornit (proces {})", prog, pid)).map_err(|e| format!("{} nu porneste: {:?}", prog, e))
        }
    }
}

/// One look: tasks seen for the first time start counting now; the due ones that are on run. Returns what ran.
pub fn tick(now: u64) -> Vec<String> {
    let mut out = Vec::new();
    if now == 0 {
        return out;
    }
    let (list, _) = tasks();
    if list.is_empty() {
        return out;
    }
    let mut st = state();
    let before = st.clone();
    for t in &list {
        let last = st.iter().find(|(n, ..)| *n == t.name).map(|(_, l, _)| *l);
        let Some(last) = last else {
            set_state(&mut st, &t.name, now, "nou");
            continue;
        };
        if !t.on || !due(&t.when, last, now) {
            continue;
        }
        let (result, line) = match run(t, now) {
            Ok(r) => (format!("ok: {}", r), format!("planificate: {} ({}): {}", t.name, action_text(&t.action), r)),
            Err(e) => (format!("EROARE: {}", e), format!("planificate: {} ({}): EROARE: {}", t.name, action_text(&t.action), e)),
        };
        crate::info!("{}", line);
        out.push(line);
        set_state(&mut st, &t.name, now, &result);
    }
    st.retain(|(n, ..)| list.iter().any(|t| t.name == *n));
    if st != before
        && let Err(e) = save_state(&st)
    {
        crate::warn!("planificate: starea nu s-a salvat: {}", e);
    }
    out
}

/// The system thread: a look every 30 seconds (the first one a minute after start).
pub fn start() {
    use core::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::sched::spawn_system(|| {
        crate::sched::sleep_ms(60 * 1000);
        loop {
            tick(local_now());
            crate::sched::sleep_ms(30 * 1000);
        }
    });
    crate::info!("planificate: pornit ({} sarcini in lista)", tasks().0.len());
}

// ---- changes, each asked "Sigur?" first ----

/// A change waiting for `planificate confirma`.
#[derive(Clone, Debug)]
enum Change {
    Add(Task),
    Remove(String),
    Switch(String, bool),
}

static PENDING: crate::sched::Mutex<Option<Change>> = crate::sched::Mutex::new(None);

fn describe(c: &Change) -> String {
    match c {
        Change::Add(t) => format!("adaug `{}`: {}, {}", t.name, when_text(&t.when), action_text(&t.action)),
        Change::Remove(n) => format!("sterg `{}` din program", n),
        Change::Switch(n, on) => format!("{} `{}`", if *on { "pornesc" } else { "opresc" }, n),
    }
}

/// Applies a change to the list (the text of the list in, the new text out).
fn apply_to(text: &str, c: &Change) -> Result<String, String> {
    let (mut list, _) = parse(text);
    match c {
        Change::Add(t) => {
            if list.iter().any(|x| x.name == t.name) {
                return Err(format!("exista deja `{}`", t.name));
            }
            if list.len() >= MAX_TASKS {
                return Err(format!("cel mult {} sarcini", MAX_TASKS));
            }
            list.push(t.clone());
        }
        Change::Remove(n) => {
            let before = list.len();
            list.retain(|x| x.name != *n);
            if list.len() == before {
                return Err(format!("nu exista `{}`", n));
            }
        }
        Change::Switch(n, on) => match list.iter_mut().find(|x| x.name == *n) {
            Some(x) => x.on = *on,
            None => return Err(format!("nu exista `{}`", n)),
        },
    }
    // Comments and the header are kept; the task lines are written again in order.
    let mut out: String = text.lines().filter(|l| l.trim().starts_with('#')).map(|l| format!("{}\n", l)).collect();
    if out.is_empty() {
        out.push_str("# nume | cand | ce face | pornit|oprit   (vezi `ajutor planificate`)\n");
    }
    for t in &list {
        out.push_str(&line_of(t));
        out.push('\n');
    }
    Ok(out)
}

fn confirm() -> Result<String, String> {
    let c = PENDING.lock().take().ok_or_else(|| String::from("nu astepta nicio schimbare"))?;
    let path = list_path();
    let text = apply_to(&read_text(&path), &c)?;
    write_whole(&path, &text)?;
    if let Change::Add(t) = &c {
        // It starts counting now: nothing runs the moment it is added.
        let mut st = state();
        set_state(&mut st, &t.name, local_now(), "nou");
        save_state(&st)?;
    }
    Ok(format!("gata: {} ({})", describe(&c), path))
}

fn list_text(now: u64) -> String {
    let (list, bad) = tasks();
    let st = state();
    let mut out = format!("sarcini planificate ({}; ora {}):\n", list_path(), if now == 0 { String::from("necunoscuta") } else { date_text(now) });
    if list.is_empty() {
        out.push_str("  (niciuna; `planificate adauga <nume> zilnic 08:00 amintire <text>`)\n");
    }
    for t in &list {
        let s = st.iter().find(|(n, ..)| *n == t.name);
        let next_text = match (t.on, s) {
            (false, _) => String::from("oprita"),
            (true, Some((_, last, _))) => format!("urmeaza {}", date_text(next(&t.when, *last, now))),
            (true, None) => String::from("porneste de la urmatoarea privire"),
        };
        out.push_str(&format!("  {:<14} {:<16} {:<28} {}\n", t.name, when_text(&t.when), action_text(&t.action), next_text));
        if let Some((_, last, r)) = s.filter(|(_, _, r)| r != "nou") {
            out.push_str(&format!("  {:<14} ultima: {} {}\n", "", date_text(*last), r));
        }
    }
    if crate::servicii::enabled("copii") {
        out.push_str(&format!("  {:<14} {:<16} {:<28} sistem (Setari > Pornire)\n", "copii-sistem", format!("la {} ore", crate::shell::copii::hours()), "copii, cand exista cheia"));
    }
    for b in bad {
        out.push_str(&format!("  RAND GRESIT, sarit: {}\n", b));
    }
    out
}

fn ask(c: Change) -> String {
    let text = format!("planificate: {}. Sigur? `planificate confirma` (sau `planificate renunta`)\n", describe(&c));
    *PENDING.lock() = Some(c);
    text
}

fn fail(why: String) -> String {
    crate::shell::LAST_EXIT.store(1, core::sync::atomic::Ordering::Relaxed);
    format!("planificate: {}\n", why)
}

/// The words of `adauga`: the name, the time (2 or 3 words), the action.
fn parse_add(words: &[&str]) -> Result<Task, String> {
    let [name, rest @ ..] = words else { return Err(String::from("lipseste numele")) };
    name_ok(name)?;
    let n = if rest.first() == Some(&"la") { 3 } else { 2 };
    if rest.len() <= n {
        return Err(String::from("folosire: planificate adauga <nume> <cand> <ce face>"));
    }
    Ok(Task { name: String::from(*name), when: parse_when(&rest[..n])?, action: parse_action(&rest[n..])?, on: true })
}

/// `planificate …` in the shell.
pub fn command(args: &[&str]) -> String {
    match args {
        [] | ["lista"] => list_text(local_now()),
        ["adauga", rest @ ..] => parse_add(rest).map(|t| ask(Change::Add(t))).unwrap_or_else(fail),
        ["sterge", n] => ask(Change::Remove(String::from(*n))),
        ["opreste", n] => ask(Change::Switch(String::from(*n), false)),
        ["porneste", n] => ask(Change::Switch(String::from(*n), true)),
        ["confirma"] => confirm().map(|t| format!("planificate: {}\n", t)).unwrap_or_else(fail),
        ["renunta"] => match PENDING.lock().take() {
            Some(c) => format!("planificate: renuntat ({})\n", describe(&c)),
            None => String::from("planificate: nu astepta nicio schimbare\n"),
        },
        ["ruleaza", n] => {
            let (list, _) = tasks();
            let Some(t) = list.into_iter().find(|t| t.name == *n) else { return fail(format!("nu exista `{}`", n)) };
            let now = local_now();
            let r = run(&t, now);
            let mut st = state();
            set_state(&mut st, &t.name, now, &match &r {
                Ok(x) => format!("ok: {} (pornita de mana)", x),
                Err(e) => format!("EROARE: {}", e),
            });
            let _ = save_state(&st);
            r.map(|x| format!("planificate: {}: {}\n", t.name, x)).unwrap_or_else(fail)
        }
        _ => String::from(
            "folosire: planificate [lista] | adauga <nume> <cand> <ce face> | sterge|opreste|porneste|ruleaza <nume> | confirma | renunta\n  cand: zilnic HH:MM | <zi> HH:MM | la N ore;  ce face: copii | amintire <text> | porneste <program>\n",
        ),
    }
}
