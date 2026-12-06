//! P6-TUF-64 (coada #62 of the TUF lab): the rules of the scheduled tasks, shared by the kernel (which runs them,
//! `kernel/src/planificate.rs` includes this file with `#[path]`) and the `planificate` window (which changes the list).
//! Only text and time arithmetic here: no files, no system calls. The list's format is described in the kernel module.
//! Our own code.

use alloc::{format, string::String, vec::Vec};

/// The most tasks in the list.
pub const MAX_TASKS: usize = 32;

pub const DAYS: [&str; 7] = ["luni", "marti", "miercuri", "joi", "vineri", "sambata", "duminica"];

/// Programs that are pieces of the system, never started by the schedule.
pub const NOT_STARTED: [&str; 6] = ["desktop", "blocare", "prima-pornire", "lansator", "terminal", "seif"];

/// When a task runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Every day at minute-of-day.
    Daily(u32),
    /// On a day of the week (0 = Monday) at minute-of-day.
    Weekly(u8, u32),
    /// Every N hours, counted from the last run.
    Every(u32),
}

/// What a task does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Backup,
    Remind(String),
    Start(String, Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub when: When,
    pub action: Action,
    pub on: bool,
}

pub fn hm(t: &str) -> Option<u32> {
    let (h, m) = t.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && t.len() <= 5).then_some(h * 60 + m)
}

pub fn hm_text(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// `zilnic 08:00`, `vineri 20:30`, `la 4 ore`.
pub fn parse_when(words: &[&str]) -> Result<When, String> {
    match words {
        ["zilnic", t] => hm(t).map(When::Daily).ok_or_else(|| format!("ora `{}` nu e de forma HH:MM", t)),
        ["la", n, "ore" | "ora"] => match n.parse::<u32>() {
            Ok(n) if (1..=168).contains(&n) => Ok(When::Every(n)),
            _ => Err(format!("`la {} ore`: intre 1 si 168 de ore", n)),
        },
        [day, t] if DAYS.contains(day) => {
            let d = DAYS.iter().position(|x| x == day).unwrap_or(0) as u8;
            hm(t).map(|m| When::Weekly(d, m)).ok_or_else(|| format!("ora `{}` nu e de forma HH:MM", t))
        }
        _ => Err(format!("nu inteleg `{}` (zilnic HH:MM | <zi> HH:MM | la N ore)", words.join(" "))),
    }
}

pub fn when_text(w: &When) -> String {
    match w {
        When::Daily(m) => format!("zilnic {}", hm_text(*m)),
        When::Weekly(d, m) => format!("{} {}", DAYS[*d as usize % 7], hm_text(*m)),
        When::Every(h) => format!("la {} ore", h),
    }
}

pub fn program_ok(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 24 || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err(format!("`{}` nu e un nume de program", name));
    }
    if NOT_STARTED.contains(&name) {
        return Err(format!("`{}` tine de sistem si nu se porneste din program", name));
    }
    Ok(())
}

/// `copii`, `amintire <text>`, `porneste <program> [args]`.
pub fn parse_action(words: &[&str]) -> Result<Action, String> {
    match words {
        ["copii"] | ["copii", "fa"] => Ok(Action::Backup),
        ["amintire", text @ ..] if !text.is_empty() => {
            let t = text.join(" ");
            if t.len() > 80 {
                return Err(String::from("textul amintirii are cel mult 80 de litere"));
            }
            Ok(Action::Remind(t))
        }
        ["porneste", prog, args @ ..] => {
            program_ok(prog)?;
            Ok(Action::Start(String::from(*prog), args.iter().map(|a| String::from(*a)).collect()))
        }
        _ => Err(format!("nu inteleg `{}` (copii | amintire <text> | porneste <program>)", words.join(" "))),
    }
}

pub fn action_text(a: &Action) -> String {
    match a {
        Action::Backup => String::from("copii"),
        Action::Remind(t) => format!("amintire {}", t),
        Action::Start(p, args) if args.is_empty() => format!("porneste {}", p),
        Action::Start(p, args) => format!("porneste {} {}", p, args.join(" ")),
    }
}

pub fn name_ok(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 24 || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err(format!("numele `{}`: doar litere mici, cifre si `-`, cel mult 24", name));
    }
    Ok(())
}

/// One line of the list; None for comments and empty lines, Err for a line that does not make sense.
pub fn parse_line(line: &str) -> Option<Result<Task, String>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let parts: Vec<&str> = line.split('|').map(|p| p.trim()).collect();
    let [name, when, action, rest @ ..] = parts.as_slice() else {
        return Some(Err(format!("`{}`: trebuie `nume | cand | ce face | pornit`", line)));
    };
    let on = match rest {
        [] | ["pornit"] => true,
        ["oprit"] => false,
        _ => return Some(Err(format!("`{}`: la sfarsit `pornit` sau `oprit`", line))),
    };
    Some((|| {
        name_ok(name)?;
        let w: Vec<&str> = when.split_whitespace().collect();
        let a: Vec<&str> = action.split_whitespace().collect();
        Ok(Task { name: String::from(*name), when: parse_when(&w)?, action: parse_action(&a)?, on })
    })())
}

pub fn line_of(t: &Task) -> String {
    format!("{} | {} | {} | {}", t.name, when_text(&t.when), action_text(&t.action), if t.on { "pornit" } else { "oprit" })
}

/// The tasks of a list's text and the lines that are wrong.
pub fn parse(text: &str) -> (Vec<Task>, Vec<String>) {
    let (mut tasks, mut bad) = (Vec::new(), Vec::new());
    for l in text.lines() {
        match parse_line(l) {
            Some(Ok(t)) if tasks.len() < MAX_TASKS && !tasks.iter().any(|x: &Task| x.name == t.name) => tasks.push(t),
            Some(Ok(t)) => bad.push(format!("`{}`: nume repetat sau prea multe sarcini", t.name)),
            Some(Err(e)) => bad.push(e),
            None => {}
        }
    }
    (tasks, bad)
}

/// The latest planned time not after `now` (seconds, local clock) for the fixed times; None for "every N hours".
pub fn last_slot(w: &When, now: u64) -> Option<u64> {
    let day = now / 86400;
    let minute_now = (now % 86400) / 60;
    match *w {
        When::Daily(m) => {
            let d = if m as u64 <= minute_now { day } else { day.checked_sub(1)? };
            Some(d * 86400 + m as u64 * 60)
        }
        When::Weekly(wd, m) => {
            // 1970-01-01 was a Thursday (3 with Monday = 0).
            let today = ((day + 3) % 7) as u8;
            let mut back = (today + 7 - wd) % 7;
            if back == 0 && (m as u64) > minute_now {
                back = 7;
            }
            Some(day.checked_sub(back as u64)? * 86400 + m as u64 * 60)
        }
        When::Every(_) => None,
    }
}

/// Whether a task last run (or first seen) at `last` is due at `now`.
pub fn due(w: &When, last: u64, now: u64) -> bool {
    match *w {
        When::Every(h) => now >= last + h as u64 * 3600,
        _ => last_slot(w, now).is_some_and(|s| s > last),
    }
}

/// The next time it runs after `now` (a missed one: now).
pub fn next(w: &When, last: u64, now: u64) -> u64 {
    if due(w, last, now) {
        return now;
    }
    match *w {
        When::Every(h) => last + h as u64 * 3600,
        When::Daily(_) => last_slot(w, now).unwrap_or(0) + 86400,
        When::Weekly(..) => last_slot(w, now).unwrap_or(0) + 7 * 86400,
    }
}

/// `AAAA-LL-ZZ HH:MM` of seconds since 1970 (the usual days-to-civil arithmetic).
pub fn date_text(t: u64) -> String {
    let z = (t / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, (t % 86400) / 3600, (t % 3600) / 60)
}
