//! P6-TUF-11 (coada #9): a report when a program crashes. A user program that faults (an exception in ring 3) or
//! panics (`cyber_user`'s panic handler calls `crash`) is recorded here before it ends: the program, the cause, the
//! time, the OS version and the last lines of the kernel log go to `<stick or disk>/raport/cadere-<program>.txt`
//! (the newest crash of each program; "Jurnale" shows it under reports and `trimite` sends it to the hub). The last
//! crashes are kept in memory for the shell's `caderi` and for the desktop's notice (`sysinfo` 6).
//! Only the program stops; a fault in the kernel itself still stops the system (the panic journal, P6-98).
//! Inspiration (ideas only): the "a program stopped working" reports of desktop systems (a dialog plus a saved report).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Crashes kept in memory (the oldest is dropped).
const KEEP: usize = 16;
/// Kernel log lines copied into a report.
const LOG_LINES: usize = 40;
/// Where reports go, first that is mounted.
const PLACES: [&str; 2] = ["/usb", "/disk"];

pub struct Crash {
    pub number: u32,
    pub program: String,
    pub cause: String,
    pub when: String,
    /// The report file, when one was written.
    pub file: Option<String>,
}

static CRASHES: crate::sched::Mutex<Vec<Crash>> = crate::sched::Mutex::new(Vec::new());
static COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The program name as it may stand in a file name: the last path part, letters, digits, `-` and `_` only.
fn file_name(program: &str) -> String {
    let base = program.rsplit('/').next().unwrap_or(program);
    let s: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    if s.is_empty() { String::from("program") } else { s }
}

/// The report's text.
fn report_text(program: &str, cause: &str, when: &str) -> String {
    let mut t = format!(
        "== Cyber Universe: un program a cazut ==\nprogram: {}\ncauza: {}\ncand: {} (la {} s de la pornire)\nversiune: {}\n\
         Doar programul s-a oprit; sistemul merge mai departe.\n\n-- ultimele randuri din jurnalul sistemului --\n",
        program,
        cause,
        when,
        crate::time::uptime_ms().unwrap_or(0) / 1000,
        crate::versiune::running().unwrap_or_else(|| String::from("(necunoscuta)")),
    );
    let lines = crate::log::recent();
    for l in &lines[lines.len().saturating_sub(LOG_LINES)..] {
        t.push_str(l);
        t.push('\n');
    }
    t.push_str("-- sfarsit --\n");
    t
}

/// Records a crash of the current program (called on its own thread, interrupts on, before it ends).
pub fn record(cause: &str) {
    // One line, at most 200 characters (it goes into TAB-separated lines and onto the desktop's bar).
    let cause: String = cause.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
    let cause = cause.as_str();
    let program = crate::proc::current_name();
    crate::error!("cadere: programul {} a cazut: {}", program, cause);
    if program.starts_with('(') {
        // Raw code started by the kernel's own tests ("(cod)", no program file): only the log line, no report, no
        // notice (those faults are on purpose).
        return;
    }
    let number = COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
    let when = crate::revenire::now_text();
    let text = report_text(&program, cause, &when);
    let mut file = None;
    for place in PLACES {
        if !matches!(crate::fs::kind(place), Ok(crate::fs::Kind::Dir)) {
            continue;
        }
        let dir = format!("{}/raport", place);
        let _ = crate::fs::create(&dir, crate::fs::Kind::Dir);
        let path = format!("{}/cadere-{}.txt", dir, file_name(&program));
        match crate::revenire::write_file(&path, text.as_bytes()) {
            Ok(()) => {
                crate::info!("cadere: raportul e in {}", path);
                file = Some(path);
                break;
            }
            Err(e) => crate::warn!("cadere: raportul nu s-a scris: {}", e),
        }
    }
    if file.is_none() {
        crate::warn!("cadere: niciun disc sau stick pentru raport; ramane doar in jurnal");
    }
    let mut list = CRASHES.lock();
    if list.len() >= KEEP {
        list.remove(0);
    }
    list.push(Crash { number, program, cause: String::from(cause), when, file });
}

/// Crashes since boot.
pub fn count() -> u32 {
    COUNT.load(core::sync::atomic::Ordering::Relaxed)
}

/// `sysinfo` 6: the count since boot, then the newest crash as `number<TAB>program<TAB>cause<TAB>when<TAB>file`
/// (short enough for any buffer of 1 KiB; the shell's `caderi` lists all kept ones).
pub fn summary() -> String {
    let mut t = format!("{}\n", count());
    if let Some(c) = CRASHES.lock().last() {
        t.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", c.number, c.program, c.cause, c.when, c.file.as_deref().unwrap_or("-")));
    }
    t
}

/// The shell's `caderi`.
pub fn shell_lines() -> Vec<String> {
    let list = CRASHES.lock();
    if list.is_empty() {
        return alloc::vec![String::from("caderi: niciun program nu a cazut de la pornire")];
    }
    let mut out = alloc::vec![format!("caderi: {} de la pornire (ultimele {} tinute):", count(), list.len())];
    for c in list.iter() {
        out.push(format!("  #{} {} - {} - {} - raport: {}", c.number, c.when, c.program, c.cause, c.file.as_deref().unwrap_or("nescris")));
    }
    out
}
