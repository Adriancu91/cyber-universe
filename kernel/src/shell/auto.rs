//! The automatic test mode (task P6-41, command C-53): the workstation runs read-only tests on its own.
//!
//! At boot, before the desktop, if `<stick>/auto/teste.txt` exists, the OS runs its commands one by one — only the ones on
//! the allow-list (nothing that writes to the video card: `gpu i6 --scrie` and any `--scrie` are refused) — writes
//! `auto/raport-<date>.txt` as it goes (a line "in lucru: <command>" before each command, then its output), renames the list
//! to `teste-facut-<date>.txt` so it never runs twice, and restarts the machine (Windows comes back: the stick was a one-time
//! boot).
//!
//! The safety clock: a system thread restarts the machine when the list has not finished in `ceas N` minutes (default 10).
//! The report already holds everything up to the stuck command. A marker `auto/in-lucru.txt` exists while the list runs:
//! if a boot finds it next to `teste.txt`, the last run was cut off — the list is not run again, the report gets
//! "INTRERUPT", the list is renamed, and the machine restarts (no endless loop).
//!
//! List format: one command per line; `#` starts a comment; `ceas N` = minutes for the safety clock (1-120).
//!
//! P6-96 (command C-143): `test-placa [--i9 c135]` is the one command that writes to the card, and only with BOTH of Adrian's
//! keys (`hub/permite-test-placa` on the stick + the decision `ciclu-test activat` in the hub's DECIZII.md, read over the
//! network when the command comes): `gpu recupereaza`, the chain (+ #513 with `kronos --gpu` when it is on the stick), the
//! report + the gpu journal sent to the hub. Without the keys it is refused like every other writing command.
//! P6-109 (C-159): `live <minute>` opens the live channel (shell/live.rs); the safety clock is pushed on while it works.
//! Idea: unattended test runners that boot once into a test image (CI hardware labs); our own code.

use super::{coada_lista, raport};
use crate::fs::{self, FsError, Kind};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering};

/// Where the list and the reports live: the stick; in the `auto` test builds the test disk.
#[cfg(not(any(feature = "test-auto", feature = "test-ghpush")))]
pub(super) const DIR: &str = "/usb/auto";
/// The `ghpush` test build has no stick (as `hubcmd::dir`).
#[cfg(feature = "test-ghpush")]
pub(super) const DIR: &str = "/etc/auto";
#[cfg(feature = "test-auto")]
pub(super) const DIR: &str = "/disk/auto";

const DEFAULT_MINUTES: u64 = 10;
pub(super) const MAX_MINUTES: u64 = 120;
const MAX_COMMANDS: usize = 100;

/// Uptime (ms) after which the safety clock restarts the machine; 0 = not armed.
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);

/// P6-444 (C-197, the centre's note of 13 Dec 04:15, point 3): the report of the list running now, so a long job can
/// write `pe parcurs` rows into it while it works (the first night in the OS left only the 1 122-byte head: a board
/// test's rows reached the report only at its end).
static LIST_REPORT: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);

/// P6-444: one `pe parcurs <time>: <text>` row in the list's report now (on the stick at once), and the same text in
/// the log (what `agent veghe` reads). Outside a list only the log line.
pub fn progress(text: &str) {
    // The log line stays under the log's 256 bytes (a longer one loses its end of line); the report gets it whole.
    let short: String = text.chars().take(190).collect();
    crate::info!("pe parcurs: {}{}", short, if short.len() < text.len() { " [...]" } else { "" });
    // P6-510: after a long run's rows, first in its file on the own disk; a stick that refused the rows is left alone.
    super::randuri::sign(text);
    let path = LIST_REPORT.lock().clone();
    if let Some(path) = path.filter(|p| !super::randuri::skip(p)) {
        Report::open(&path).add(&format!("pe parcurs {}: {}\n", now_text(), text));
    }
}

/// P6-206 (C-166 step 3): the thread of `agent veghe` the list started in the background (0 = none). Its console text
/// goes only to the serial port (`syscall::console_out`), never into the report of the command running beside it.
static WATCH: AtomicU64 = AtomicU64::new(0);

/// P6-606 (C-210 nota 10:34 (1)): before a board test of the list takes the graphics card, a large banner on the screen.
/// While the card computes the monitor may keep its last picture (the OS has no display driver of its own to refresh
/// it), so the person beside the computer must not think it hung and restart it; the remote screen shows the work.
fn board_banner() {
    let drawn = crate::gfx::console::banner(&["PLACA VIDEO LUCREAZĂ", "ecranul poate rămâne neschimbat până la capătul testului", "nu reporniți calculatorul; urmăriți pe telefon (Telecomanda, puntea)"]);
    crate::info!("ecran: randul mare inaintea placii video (P6-606): {}", if drawn { "pus" } else { "fara ecran de text (nimic desenat)" });
}

/// P6-206 / P6-497 / P6-742: whether the background `agent veghe` starts before this row: a board test, a long job, a
/// `run kronos`, or any row of a list with `ore-max N` (`ore_max_ms` > 0; a long list, whatever its rows are).
fn watch_row(cmd: &str, ore_max_ms: u64) -> bool {
    let first = cmd.split_whitespace().next().unwrap_or("");
    ore_max_ms > 0 || first.starts_with("test-placa") || first == "lucrare" || cmd.split_whitespace().take(2).eq(["run", "kronos"])
}

/// P6-206: the thread of the background `agent veghe` (0 = none).
pub fn watch_thread() -> u64 {
    WATCH.load(Ordering::Relaxed)
}

/// P6-206: where the agent looks for its secrets (the key, the GitHub token): the stick, then the disk.
const WATCH_SECRETS: [&str; 4] = ["/usb/claude.cheie", "/usb/github.token", "/disk/claude.cheie", "/disk/github.token"];

/// P6-206: before the first `test-placa` / `lucrare` / `run kronos` (P6-497) of the list, `agent veghe` (every 10 minutes, sooner on a new
/// error line) in the background — only when the key or the GitHub token is there (otherwise it has nowhere to write
/// but the stick, and nothing to summarise with). Once per list.
fn watch_start(out: &mut Report) {
    if WATCH.load(Ordering::Relaxed) != 0 || fs::read_all("/bin/agent").is_err() {
        return;
    }
    if !WATCH_SECRETS.iter().any(|p| fs::kind(p).is_ok()) {
        return;
    }
    let line = match crate::proc::spawn_path("/bin/agent", &["agent", "veghe"]) {
        Ok(id) => {
            WATCH.store(id, Ordering::Relaxed);
            format!("auto: agent veghe pornit in fundal (id {}): cifrele in hub la ~2 min, rezumatul lui Claude la ~10 min si la orice abatere\n", id)
        }
        Err(e) => format!("auto: agent veghe nu a pornit: {}\n", e.message()),
    };
    say(&line);
    out.add(&line);
}

/// P6-206: at the end of the list the background agent is stopped (up to 30 s for it to end), then one last tour
/// (`agent veghe 0 1`, its output in the report) so `live/os-agent.md` shows the state at the end.
fn watch_stop(out: &mut Report) {
    let id = WATCH.load(Ordering::Relaxed);
    if id == 0 {
        return;
    }
    crate::proc::kill(id);
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    while crate::proc::running(id) && crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0) < 30_000 {
        crate::sched::sleep_ms(100);
    }
    let ended = !crate::proc::running(id);
    WATCH.store(0, Ordering::Relaxed);
    let line = format!("auto: agent veghe oprit (id {}{}); tura finala:\n", id, if ended { "" } else { ", NU s-a oprit in 30 s" });
    say(&line);
    out.add(&line);
    if !ended {
        return;
    }
    super::emit_capture_begin();
    super::program_capture_begin();
    super::dispatch("agent veghe 0 1");
    // The program's own lines were already printed as they came; only the shell's are printed here.
    let shell = super::emit_capture_end();
    crate::print!("{}", shell);
    crate::serial_print!("{}", shell);
    out.add(&shell);
    out.add(&super::program_capture_end());
}

/// P6-391: `== heap <when>: <used> / <mapped> KiB (limita <max> MiB) ==` for the report.
fn heap_line(when: &str) -> String {
    let (used, mapped) = crate::mem::heap::stats();
    format!("== heap {}: {} / {} KiB (limita {} MiB) ==\n", when, used / 1024, mapped / 1024, crate::mem::heap::HEAP_MAX / (1024 * 1024))
}

/// P6-391: true while the list (or a long job taken up at boot) runs unattended with the safety clock armed — the panic
/// handler then restarts the machine instead of halting forever (nobody is there to see the screen).
pub fn unattended() -> bool {
    DEADLINE_MS.load(Ordering::Relaxed) != 0
}

/// Runs the list if there is one (never returns then: the machine restarts). Without a list: returns at once.
pub fn run_if_present() {
    let list = format!("{}/teste.txt", DIR);
    let Ok(bytes) = fs::read_all(&list) else { return };
    // RO97-1 (hub e25-revizie-os T97): the list holds the machine from here to `close_list`, not only between its rows.
    LIST_OPEN.store(true, Ordering::Release);
    let marker = format!("{}/in-lucru.txt", DIR);
    let stamp = date_stamp();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let plan = parse(&text);
    // P6-510: the rows of a long run that never reached the stick (it stopped answering, or the machine did). Before the
    // marker is looked at, so a cut-off list copies them too; with the safety clock on, in case the stick hangs again.
    arm(plan.limit_ms);
    let copied = super::randuri::copy_pending();
    for row in &copied {
        say(&format!("auto: {}\n", row));
    }
    // P6-459 (C-198 3.2): a cut-off list goes on from its #513 training row when the list asks (`reia N`) and the
    // checkpoint on the own disk is unfinished; otherwise the old INTRERUPT.
    let mut resumed: Option<(usize, String, String)> = None;
    // P6-470 (C-197, centre note 14 Dec 18:25): the marker names the list it belongs to (its SHA-256). A marker left by a
    // run that was cut off (a reset by hand) next to a list put on the stick after it is not this list's: the old run is
    // noted INTRERUPT in its report and the new list runs. A marker of the same list (or one without the line, written
    // before P6-470) keeps the old rule: the list is not run again.
    let list_sha = super::antrenare::sha256_hex(&bytes);
    let mut other_list = None;
    if let Ok(raw) = fs::read_all(&marker) {
        let raw = String::from_utf8_lossy(&raw).into_owned();
        if let Some(sha) = marker_list_sha(&raw).filter(|sha| *sha != list_sha) {
            let prev = String::from(raw.lines().next().unwrap_or("").trim());
            coada_lista::ended(sha, "ESUAT", "lista taiata; pe stick era deja alta lista", &prev);
            other_marker(&prev, sha, &list_sha, &marker);
            other_list = Some(prev);
        }
    }
    if let (true, Ok(prev)) = (other_list.is_none(), fs::read_all(&marker)) {
        let prev = String::from(String::from_utf8_lossy(&prev).lines().next().unwrap_or("").trim());
        let old = if prev.starts_with(DIR) { fs::read_all(&prev).map(|b| String::from_utf8_lossy(&b).into_owned()).ok() } else { None };
        let why = match old {
            Some(old) => match super::reluare::decide(&old, &plan.commands, plan.resumes, super::reluare::point_on_disk(&old)) {
                Ok((idx, line)) => {
                    resumed = Some((idx, line, prev.clone()));
                    None
                }
                Err(why) => Some(why),
            },
            None => Some(String::from("raportul rularii taiate nu se citeste")),
        };
        if let Some(why) = why {
            if plan.resumes > 0 {
                say(&format!("auto: lista cere reluarea (reia {}), dar NU se reia: {}\n", plan.resumes, why));
            }
            coada_lista::ended(&list_sha, "ESUAT", &format!("lista taiata (pana, blocare sau repornire): {}", why), &prev);
            interrupted_why(&list, &marker, &prev, &stamp, (plan.resumes > 0).then_some(why.as_str()), plan.stay_on);
            return;
        }
    }

    let report = match &resumed {
        Some((_, _, old)) => old.clone(),
        None => free_name(&format!("{}/raport-{}", DIR, stamp)),
    };
    let mut out = if resumed.is_some() { Report::open(&report) } else { Report::create(&report) };
    *LIST_REPORT.lock() = Some(report.clone());
    say(&format!("auto: lista {}: {} comenzi, ceasul de siguranta {} {}\n", list, plan.commands.len(), plan.limit, plan.unit));
    arm(plan.limit_ms);
    let marker_text = format!("{}\n{}{}\n", report, MARKER_SHA, list_sha);
    let _ = fs::create(&marker, Kind::File).and_then(|_| fs::write(&marker, 0, marker_text.as_bytes()).map(|_| ())).and_then(|_| fs::flush(&marker));
    for row in &copied {
        out.add(&format!("inainte de lista: {}\n", row));
    }
    if let Some(prev) = &other_list {
        out.add(&format!(
            "inainte de lista: marcajul ramas de la o rulare taiata (raport {}) era al altei liste; rularea veche notata INTRERUPT, lista de acum ruleaza (P6-470)\n",
            prev
        ));
    }

    let first_row = match &resumed {
        Some((idx, line, _)) => {
            say(&format!("auto: {}\n", line));
            out.add(&format!("\n{}\n(pornirea din {}: calculatorul s-a oprit in timpul acestui rand; randurile de dinainte nu se mai ruleaza)\n", line, now_text()));
            *idx
        }
        None => 0,
    };
    if resumed.is_none() {
        out.add(&format!(
            "== bucla automata: raport Cyber Universe OS ==\nlista: {}\nnucleu: cyber-universe {} (cyber-gpu {})\n",
            list,
            env!("CARGO_PKG_VERSION"),
            crate::drivers::gpu::CYBER_GPU_REV
        ));
        if let Ok(v) = fs::read_all("/usb/VERSIUNE") {
            out.add(&format!("/usb/VERSIUNE: {}\n", String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim()));
        }
        out.add(&format!("pornit: {} · ceasul de siguranta: {} {}\n", now_text(), plan.limit, plan.unit));
        for w in &plan.warnings {
            out.add(&format!("atentie: {}\n", w));
        }
        if plan.stay_ms > 0 {
            out.add(&format!("dupa lista: OS-ul ramane pornit {} cu telecomanda (ecranul prin retea), apoi reporneste\n", plan.stay_text));
        }
        if plan.stay_on {
            out.add("dupa lista: OS-ul ramane pornit, fara repornire (`ramai`, C-198 3.2)\n");
        }
        if plan.resumes > 0 {
            out.add(&format!("dupa o pana: antrenarea #513 cu puncte se reia de la ultimul punct, de cel mult {} ori (`reia`, C-198 3.2)\n", plan.resumes));
        }
    }
    // P6-464 (C-200 c): the emergency stop and the list's limit, on the screen and in the report.
    super::urgenta::start_limits(plan.ore_max_ms);
    let limit_line = super::urgenta::status_with_limit();
    say(&format!("auto: {}\n", limit_line));
    out.add(&format!("{}\n", limit_line));

    let start = crate::time::uptime_ms().unwrap_or(0);
    let (mut ran, mut refused) = (0usize, 0usize);
    let mut refused_notes = 0usize;
    // P6-549: what the board tests and the exams of the list said, for the queue's state.
    let mut results: Vec<String> = Vec::new();
    let total = plan.commands.len();
    LIST_LOOP.store(true, Ordering::Release);
    // T54-1 (e25-revizie-os): a refused copy aside counts only for the `antrenare punct-nou` of the same list.
    super::antrenare_model513::ASIDE_REFUSED.store(false, Ordering::SeqCst);
    // P6-703 (RO72-1): likewise a package refused by `antrenare verifica-pachet` counts only for its own list.
    super::antrenare_verifica_pachet::LIST_REFUSED.store(false, Ordering::SeqCst);
    for (i, cmd) in plan.commands.iter().enumerate().skip(first_row) {
        // P6-463 (C-200): a level-1 emergency stop from the hub: no further row; the list ends here.
        if super::urgenta::stop_asked() {
            let line = format!(
                "\n== OPRIRE DE URGENTA (C-200): randurile {}..{} nu se mai ruleaza; lista se inchide, apoi repornire (Windows) ==\n",
                i + 1,
                total
            );
            say(&line);
            out.add(&line);
            let secs = crate::time::uptime_ms().unwrap_or(0).saturating_sub(start) / 1000;
            out.add(&format!("\nREZULTAT: {} rulate, {} refuzate, {} s; oprita de urgenta\n", ran, refused, secs));
            watch_stop(&mut out);
            DEADLINE_MS.store(0, Ordering::Relaxed);
            coada_lista::ended(&list_sha, coada_lista::EMERGENCY, "oprire de urgenta in timpul listei", &report);
            close_list(&list, &marker, &stamp);
            LIST_LOOP.store(false, Ordering::Release);
            super::urgenta::finish_from_list();
            return;
        }
        out.add(&format!("\n== [{}/{}] {} ==\n", i + 1, total, cmd));
        // P6-391 (centre note 7 Dec 06:03): the kernel heap before every command, so a command that keeps memory shows.
        out.add(&heap_line("inainte"));
        // P6-206 (C-166 step 3): `agent veghe` in the background from the first board test or long job on. P6-497: from a
        // `run kronos` row too: the exams of 16 Dec took 98 minutes before the first board test, and the hub saw nothing.
        // P6-742 (C-221 (B)): and from the first row of a list with `ore-max N` (every long list has one, P6-464): the short
        // list of 1 Jan 04:19 (`punct-513`, `model-pe-stick 193803`, `punct-513`, `ore-max 1`) had none of the rows above,
        // so no tour reached the hub in 62 minutes and the centre thought the machine hung.
        let first = cmd.split_whitespace().next().unwrap_or("");
        if watch_row(cmd, plan.ore_max_ms) {
            watch_start(&mut out);
        }
        // P6-464 (C-200 a): a long run only in a list with `ore-max N`.
        if plan.ore_max_ms == 0 && super::urgenta::long_row(cmd) {
            refused += 1;
            let why = "o rulare lunga cere `ore-max N` in lista (C-200: la depasire oprirea de urgenta nivelul 1, singura)";
            say(&format!("auto: [{}/{}] REFUZAT: {} ({})\n", i + 1, total, cmd, why));
            out.add(&format!("REFUZAT: {} (nimic nu s-a scris in placa)\n", why));
            board_refused_note(i + 1, total, cmd, None, why, &mut refused_notes);
            continue;
        }
        // P6-464, test builds only: `asteapta-test N` = a row that takes N seconds (the list's limit is crossed in it).
        #[cfg(feature = "test-auto")]
        if let ["asteapta-test", n] = cmd.split_whitespace().collect::<Vec<_>>().as_slice() {
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, cmd));
            crate::sched::sleep_ms(n.parse::<u64>().unwrap_or(1) * 1000);
            ran += 1;
            continue;
        }
        // P6-756, test builds only: `uita-semnul-test` = the restart of RO55-1: the memory of the list (the NU of
        // `antrenare punct-deoparte`) is lost, the disk is not.
        #[cfg(feature = "test-auto")]
        if cmd.trim() == "uita-semnul-test" {
            super::antrenare_model513::ASIDE_REFUSED.store(false, Ordering::SeqCst);
            say(&format!("auto: [{}/{}] uita-semnul-test: semnul NU al copiei sters din memorie (ca dupa o repornire)\n", i + 1, total));
            out.add("semnul NU al copiei sters din memorie (ca dupa o repornire)\n");
            ran += 1;
            continue;
        }
        // P6-703 (C-216 note 30 Dec 17:35 (3), RO72-1): the package was refused by `antrenare verifica-pachet` above (e.g.
        // 12 layers where the list asks `--forma 16x768`), or its copy did not end whole (RO77-1): a row that reads it does not
        // run; nothing goes to the board.
        if super::antrenare_verifica_pachet::reads_package(cmd) && super::antrenare_verifica_pachet::LIST_REFUSED.load(Ordering::SeqCst) {
            refused += 1;
            let why = "antrenare #513 pe placa: NU A RULAT: pachetul noptii REFUZAT de `antrenare verifica-pachet` sau copia lui neincheiata de `antrenare copiaza-pachet` (un rand de mai sus, RO72-1 / RO77-1); nimic trimis";
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, why));
            out.add(&format!("{}\n", why));
            results.push(String::from(why));
            board_refused_note(i + 1, total, cmd, None, why, &mut refused_notes);
            continue;
        }
        // RO84-2 (hub e25-revizie-os, trecerea 84): a copy aside that said NU holds back the package's rows too, while a
        // checkpoint is on the disk. T54-1 stopped them only through `antrenare punct-nou`; a list without it (the night that
        // starts from the model of the night before, whose checkpoint's model is out) would write over that checkpoint at its
        // first point, with its m and v, though the copy was not made (e.g. a `.nou` left by a cut copy).
        if super::antrenare_verifica_pachet::reads_package(cmd)
            && super::antrenare_model513::ASIDE_REFUSED.load(Ordering::SeqCst)
            && [crate::drivers::gpu_i14::CKPT_513_PATH, crate::drivers::gpu_i14::CKPT_513_PATH_SIM].iter().any(|p| fs::kind(p).is_ok())
        {
            refused += 1;
            let why = "antrenare #513 pe placa: NU A RULAT: `antrenare punct-deoparte` de mai sus a spus NU, deci punctul de pe disc nu e copiat deoparte (RO84-2); punctul neatins, nimic trimis";
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, why));
            out.add(&format!("{}\n", why));
            results.push(String::from(why));
            board_refused_note(i + 1, total, cmd, None, why, &mut refused_notes);
            continue;
        }
        // P6-705 (RO73-3, e25-revizie-os T73): `antrenare punct-nou` before the list's `antrenare verifica-pachet` would write the
        // agreement before the package's verdict, and a REFUSED package would leave it on the disk for a later list (as T48-1).
        // The agreement comes only after the verdict: such a row is refused, nothing written.
        // RO90-1 (e25-revizie-os, trecerea 90): a `timp antrenare verifica-pachet` below is the same row (refused later,
        // RO89-1), so the look ahead skips the `timp` in front.
        if cmd.split_whitespace().take(2).eq(["antrenare", "punct-nou"])
            && plan.commands[i + 1..].iter().any(|c| c.split_whitespace().skip_while(|w| *w == "timp").take(2).eq(["antrenare", "verifica-pachet"]))
        {
            refused += 1;
            let why = "antrenare punct-nou: REFUZAT (RO73-3): `antrenare verifica-pachet` vine mai jos in lista; acordul se scrie doar dupa verdictul pachetului (pune `verifica-pachet` inaintea lui `punct-nou`); nimic scris, punctul ramane neatins";
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, why));
            out.add(&format!("{}\n", why));
            continue;
        }
        // P6-756 (RO55-1, e25-revizie-os trecerea 55): in a list with `antrenare punct-deoparte` above, the agreement is
        // written only if the copy is on the disk, whole (same size, same SHA-256 as the checkpoint, both read now). The NU of
        // the copy lives only in memory (`ASIDE_REFUSED`): a restart forgets it, the disk does not. When the NU is still
        // remembered, `punct-nou` refuses in its own words (T54-1), so the disk is read only when it is not.
        if cmd.split_whitespace().take(2).eq(["antrenare", "punct-nou"])
            && plan.commands[..i].iter().any(|c| c.split_whitespace().take(2).eq(["antrenare", "punct-deoparte"]))
            && !super::antrenare_model513::ASIDE_REFUSED.load(Ordering::SeqCst)
        {
            if let Err(e) = super::antrenare_model513::aside_on_disk() {
                refused += 1;
                let why = format!(
                    "antrenare punct-nou: REFUZAT (RO55-1): lista are `antrenare punct-deoparte`, dar copia punctului nu e pe disc intreaga ({}); acordul nu se scrie, punctul ramane neatins",
                    e
                );
                say(&format!("auto: [{}/{}] {}\n", i + 1, total, why));
                out.add(&format!("{}\n", why));
                continue;
            }
        }
        // P6-96 (C-143): the board test, with Adrian's keys instead of the allow-list. P6-139 (C-158 point 5): up to
        // `MAX_BOARD_TESTS` of them in one power-on, each with its own report.
        // P6-444 (C-197 note 13 Dec 04:15): a board test's own rows reach the report only at its end; this row says it
        // started (the `pe parcurs` rows of a long run follow it), so an INTRERUPT knows which command it was.
        // P6-705 (RO73-2, e25-revizie-os T73): only after the refusals above (`ore-max`, the package), so a refused row never
        // shows "PLACA VIDEO LUCREAZA" or `in lucru (inceput)` first.
        if first == "test-placa-sim" || super::ciclu::board_command(cmd).is_some_and(|r| r.is_ok()) {
            board_banner();
            out.add(&format!("in lucru (inceput): {} (de la {}; randurile `pe parcurs` de mai jos vin cat ruleaza, restul la sfarsit)\n", cmd, now_text()));
        }
        #[cfg(feature = "test-auto")]
        let sim = board_test_sim(cmd);
        #[cfg(not(feature = "test-auto"))]
        let sim: Option<Result<String, String>> = None;
        let board = match sim {
            Some(r) => Some(r),
            None => super::ciclu::board_command(cmd).map(board_test),
        };
        if let Some(outcome) = board {
            match outcome {
                Ok(text) => {
                    out.add(&text);
                    results.extend(coada_lista::results_of(&text));
                    ran += 1;
                }
                Err(why) => {
                    refused += 1;
                    // The test builds' `test-placa-sim` reads like `test-placa` for the hint.
                    let hint = super::ciclu::board_refusal_hint(&cmd.replacen("test-placa-sim", "test-placa", 1));
                    say(&format!("auto: [{}/{}] REFUZAT: {} ({})\n", i + 1, total, cmd, why));
                    if let Some(h) = &hint {
                        say(&format!("auto: [{}/{}] de ce: {}\n", i + 1, total, h));
                        out.add(&format!("REFUZAT, de ce: {}\n", h));
                    }
                    out.add(&format!("REFUZAT: {} (nimic nu s-a scris in placa)\n", why));
                    // P6-236 (centre note 26 Nov 17:50): the refusal reaches the hub too, not only this stick report.
                    board_refused_note(i + 1, total, cmd, hint.as_deref(), &why, &mut refused_notes);
                }
            }
            continue;
        }
        // P6-109 (C-159 step 1): `live <minute>` = the live channel through the hub, until `gata` or <minute> without
        // commands; then the list goes on (and the machine restarts at its end, as always).
        if cmd.split_whitespace().next() == Some("live") {
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, cmd));
            out.add(&format!("in lucru: {} (de la {})\n", cmd, now_text()));
            out.add(&super::live::auto_line(cmd));
            ran += 1;
            continue;
        }
        // P6-140 (C-158 point 8): `lucrare <nume>` = a long job (shell/lucrare.rs); the safety clock follows its steps.
        if cmd.split_whitespace().next() == Some("lucrare") {
            say(&format!("auto: [{}/{}] {}\n", i + 1, total, cmd));
            out.add(&format!("in lucru: {} (de la {})\n", cmd, now_text()));
            let text = super::lucrare::auto_line(cmd);
            say(&text);
            out.add(&text);
            ran += 1;
            continue;
        }
        if let Err(why) = allowed(cmd) {
            refused += 1;
            say(&format!("auto: [{}/{}] REFUZAT: {} ({})\n", i + 1, total, cmd, why));
            out.add(&format!("REFUZAT: {} (modul automat doar citeste; nimic nu s-a rulat)\n", why));
            // P6-718 (RO77-1): a package copy refused here did not run, so the package on the disk is not the list's either.
            // P6-757 (RO89-1): the same words behind `timp` (refused above) count as the row itself: a check of the package
            // that did not run is no verdict, and a copy aside that did not run is a NU.
            let words: Vec<&str> = cmd.split_whitespace().collect();
            let row = if words.first() == Some(&"timp") { &words[1..] } else { &words[..] };
            if matches!(row, ["antrenare", "copiaza-pachet", ..] | ["antrenare", "verifica-pachet", ..]) {
                super::antrenare_verifica_pachet::LIST_REFUSED.store(true, Ordering::SeqCst);
                let line = if row[1] == "copiaza-pachet" {
                    "auto: copia pachetului NU s-a incheiat (RO77-1): randurile listei care citesc pachetul nu ruleaza, `antrenare punct-nou` nu scrie acordul\n"
                } else {
                    "auto: verificarea pachetului NU a rulat (RO89-1): randurile listei care citesc pachetul nu ruleaza, `antrenare punct-nou` nu scrie acordul\n"
                };
                say(line);
                out.add(line);
            }
            if matches!(row, ["antrenare", "punct-deoparte", ..]) {
                super::antrenare_model513::ASIDE_REFUSED.store(true, Ordering::SeqCst);
                let line = "auto: copia punctului deoparte NU s-a facut (RO89-1): `antrenare punct-nou` nu scrie acordul, randurile pachetului nu scriu peste punct\n";
                say(line);
                out.add(line);
            }
            continue;
        }
        // P6-754 (RO88-1, e25-revizie-os T88): the recipe that `antrenare verifica-pachet` is asked for must be the one the
        // list's night rows read; else the check says BUN, `punct-nou` writes the agreement and the night row is refused only
        // at its start (a lost night). Refused here, before the agreement, with the reason.
        if cmd.split_whitespace().take(2).eq(["antrenare", "verifica-pachet"]) {
            if let Some(why) = recipe_mismatch(cmd, &plan.commands) {
                refused += 1;
                super::antrenare_verifica_pachet::LIST_REFUSED.store(true, Ordering::SeqCst);
                say(&format!("auto: [{}/{}] {}\n", i + 1, total, why));
                out.add(&format!("{}\n", why));
                results.push(format!("antrenare verifica-pachet: NU TRECE: {}", why));
                let line = "auto: pachetul noptii NU e bun pentru randurile listei (RO88-1): randurile care il citesc nu ruleaza, `antrenare punct-nou` nu scrie acordul\n";
                say(line);
                out.add(line);
                continue;
            }
        }
        say(&format!("auto: [{}/{}] {}\n", i + 1, total, cmd));
        out.add(&format!("in lucru: {} (de la {})\n", cmd, now_text()));
        // P6-549: `ultimul-513` = the model of the last finished #513 run (its step is known only now).
        let full = match coada_lista::with_last_model(cmd) {
            Ok(full) => full,
            Err(why) => {
                refused += 1;
                say(&format!("auto: [{}/{}] REFUZAT: {} ({})\n", i + 1, total, cmd, why));
                out.add(&format!("REFUZAT: {} (nimic nu s-a rulat)\n", why));
                continue;
            }
        };
        if full != *cmd {
            out.add(&format!("{} = {}\n", coada_lista::LAST_MODEL, full));
        }
        let t0 = crate::time::uptime_ms().unwrap_or(0);
        super::emit_capture_begin();
        super::program_capture_begin();
        super::dispatch(&full);
        let mut text = super::emit_capture_end();
        text.push_str(&super::program_capture_end());
        let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
        crate::print!("{}", text);
        crate::serial_print!("{}", text);
        out.add(&text);
        results.extend(coada_lista::results_of(&text));
        // P6-703 (RO72-1): a package check that did not end in BUN is a failed list and holds back the package's rows.
        if full.split_whitespace().take(2).eq(["antrenare", "verifica-pachet"]) && !text.contains(super::antrenare_verifica_pachet::GOOD) {
            super::antrenare_verifica_pachet::LIST_REFUSED.store(true, Ordering::SeqCst);
            let last = text.lines().rev().find(|l| l.contains("REFUZAT")).unwrap_or("fara verdict").trim();
            results.push(format!("antrenare verifica-pachet: NU TRECE: {}", last.chars().take(160).collect::<String>()));
            let line = "auto: pachetul noptii NU e bun (RO72-1): randurile listei care il citesc nu ruleaza, `antrenare punct-nou` nu scrie acordul\n";
            say(line);
            out.add(line);
        }
        // RO77-1 (hub e25-revizie-os T77): a package copy of the list that did not end whole (`GATA: ... PACHET BUN` or
        // `DEJA PE DISC`) holds back the package's rows too. The list may check the package on the stick by name, while the
        // board rows read /disk/antrenare/pachet; if the copy failed and the old package kept its SHA256SUMS (its removal
        // failed too), the rows would run on the old package and `punct-nou` would write the agreement for it.
        if full.split_whitespace().take(2).eq(["antrenare", "copiaza-pachet"])
            && !(text.contains(super::antrenare_copiaza_pachet::DONE) || text.contains(super::antrenare_copiaza_pachet::THERE))
        {
            super::antrenare_verifica_pachet::LIST_REFUSED.store(true, Ordering::SeqCst);
            results.push(String::from("antrenare copiaza-pachet: NU TRECE: copia pachetului nu s-a incheiat (RO77-1)"));
            let line = "auto: copia pachetului NU s-a incheiat (RO77-1): randurile listei care citesc pachetul nu ruleaza, `antrenare punct-nou` nu scrie acordul\n";
            say(line);
            out.add(line);
        }
        out.add(&format!("-- gata in {} ms\n", ms));
        ran += 1;
    }
    LIST_LOOP.store(false, Ordering::Release);
    // P6-772 (RO97-1), test builds only: the time after the last row made long (as `agent veghe`'s last turn can be), so
    // the harness relay can ask for a restart while the list is still open (`auto-punte-deschisa`).
    #[cfg(feature = "test-auto-punte-deschisa")]
    {
        say("auto: test: lista inca deschisa dupa ultimul rand (30 s)\n");
        crate::sched::sleep_ms(30_000);
    }
    super::urgenta::stop_limits();
    out.add(&heap_line("la sfarsitul listei"));
    watch_stop(&mut out);
    // P6-236: refused board lines written for the hub are sent once more at the end (a board test after them already
    // sent them; the ledger of `gh-trimite` keeps a report from going twice).
    if refused_notes > 0 && cfg!(not(feature = "test-auto")) {
        super::emit_capture_begin();
        raport::send_to_hub();
        let sent = super::emit_capture_end();
        say(&sent);
        out.add(&format!("\nrandurile `test-placa` refuzate ({}) trimise in hub:\n{}", refused_notes, sent));
    }
    let secs = crate::time::uptime_ms().unwrap_or(0).saturating_sub(start) / 1000;
    let summary = format!("REZULTAT: {} rulate, {} refuzate, {} s; teste pe placa pornite: {}", ran, refused, secs, super::ciclu::board_runs());
    out.add(&format!("\n== {} ==\n", summary));
    out.add(&raport::build("bucla automata (dupa lista)"));
    say(&format!("auto: {}; raport: {}\n", summary, report));
    out.add(&format!("\n{}\n", summary));
    let (what, note) = coada_lista::verdict(&summary, refused, &results);
    coada_lista::ended(&list_sha, what, &note, &report);
    if plan.stay_on {
        stay_on(&mut out, &list, &marker, &stamp, plan.stay_ms > 0);
        return;
    }
    if plan.stay_ms > 0 {
        stay(&mut out, &list, &marker, &stamp, plan.stay_ms, &plan.stay_text);
        return;
    }
    finish(&list, &marker, &stamp);
}

/// P6-459 (C-198 3.2): `ramai` = after the list the OS stays on without the restart: the list closed, the safety clock
/// off, the boot goes on to the desktop (and the hub's queue, when its switch is on). With `telecomanda <minute>` too,
/// the remote screen is started and stays (no time limit).
fn stay_on(out: &mut Report, list: &str, marker: &str, stamp: &str, remote: bool) {
    if remote {
        wait_for_address(out);
        let line = match crate::net::telecomanda::start(crate::net::telecomanda::PORT_DEFAULT) {
            Ok(started) => format!("auto: dupa lista: {}\n", started),
            Err(why) => format!("auto: dupa lista: telecomanda NU a pornit ({})\n", why),
        };
        say(&line);
        out.add(&line);
    }
    DEADLINE_MS.store(0, Ordering::Relaxed);
    close_list(list, marker, stamp);
    let line = "auto: dupa lista: OS-ul ramane pornit (ramai), fara repornire\n";
    say(line);
    out.add(line);
    crate::info!("auto: lista terminata, OS-ul ramane pornit (ramai)");
}

/// P6-404 (C-189 step 5): the list asked the OS to stay on after it (`telecomanda <minute>`): the remote screen is
/// started, the list closed, the safety clock armed for that time (then the usual restart), and the boot goes on to the
/// desktop. Without the service (no key, no screen, the port) the usual restart, with the reason in the report.
fn stay(out: &mut Report, list: &str, marker: &str, stamp: &str, ms: u64, text: &str) {
    wait_for_address(out);
    match crate::net::telecomanda::start(crate::net::telecomanda::PORT_DEFAULT) {
        Ok(started) => {
            let line = format!("auto: dupa lista: {}; OS-ul ramane pornit {}, apoi reporneste\n", started, text);
            say(&line);
            out.add(&line);
            close_list(list, marker, stamp);
            STAY.store(true, Ordering::Relaxed);
            arm(ms);
        }
        Err(why) => {
            let line = format!("auto: dupa lista: telecomanda NU a pornit ({}); repornesc ca de obicei\n", why);
            say(&line);
            out.add(&line);
            finish(list, marker, stamp);
        }
    }
}

/// P6-495 (laborator-tuf, 16 Dec): a short list ends before DHCP gave an address, and the remote screen would be refused
/// ("retea fara adresa") and the computer restarted. So it waits for the address, at most ADDRESS_MS; without a network
/// card, or with an address already, not at all.
fn wait_for_address(out: &mut Report) {
    const ADDRESS_MS: u64 = 30_000;
    if crate::net::ready() || crate::net::config().is_none() {
        return;
    }
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    let ready = crate::net::wait_ready(ADDRESS_MS);
    let s = (crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0)) / 1000;
    let line = if ready {
        format!("auto: dupa lista: reteaua a primit adresa dupa {} s de asteptare\n", s)
    } else {
        format!("auto: dupa lista: reteaua nu are adresa nici dupa {} s\n", s)
    };
    say(&line);
    out.add(&line);
}

/// P6-404: true while the OS stays on after a list (`telecomanda <minute>`) — the time left (ms) until the restart.
pub fn stay_left_ms() -> Option<u64> {
    if !STAY.load(Ordering::Relaxed) {
        return None;
    }
    let d = DEADLINE_MS.load(Ordering::Relaxed);
    (d != 0).then(|| d.saturating_sub(crate::time::uptime_ms().unwrap_or(0)))
}

static STAY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The parsed list: commands, and the safety clock.
struct Plan {
    commands: Vec<String>,
    limit: u64,
    unit: &'static str,
    limit_ms: u64,
    warnings: Vec<String>,
    /// P6-404 (C-189 step 5): `telecomanda <minute>` = after the list the OS stays on this long (ms) with the remote
    /// screen started, then restarts; `stay_text` says it for the report ("30 min").
    stay_ms: u64,
    stay_text: String,
    /// P6-459 (C-198 3.2): `ramai` = after the list the OS stays on, no restart.
    stay_on: bool,
    /// P6-459: `reia N` = after a cut, the #513 training row goes on from its checkpoint, at most N times.
    resumes: usize,
    /// P6-464 (C-200): `ore-max N` = the list's limit in hours (ms here; 0 = none), required with a long run.
    ore_max_ms: u64,
}

fn parse(text: &str) -> Plan {
    let mut p = Plan { commands: Vec::new(), limit: DEFAULT_MINUTES, unit: "min", limit_ms: DEFAULT_MINUTES * 60_000, warnings: Vec::new(), stay_ms: 0, stay_text: String::new(), stay_on: false, resumes: 0, ore_max_ms: 0 };
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["ceas", n] => match n.parse::<u64>() {
                Ok(m) if (1..=MAX_MINUTES).contains(&m) => {
                    p.limit = m;
                    p.unit = "min";
                    p.limit_ms = m * 60_000;
                }
                _ => p.warnings.push(format!("`{}`: minute intre 1 si {}; raman {} min", line, MAX_MINUTES, p.limit)),
            },
            // P6-404 (C-189 step 5): a setting of the list, not a command.
            ["telecomanda", n] if n.parse::<u64>().is_ok() => match n.parse::<u64>() {
                Ok(m) if (1..=MAX_MINUTES).contains(&m) => {
                    p.stay_ms = m * 60_000;
                    p.stay_text = format!("{} min", m);
                }
                _ => p.warnings.push(format!("`{}`: minute intre 1 si {}; OS-ul nu ramane pornit dupa lista", line, MAX_MINUTES)),
            },
            // P6-459 (C-198 3.2): settings of the list, not commands.
            ["ramai"] => p.stay_on = true,
            ["reia", n] if n.parse::<usize>().is_ok() => match n.parse::<usize>() {
                Ok(k) if (1..=super::reluare::MAX_RESUMES).contains(&k) => p.resumes = k,
                _ => p.warnings.push(format!("`{}`: intre 1 si {} reluari; fara reluare", line, super::reluare::MAX_RESUMES)),
            },
            // P6-464 (C-200): the list's limit, in hours (1-168).
            ["ore-max", n] => match n.parse::<u64>() {
                Ok(h) if (1..=super::urgenta::ORE_MAX_MAX).contains(&h) => p.ore_max_ms = h * 3_600_000,
                _ => p.warnings.push(format!("`{}`: ore intre 1 si {}; fara ore-max (o rulare lunga va fi refuzata)", line, super::urgenta::ORE_MAX_MAX)),
            },
            #[cfg(feature = "test-auto")]
            ["ore-max-test-secunde", n] if n.parse::<u64>().is_ok() => p.ore_max_ms = n.parse::<u64>().unwrap_or(1).max(1) * 1000,
            #[cfg(feature = "test-auto")]
            ["telecomanda-test-secunde", n] if n.parse::<u64>().is_ok() => {
                let s = n.parse::<u64>().unwrap_or(5).max(1);
                p.stay_ms = s * 1000;
                p.stay_text = format!("{} s", s);
            }
            // P6-495, test builds: the network has no address from here until `n` seconds later (a slow DHCP).
            #[cfg(feature = "test-auto")]
            ["fara-adresa-test-secunde", n] if n.parse::<u64>().is_ok() => crate::net::test_hide_address(n.parse().unwrap_or(1)),
            // Test builds: seconds, so the scenario with a stuck command ends quickly.
            #[cfg(feature = "test-auto")]
            ["ceas-test-secunde", n] if n.parse::<u64>().is_ok() => {
                p.limit = n.parse().unwrap_or(5);
                p.unit = "s";
                p.limit_ms = p.limit * 1000;
            }
            _ if p.commands.len() >= MAX_COMMANDS => {
                p.warnings.push(format!("peste {} comenzi; `{}` nu se ruleaza", MAX_COMMANDS, line));
            }
            _ => p.commands.push(String::from(line)),
        }
    }
    p
}

/// P6-560 (C-202): what the list would say about `row` of `list` before starting it. Nothing runs; the keys of the board's tests
/// are asked for only when the list runs.
pub fn check_row(row: &str, list: &str) -> Result<(), String> {
    let p = parse(row);
    if let Some(w) = p.warnings.into_iter().next() {
        return Err(w);
    }
    let Some(cmd) = p.commands.first() else { return Ok(()) }; // a setting of the list
    if let Some(board) = super::ciclu::board_command(cmd) {
        // Without the hint the reason is the whole form of the row, several thousand characters.
        board.map_err(|why| super::ciclu::board_refusal_hint(cmd).unwrap_or_else(|| why.chars().take(300).collect()))?;
        if super::urgenta::long_row(cmd) && parse(list).ore_max_ms == 0 {
            return Err(String::from("o rulare lunga cere `ore-max N` in lista"));
        }
        if super::coada_lista::boards_in(list) > super::ciclu::MAX_BOARD_TESTS {
            return Err(format!("lista are peste {} teste pe placa", super::ciclu::MAX_BOARD_TESTS));
        }
        return Ok(());
    }
    if let Some(word @ ("live" | "lucrare")) = cmd.split_whitespace().next() {
        return Err(format!("`{}` nu se poate verifica prin punte", word));
    }
    allowed(cmd).map_err(String::from)
}

/// The allow-list: commands that only read (from the card, the computer, the stick). `Err` = why not.
pub fn allowed(line: &str) -> Result<(), &'static str> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.iter().any(|w| w.contains("--scrie")) {
        return Err("scrierile in placa video se fac doar cu Adrian de fata");
    }
    match words.as_slice() {
        [] => Err("rand gol"),
        ["hw" | "lspci" | "lsusb" | "net" | "mem" | "uptime" | "caderi" | "raport" | "analiza", ..] => Ok(()),
        // P6-TUF-43: one harmless app started, pictured and closed (the panel's tab "Aplicatii").
        ["arata", app] if super::arata::APPS.contains(app) => Ok(()),
        ["sanatate"] => Ok(()), // P6-TUF-47: the health report, reads only (`sanatate trimite` = only the panel's sender)
        ["help"] => Ok(()), // P6-TUF-02 (centre 09:16): the list of commands, reads only
        // P6-TUF-01 (C-179): the state sent to the live panel on TUF, on its own thread (reads only; the list goes on).
        ["panou", s] if s.parse::<u64>().is_ok() => Ok(()),
        ["panou", "opreste" | "stare"] => Ok(()),
        // P6-TUF-69 (coada #68): starts and closes the tools, reads the hardware; writes only with `--capturi` (stick).
        ["test-unelte"] | ["test-unelte", "--capturi"] => Ok(()),
        ["test-unelte", ..] => Err("test-unelte primeste doar `--capturi`"),
        // P6-TUF-80 (coada #79): the computer's check-up; reads only, the report on the stick.
        ["test-pc"] | ["test-pc", "--fara-hub"] => Ok(()),
        ["test-pc", ..] => Err("test-pc primeste doar `--fara-hub`"),
        ["telefon"] => Ok(()), // P6-144 (C-158 point 9): the state + the screen sent to the hub (reads only)
        // P6-202/203 (C-166): the on-board agent: API questions with read-only tools, under the daily cap of agent.setari.
        // P6-204: `agent veghe` never ends by itself: in the list only with a number of tours (>= 1), so the list goes on.
        ["agent", "veghe", _, t] if t.parse::<u64>().is_ok_and(|t| t >= 1) => Ok(()),
        ["agent", "veghe", ..] => Err("agent veghe in lista doar cu un numar de ture: `agent veghe <minute> <ture>` (ture >= 1)"),
        ["agent", _, ..] => Ok(()),
        ["log" | "ls" | "cat" | "compara", ..] => Ok(()),
        // P6-740 (C-221 (B)): the size of the stick's reads / writes and their timing; nothing on the board.
        ["usb", "citire" | "scriere", "mare" | "mica"] | ["usb", "timp"] => Ok(()),
        ["usb", ..] => Err("usb in lista doar `usb citire mare|mica`, `usb scriere mare|mica` sau `usb timp`"),
        ["timp", "timp" | "exit", ..] => Err("timp masoara o singura comanda obisnuita"),
        // RO89-1 (hub e25-revizie-os, trecerea 89): the list's guards (RO72-1, RO73-3, RO77-1, RO55-1, RO88-1) look at the row's
        // first two words; behind `timp` they would not see these rows, so `timp` is not put in front of them.
        ["timp", "antrenare", "verifica-pachet" | "punct-nou" | "punct-deoparte" | "copiaza-pachet", ..] => {
            Err("timp nu se pune in fata randurilor care pazesc pachetul si acordul (RO89-1); scrie randul fara timp")
        }
        ["timp", rest @ ..] if !rest.is_empty() => allowed(&rest.join(" ")),
        ["cpu", ..] => Ok(()),
        ["wifi"] | ["wifi", "identifica"] => Ok(()), // P6-88: read only
        ["gpu"] => Ok(()),
        // P6-85 (C-116): the minimal wake-up writes the PCI Command register: only with Adrian there.
        ["gpu", "tur", rest @ ..] if rest.contains(&"--trezire") => {
            Err("gpu tur --trezire scrie in configuratia PCI a placii: doar cu Adrian de fata")
        }
        ["gpu", sub, ..] => match *sub {
            "identifica" | "gfw" | "vbios" | "fwsec" | "firmware" | "pregatire-i6" | "tur" | "plan" | "variante" | "stare" => Ok(()),
            "lant" => Err("gpu lant scrie in placa video: doar cu Adrian de fata"),
            "i6" => Err("gpu i6 scrie in placa video: doar cu Adrian de fata"),
            "recupereaza" => Err("gpu recupereaza scrie in placa video: doar cu Adrian de fata"),
            _ => Err("comanda gpu nu e pe lista alba"),
        },
        ["run", "kronos", rest @ ..] if rest.iter().any(|a| matches!(*a, "--gpu" | "--gpu-sim")) => {
            Err("kronos --gpu scrie in placa video: doar cu Adrian de fata")
        }
        ["run", "kronos", rest @ ..] if rest.contains(&"--conversatie") => Err("kronos --conversatie asteapta tastatura: doar cu Adrian de fata"),
        ["run", "kronos" | "kronos-calcul", ..] => Ok(()),
        ["run", ..] => Err("programul nu e pe lista alba (doar kronos, kronos-calcul)"),
        ["reboot", ..] => Err("repornirea o face bucla, la final"),
        // P6-400 (C-188): the signed disk line; its own gate (signature, number, hub/permite-disc) is in agentplaca.rs.
        ["agent-disc", ..] => Ok(()),
        // P6-552 (C-203; Adrian 18 Dec 22:39): without `scrie` it only shows; with it, its gate is the stick file
        // `hub/permite-disc`, used up by one installation.
        // P6-565 (Adrian, 21 Dec 08:10): `firmware` writes only the board's four pinned files, under `firmware/` of the disk.
        ["instaleaza-os"] | ["instaleaza-os", "scrie" | "firmware" | "kronos"] => Ok(()),
        // C-195 point 3: the watchdog's state (reads only) and its probe; the probe's own gate is Adrian's key
        // `hub/permite-paznic` on the stick (tco::probe), the list is put there by the centre only with his "da".
        // P6-433: the day probe of the watchdog on its own core; its gate is Adrian's key `hub/permite-paznic-nucleu`.
        ["paznic"] | ["paznic", "proba"] | ["paznic", "proba-nucleu"] => Ok(()),
        // P6-423 (C191-7, Adrian 9 Dec 19:04: the longer runs read Kronos's data from the own disk CYBERDATE): copies
        // the data from the stick; writes only under /disk/antrenare/date, only with /disk marked cyber.rw.
        ["antrenare", "copiaza-date"] => Ok(()),
        // P6-445 (Adrian 13 Dec 08:15, "da" for the S181 package on CYBERDATE): writes only under /disk/antrenare/pachet.
        ["antrenare", "copiaza-pachet"] => Ok(()),
        // P6-554 (C-203 point 5): the package by its name, from /usb/antrenare/pachete/<nume>; the same only destination.
        ["antrenare", "copiaza-pachet", name] if super::antrenare_copiaza_pachet::is_name(name) => Ok(()),
        ["antrenare", "model-513"] => Ok(()),
        ["antrenare", "punct-513"] => Ok(()),
        // P6-537 (C-201, the centre 18 Dec 07:58): writes only under /usb/kgr-din-os, never over another file.
        ["antrenare", "model-pe-stick", rest @ ..] if super::antrenare_pe_stick::steps(rest).is_some() => Ok(()),
        // P6-737: only the model of the last finished run.
        ["antrenare", "model-pe-stick", rest @ ..] if super::antrenare_pe_stick::is_last(rest) => Ok(()),
        ["antrenare", "model-pe-stick", ..] => Err("in lista doar `antrenare model-pe-stick`, cu pasii modelelor (`antrenare model-pe-stick 32990 66480`) sau `antrenare model-pe-stick ultimul`"),
        // P6-471 (C-201 p.1 a): writes only `acord-punct-nou.txt` next to the #513 checkpoint (the next run of another row
        // may then write over it); nothing is deleted.
        // P6-627: the copy of the last #513 checkpoint aside (only reads it; never overwrites or removes).
        ["antrenare", "punct-deoparte"] => Ok(()),
        // P6-703 (C-216 note 30 Dec 17:35 (3), RO72-1): is the night's package good (shape, sums, start)? Reads only, on the
        // processor; a verdict other than BUN keeps the package's rows of the same list from running (see `run`).
        ["antrenare", "verifica-pachet", ..] => Ok(()),
        ["antrenare", "punct-nou"] => Ok(()),
        // P6-623 (R31-1): the step of an unfinished checkpoint whose loss the list agrees to.
        ["antrenare", "punct-nou", pas] if pas.parse::<usize>().is_ok() => Ok(()),
        ["antrenare", "punct-nou", ..] => Err("in lista doar `antrenare punct-nou` sau cu pasul punctului: `antrenare punct-nou 88000`"),
        // P6-459 (C-198 3.2): deletes only with Adrian's key `hub/permite-rotire`, else it only shows.
        ["antrenare", "roteste"] => Ok(()),
        ["antrenare", "roteste", "--pastreaza", k] if k.parse::<usize>().is_ok() => Ok(()),
        ["antrenare", "roteste", ..] => Err("in lista doar `antrenare roteste` sau `antrenare roteste --pastreaza K`"),
        ["antrenare", "model-513", ..] => Err("in lista doar `antrenare model-513` (ultimul punct de control #513)"),
        ["antrenare", "copiaza-date", ..] => Err("in lista doar `antrenare copiaza-date` (de pe stick, /usb/antrenare/date)"),
        ["antrenare", "copiaza-pachet", ..] => Err("in lista doar `antrenare copiaza-pachet` (de pe stick, /usb/antrenare/pachet) sau cu numele pachetului din /usb/antrenare/pachete"),
        ["paznic", ..] => Err("paznic in lista doar `paznic`, `paznic proba` sau `paznic proba-nucleu`"),
        ["test-placa", ..] => Err("test-placa scrie in placa video: doar cu cheile lui Adrian (verificate cand vine comanda)"),
        #[cfg(feature = "test-auto")]
        ["test-blocheaza" | "test-jurnal" | "test-asteapta" | "test-panica" | "test-exceptie", ..] => Ok(()),
        _ => Err("comanda nu e pe lista alba"),
    }
}

/// P6-96: `test-placa` from the list. `Err` = refused (form or keys; nothing touched). `Ok` = what ran, for the list's report;
/// the same text is also a report in the hub folder of the stick, sent with the gpu journal (`trimite`).
pub(super) fn board_test(parsed: Result<String, &'static str>) -> Result<String, String> {
    let i9 = parsed.map_err(String::from)?;
    super::ciclu::keys()?;
    let start = board_start(&i9)?;
    let (body, result) = super::ciclu::board_test(&i9, start.nth);
    board_end(&i9, &start, "cheile: fisierul de pe stick + DECIZII.md", body, result, raport::hub_paths().0, true)
}

/// P6-236 (centre note 26 Nov 17:50, after os-462 / os-465): a refused `test-placa` line of the list gets its own small
/// report next to the board tests' copies (`ciclu-auto-<date>-refuzat.txt`), so it reaches the hub's
/// `rezultate/os-automat/` with the others: the line, why, and that nothing was written to the board.
fn board_refused_note(n: usize, total: usize, cmd: &str, hint: Option<&str>, why: &str, notes: &mut usize) {
    // The test builds write next to their pretend board tests' copies (`board_test_sim`).
    #[cfg(feature = "test-auto")]
    let reports = DIR;
    #[cfg(not(feature = "test-auto"))]
    let reports = raport::hub_paths().0;
    if fs::kind(reports).is_err() {
        let _ = fs::create(reports, Kind::Dir);
    }
    let path = free_name(&format!("{}/ciclu-auto-{}-refuzat", reports, date_stamp()));
    let mut note = Report::create(&path);
    note.add(&format!(
        "== rand REFUZAT din lista automata (P6-236): raport Cyber Universe OS ==\nnucleu: cyber-universe {} (cyber-gpu {})\nora: {}\nrandul [{}/{}]: {}\n",
        env!("CARGO_PKG_VERSION"),
        crate::drivers::gpu::CYBER_GPU_REV,
        now_text(),
        n,
        total,
        cmd
    ));
    if let Some(h) = hint {
        note.add(&format!("de ce: {}\n", h));
    }
    note.add(&format!("REFUZAT: {}\nnimic nu s-a scris in placa; restul listei a continuat.\n", why));
    say(&format!("auto: [{}/{}] refuzul scris pentru hub: {}\n", n, total, path));
    *notes += 1;
}

/// P6-139: a board test that got its slot.
struct BoardStart {
    nth: usize,
    how: &'static str,
    t0: u64,
}

/// P6-139 (C-158 point 5): after the keys, the slot of this board test in the power-on (the n-th; refused past the limit
/// or after a board that did not come back) and the safety clock pushed on.
fn board_start(i9: &str) -> Result<BoardStart, String> {
    let nth = super::ciclu::board_slot()?;
    keep_alive(BOARD_TEST_MS);
    let how = if nth == 1 { "gpu recupereaza, apoi lantul" } else { "fara gpu recupereaza: resetul din interior la inceputul lantului" };
    say(&format!("auto: test-placa nr. {} in aceasta pornire (I9 {}): cheile lui Adrian sunt puse; {}\n", nth, i9, how));
    crate::info!("auto: test-placa nr. {}: cheile sunt puse; testul pe placa porneste (I9 {}; {})", nth, i9, how);
    Ok(BoardStart { nth, how, t0: crate::time::uptime_ms().unwrap_or(0) })
}

/// P6-139: after the test: the board remembered as stuck when it is, the text for the list, the report copy in `reports`
/// (and, with `send`, the hub).
fn board_end(i9: &str, start: &BoardStart, keys: &str, body: String, result: String, reports: &str, send: bool) -> Result<String, String> {
    let (nth, how, t0) = (start.nth, start.how, start.t0);
    progress(&format!("test-placa nr. {}: testul s-a intors ({}); scriu copia raportului (P6-444)", nth, result));
    super::ciclu::board_finished(&result);
    let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
    let text = format!(
        "in lucru: test-placa --i9 {} (testul pe placa nr. {} in aceasta pornire, cel mult {}; {}; de la {}; {})\n{}\nREZULTAT TEST PLACA: {}\n-- gata in {} ms\n",
        i9,
        nth,
        super::ciclu::MAX_BOARD_TESTS,
        how,
        now_text(),
        keys,
        body,
        result,
        ms
    );
    say(&format!("auto: test-placa nr. {}: {}\n", nth, result));
    if fs::kind(reports).is_err() {
        let _ = fs::create(reports, Kind::Dir);
    }
    let path = free_name(&format!("{}/ciclu-auto-{}", reports, date_stamp()));
    let mut copy = Report::create(&path);
    copy.add(&format!(
        "== test pe placa din lista automata (P6-96, C-143): raport Cyber Universe OS ==\nnucleu: cyber-universe {} (cyber-gpu {})\nora: {}\n{}",
        env!("CARGO_PKG_VERSION"),
        crate::drivers::gpu::CYBER_GPU_REV,
        now_text(),
        text
    ));
    if !send {
        super::randuri::end_signs();
        return Ok(format!("{}(raportul acestui test: {})\n", text, path));
    }
    progress(&format!("test-placa nr. {}: copia raportului scrisa ({}); trimit rapoartele in hub (P6-444)", nth, path));
    super::randuri::end_signs();
    super::emit_capture_begin();
    raport::send_to_hub();
    let sent = super::emit_capture_end();
    say(&sent);
    Ok(format!("{}{}", text, sent))
}

/// P6-139: how far one board test pushes the list's safety clock (a test takes ~4 min on the board; the longest probes
/// ~6 min more): a hung test still restarts the machine.
const BOARD_TEST_MS: u64 = 20 * 60_000;

/// P6-139, test builds only: `test-placa-sim […] [--sim-esuat]` = the same slot, clock and report path as `test-placa`,
/// with a pretend chain (no keys, no board): the first test "recovers", the next ones "reset"; `--sim-esuat` makes this
/// one fail the way that blocks the rest (a cold start needed / the reset not bringing WPR2 down).
#[cfg(feature = "test-auto")]
fn board_test_sim(line: &str) -> Option<Result<String, String>> {
    let rest = line.strip_prefix("test-placa-sim")?;
    let (rest, fail) = match rest.trim_end().strip_suffix("--sim-esuat") {
        Some(r) => (r, true),
        None => (rest, false),
    };
    // P6-413 (C191-4): `--sim-e10` = the first run stops at `i7-citit` with E10 recognized; the row is run once more.
    let (rest, e10) = match rest.trim_end().strip_suffix("--sim-e10") {
        Some(r) => (r, true),
        None => (rest, false),
    };
    // P6-510: `--sim-randuri` = a long run's rows saved on a stick that refuses every write from the last step on.
    let (rest, rows) = match rest.trim_end().strip_suffix("--sim-randuri") {
        Some(r) => (r, true),
        None => (rest, false),
    };
    // P6-512: `--sim-randuri-blocat` = the same, but the stick's write never comes back.
    let (rest, hang) = match rest.trim_end().strip_suffix("--sim-randuri-blocat") {
        Some(r) => (r, true),
        None => (rest, false),
    };
    // Z5-2 (e25-revizie-os): `--sim-raport-refuz` = one write of a report refused, then a stick that refuses them all.
    let (rest, refuse) = match rest.trim_end().strip_suffix("--sim-raport-refuz") {
        Some(r) => (r, true),
        None => (rest, false),
    };
    if refuse {
        sim_report_refused();
    }
    SIM_HANG.store(hang, Ordering::SeqCst);
    SIM_ROWS.store(rows || hang, Ordering::SeqCst);
    SIM_FAIL.store(fail, Ordering::SeqCst);
    SIM_E10.store(e10, Ordering::SeqCst);
    let parsed = super::ciclu::board_command(&format!("test-placa{}", rest))?;
    Some(parsed.map_err(String::from).and_then(|i9| {
        let start = board_start(&i9)?;
        let (body, result) = sim_chain(&i9, start.nth);
        board_end(&i9, &start, "SIMULARE: fara chei, fara placa", body, result, DIR, false)
    }))
}

#[cfg(feature = "test-auto")]
static SIM_FAIL: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(feature = "test-auto")]
static SIM_HANG: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(feature = "test-auto")]
static SIM_ROWS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(feature = "test-auto")]
static SIM_E10: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Z5-2 (e25-revizie-os), test builds: a report with one write refused keeps its rows and `REZULTAT`; with every write
/// refused it stops after `REPORT_FAILS_MAX` tries (the list goes on). The answers go to the list's report as `pe parcurs`.
#[cfg(feature = "test-auto")]
fn sim_report_refused() {
    let path = format!("{}/z52-o-scriere-refuzata.txt", DIR);
    let mut r = Report::create(&path);
    r.add("randul 1\n");
    TEST_REPORT_REFUSE.store(1, Ordering::SeqCst);
    r.add("randul 2\n");
    r.add("randul 3\n");
    r.add("REZULTAT: proba Z5-2\n");
    let text = fs::read_all(&path).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
    let whole = text == "randul 1\nrandul 2\nrandul 3\nREZULTAT: proba Z5-2\n";
    progress(&format!("Z5-2: o scriere a raportului refuzata: randurile de dupa ea si REZULTAT sunt in raport: {}", if whole { "DA" } else { "NU" }));
    let dead = format!("{}/z52-stick-mort.txt", DIR);
    let mut r = Report::create(&dead);
    TEST_REPORT_REFUSE.store(u8::MAX, Ordering::SeqCst);
    let mut tries = 0;
    for k in 1..=6 {
        if !r.ok {
            break;
        }
        tries += 1;
        r.add(&format!("randul {}\n", k));
    }
    TEST_REPORT_REFUSE.store(0, Ordering::SeqCst);
    progress(&format!("Z5-2: stick mort: raportul se opreste dupa {} incercari (cel mult {}): {}", tries, REPORT_FAILS_MAX, if tries == REPORT_FAILS_MAX as usize && !r.ok { "DA" } else { "NU" }));
}

/// The pretend test of `test-placa-sim`: says which path the n-th test takes and what the real one would answer.
#[cfg(feature = "test-auto")]
fn sim_chain(i9: &str, nth: usize) -> (String, String) {
    let fail = SIM_FAIL.swap(false, Ordering::SeqCst);
    let mut text = format!("(SIMULARE: test-placa-sim, I9 {})\n", i9);
    if SIM_ROWS.swap(false, Ordering::SeqCst) {
        if SIM_HANG.swap(false, Ordering::SeqCst) {
            progress("#513: pasii s-au oprit (SIMULARE); de aici o scriere pe stick nu se mai intoarce");
            crate::drivers::usb::storage::test_hang_writes();
            // The list's thread stays in that write; another thread must still reach the own disk (P6-512), then the
            // safety clock restarts the machine.
            DEADLINE_MS.store(crate::time::uptime_ms().unwrap_or(0) + 12_000, Ordering::Relaxed);
            crate::sched::spawn_system(|| {
                crate::sched::sleep_ms(6_000);
                progress("alt fir: discul propriu raspunde, desi stick-ul e blocat (P6-512)");
            });
        } else {
            progress("#513: pasii s-au oprit (SIMULARE); de aici stick-ul refuza orice scriere");
            crate::drivers::usb::storage::test_refuse_writes(true);
        }
        let mut rows: Vec<String> = (1..=5010).map(|k| format!("gpu0: kronos --gpu: antrenare #513 (SIMULARE): pas-lung {}: pierderea 1.{:04} norma 0.2500 (randul umplut, ca fisierul sa treaca de 1 MiB, ca la o noapte intreaga; P6-534)", k * 10, k)).collect();
        // P6-534: the processor's rows as at 1.7 (675, up to step 66 480), between the others and the closing ones.
        rows.push(String::from("gpu0: kronos --gpu: antrenare #513 (SIMULARE): procesorul in pasi (P6-396): heap-ul inainte de pasi: folosit 26 MiB din 27 MiB mapati"));
        rows.extend((1..=10).chain((1..=664).map(|k| k * 100)).chain([66_480]).map(|s| format!(
            "gpu0: kronos --gpu: antrenare #513 (SIMULARE): procesorul in pasul {} (us): pregatit aici 0, partile lui trimise aici 0, pasul urmator pregatit 21988, asteptarea partilor 67839, partile urmatoare trimise 5688, tabloul sub sarcina 59, rezultatele + jurnalul + randul 47, tabloul dupa pas 55; alocatorul a parcurs 0 noduri", s
        )));
        rows.push(String::from("gpu0: kronos --gpu: antrenare #513 (SIMULARE): rularea lunga incheiata"));
        // P6-609 (R4-2, e25-revizie-os): a long run before this one, in the same power-on, returned an error after its
        // second checkpoint (no `save`); then this run begins, as `train_513_resident` begins every long run.
        let earlier: Vec<String> = (1..=2000).map(|k| format!("gpu0: kronos --gpu: antrenare #513 (SIMULARE): rularea dinainte (oprita cu o eroare): pas-lung {}", k * 10)).collect();
        for upto in [1000, 2000] {
            if let Some(why) = super::randuri::draft(true, &earlier[..upto]) {
                progress(&format!("#513: {}", why));
            }
        }
        let earlier_path = super::randuri::draft_now().map(|(p, _)| p);
        super::randuri::new_run();
        // Z5-1 (e25-revizie-os): two checkpoints before the end put the rows so far on the own disk (appended).
        for upto in [2000, 4000] {
            if let Some(why) = super::randuri::draft(true, &rows[..upto]) {
                progress(&format!("#513: {}", why));
            }
            if let Some((path, n)) = super::randuri::draft_now() {
                let on_disk = fs::read_all(&path).map(|d| d.iter().filter(|&&b| b == b'\n').count()).unwrap_or(0);
                progress(&format!("#513: Z5-1: punctul de control dupa {} randuri: {} randuri pe disc in {} (asteptat {}): {}", upto, on_disk, path, n, if on_disk == upto && n == upto { "DA" } else { "NU" }));
            }
        }
        let draft = super::randuri::draft_now().map(|(p, _)| p);
        for saved in super::randuri::save(true, &rows) {
            progress(&format!("#513: {}", saved));
            rows.push(saved);
        }
        if let Some(d) = draft.as_ref() {
            let gone = matches!(fs::kind(d), Err(FsError::NotFound));
            progress(&format!("#513: Z5-1: fisierul intreg e pe disc, cel pe parcurs sters: {}", if gone { "DA" } else { "NU" }));
        }
        if let Some(e) = earlier_path {
            let on_disk = fs::read_all(&e).map(|d| d.iter().filter(|&&b| b == b'\n').count()).unwrap_or(0);
            let other = draft.as_deref() != Some(e.as_str());
            progress(&format!("#513: R4-2: rularea dinainte: {} (fisierul ei pe parcurs ramane pe disc, {} randuri din 2000, altul decat al rularii de acum: {}; {})", if on_disk == 2000 && other { "DA" } else { "NU" }, on_disk, if other { "da" } else { "nu" }, e));
        }
        progress(&format!("#513: rezumatul gata ({} randuri); eliberez memoria pasilor", rows.len()));
        drop(rows);
        progress("#513: memoria pasilor eliberata (SIMULARE)");
    }
    let result = if nth == 1 {
        text.push_str("-- gpu recupereaza (SIMULARE)\n");
        if fail {
            String::from("CICLU OPRIT: trebuie pornire rece (Adrian) (SIMULARE)")
        } else {
            String::from("rezultat lant: toti pasii au trecut (SIMULARE)")
        }
    } else {
        text.push_str(&format!("-- testul pe placa nr. {} in aceasta pornire: gpu recupereaza SARIT; resetul din interior (SIMULARE)\n", nth));
        let r = if fail { "rezultat lant: oprit la resetul din interior (SIMULARE); fara a doua incercare" } else { "rezultat lant: toti pasii au trecut (SIMULARE)" };
        let r = if SIM_E10.swap(false, Ordering::SeqCst) { sim_e10_row(&mut text, r) } else { String::from(r) };
        format!("testul pe placa nr. {} in aceasta pornire (cu resetul din interior): {}", nth, r)
    };
    (text, result)
}

/// P6-413 (SIMULARE): a row whose first run stops with E10 at `i7-citit`; the same decision as on the board
/// (`ciclu::e10_retry`) runs it once more, and `second` is what that run answers.
#[cfg(feature = "test-auto")]
fn sim_e10_row(text: &mut String, second: &str) -> String {
    let first = format!("rezultat lant: oprit la i7-citit (SIMULARE); {} (GSP-RM oprit singur, SIMULARE)", crate::drivers::gpu_i7::E10_MARK);
    text.push_str(&format!("{}\n", first));
    if !super::ciclu::e10_retry(&first) {
        return first;
    }
    text.push_str(&format!("-- {}\n", super::ciclu::E10_RETRY_LINE));
    let r = super::ciclu::e10_retried(&first, second);
    // Never a third run: the retried result is not an E10 stop again.
    assert!(!super::ciclu::e10_retry(&r), "E10: a treia incercare");
    r
}

/// P6-470: the marker's second line: `lista sha256 <hex>` of the list the run belongs to.
const MARKER_SHA: &str = "lista sha256 ";

/// P6-470: the list's SHA-256 written in a marker; None for a marker written before P6-470 (only the report's path).
fn marker_list_sha(marker: &str) -> Option<&str> {
    marker.lines().find_map(|l| l.trim().strip_prefix(MARKER_SHA)).map(str::trim).filter(|h| h.len() == 64)
}

/// P6-470: a marker left by a cut-off run of another list: its report gets INTRERUPT (with why the list of now still
/// runs), the marker goes; the caller then runs the list on the stick as usual.
fn other_marker(prev: &str, old_sha: &str, new_sha: &str, marker: &str) {
    say(&format!(
        "auto: marcajul ramas (raport {}) e al altei liste: rularea veche notata INTRERUPTA, lista de acum ruleaza\n",
        prev
    ));
    if prev.starts_with(DIR) && fs::kind(prev).is_ok() {
        Report::open(prev).add(&format!(
            "\n== INTRERUPT ==\nrularea nu a terminat (ceasul de siguranta, o blocare sau o repornire de mana); comanda de mai sus marcata `in lucru` nu s-a incheiat.\n\
             gasit la pornirea din {}: pe stick era deja alta lista (sha256 {} fata de {} a acestei rulari), pusa dupa ea; lista noua ruleaza (P6-470).\n",
            now_text(),
            &new_sha[..16],
            &old_sha[..16]
        ));
    }
    let _ = fs::remove(marker);
    let _ = fs::flush(DIR);
}

/// The last run was cut off (safety clock or a hang): note it, rename the list, restart. Never runs the list again.
/// P6-459: `not_resumed` = why a list that asked `reia` was not resumed; `stay_on` (`ramai`) = no restart after (returns).
fn interrupted_why(list: &str, marker: &str, report: &str, stamp: &str, not_resumed: Option<&str>, stay_on: bool) {
    say(&format!("auto: rularea trecuta a fost INTRERUPTA (raport {}); lista nu se mai ruleaza\n", report));
    let path = if report.starts_with(DIR) && fs::kind(report).is_ok() { String::from(report) } else { free_name(&format!("{}/raport-{}", DIR, stamp)) };
    let mut out = Report::open(&path);
    out.add(&format!(
        "\n== INTRERUPT ==\nrularea nu a terminat (ceasul de siguranta sau o blocare); comanda de mai sus marcata `in lucru` nu s-a incheiat.\n\
         gasit la pornirea din {}; lista redenumita, nu se reia.\n",
        now_text()
    ));
    if let Some(why) = not_resumed {
        out.add(&format!("lista cerea reluarea (`reia`), dar nu s-a reluat: {}\n", why));
    }
    // C-195 point 3: a working `paznic proba` ends exactly like this (the chipset restarts the machine).
    if crate::hw::tco::last_reset_by_watchdog() {
        say("auto: ultima repornire a venit de la ceasul de paza (TCO)\n");
        out.add("ultima repornire a venit de la ceasul de paza (TCO2_STS SECOND_TO_STS): daca comanda `in lucru` era `paznic proba`, PAZNICUL MERGE pe aceasta placa.\n");
    }
    // P6-433: `paznic proba-nucleu` wrote its steps to the stick before freezing the boot processor.
    let probe = format!("{}/paznic-nucleu-proba.txt", DIR);
    if let Ok(bytes) = fs::read_all(&probe) {
        let notes = String::from_utf8_lossy(&bytes).into_owned();
        out.add(&format!("pasii probei `paznic proba-nucleu` (scrisi inainte de ingheatare):\n{}", notes));
        if crate::hw::paznic_nucleu::probe_restarted(&notes) {
            say("auto: paznic proba-nucleu: calculatorul a repornit singur dupa ingheatarea nucleului 0\n");
            out.add(&format!(
                "PAZNICUL PE NUCLEU MERGE pe aceasta placa: nucleul 0 a fost inghetat si calculatorul a repornit singur (prin 0xCF9); pornirea de acum: {}\n",
                now_text()
            ));
        }
        let _ = fs::rename(&probe, &free_name(&format!("{}/paznic-nucleu-proba-citit-{}", DIR, stamp)));
    }
    if stay_on {
        DEADLINE_MS.store(0, Ordering::Relaxed);
        close_list(list, marker, stamp);
        say("auto: dupa intrerupere: OS-ul ramane pornit (ramai), fara repornire\n");
        out.add("dupa intrerupere: OS-ul ramane pornit (`ramai`), fara repornire\n");
        return;
    }
    finish(list, marker, stamp)
}

/// List renamed, marker removed, restart.
fn finish(list: &str, marker: &str, stamp: &str) -> ! {
    DEADLINE_MS.store(0, Ordering::Relaxed);
    close_list(list, marker, stamp);
    crate::info!("auto: lista terminata, repornesc");
    say("auto: repornesc\n");
    crate::power::reboot(None)
}

/// P6-463 (C-200): the list's rows are running now (between the first and the last row; not the `telecomanda` /
/// `ramai` time after it).
static LIST_LOOP: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-463: whether the automatic list is running its rows now.
pub fn list_in_loop() -> bool {
    LIST_LOOP.load(Ordering::Acquire)
}

/// RO97-1 (hub e25-revizie-os T97): from the list read at boot to its close (renamed, marker removed): also the time before
/// its first row (rows left on the stick, the marker) and after its last (`agent veghe`'s last turn, the report, the queue's
/// verdict). Not the `telecomanda <minute>` / `ramai` time after it: the list is closed then.
static LIST_OPEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// RO97-1: whether the automatic list read at boot is still open (see [`LIST_OPEN`]).
pub fn list_open() -> bool {
    LIST_OPEN.load(Ordering::Acquire)
}

/// P6-463 (C-200): the emergency stop closes a list that is still on the stick (a cut list must not run or resume by
/// itself at the next boot in the OS): the line in its report, the list renamed, the marker removed. Nothing when no
/// list is there.
pub fn close_for_emergency(line: &str) {
    let list = format!("{}/teste.txt", DIR);
    if fs::kind(&list).is_err() {
        return;
    }
    let marker = format!("{}/in-lucru.txt", DIR);
    let report = LIST_REPORT.lock().clone();
    if let Ok(bytes) = fs::read_all(&list) {
        coada_lista::ended(&super::antrenare::sha256_hex(&bytes), coada_lista::EMERGENCY, line, report.as_deref().unwrap_or(""));
    }
    if let Some(path) = report {
        Report::open(&path).add(&format!("\n== {} ({}) ==\n", line, now_text()));
    }
    DEADLINE_MS.store(0, Ordering::Relaxed);
    close_list(&list, &marker, &date_stamp());
}

/// List renamed (never runs twice), marker removed, everything on the stick.
fn close_list(list: &str, marker: &str, stamp: &str) {
    let done = free_name(&format!("{}/teste-facut-{}", DIR, stamp));
    match fs::rename(list, &done) {
        Ok(()) => say(&format!("auto: lista redenumita: {}\n", done)),
        Err(e) => {
            // Without the rename the list would run at every boot from the stick: remove it instead.
            say(&format!("auto: redenumirea a esuat ({}); sterg lista\n", e.message()));
            let _ = fs::remove(list);
        }
    }
    let _ = fs::remove(marker);
    let _ = fs::flush(DIR);
    crate::info!("auto: {}", fs::flush_all());
    LIST_OPEN.store(false, Ordering::Release);
}

/// P6-109 (C-159): a live session in the list pushes the safety clock to at least `ms` from now while it works
/// (nothing when the clock is not armed).
pub(super) fn keep_alive(ms: u64) {
    let now = crate::time::uptime_ms().unwrap_or(0);
    let d = DEADLINE_MS.load(Ordering::Relaxed);
    if d != 0 && d < now + ms {
        DEADLINE_MS.store(now + ms, Ordering::Relaxed);
    }
}

/// P6-425 (C191-7 step 2: a #513 run of ~30 min, longer than [`BOARD_TEST_MS`]): a long job that is still making progress
/// (a step done, a stretch of batches read) pushes the list's safety clock to at least `ms` from now; a job that hangs
/// stops pushing, so the machine still restarts `ms` after the last progress. Nothing when the clock is not armed.
/// Returns true when the clock was armed (so the caller can count the pushes).
pub fn push_safety_clock(ms: u64) -> bool {
    // P6-439: the same progress feeds the watchdog (TCO or the one on its own core) through its "alive" rule.
    crate::log::mark_alive();
    let armed = DEADLINE_MS.load(Ordering::Relaxed) != 0;
    keep_alive(ms);
    armed
}

/// Starts the safety clock thread (once; later calls only set the deadline).
fn arm(ms: u64) {
    let now = crate::time::uptime_ms().unwrap_or(0);
    DEADLINE_MS.store(now + ms, Ordering::Relaxed);
    if !WATCHDOG_STARTED.swap(true, Ordering::SeqCst) {
        crate::sched::spawn_system(watchdog);
    }
}

static WATCHDOG_STARTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-140: a long job taken up at boot (no list around it): the safety clock armed, or pushed to `ms` from now.
pub(super) fn arm_or_push(ms: u64) {
    if DEADLINE_MS.load(Ordering::Relaxed) == 0 {
        arm(ms);
    } else {
        keep_alive(ms);
    }
}

/// P6-140: the jobs taken up at boot are done: the safety clock off again (the list, if any, arms its own).
pub(super) fn disarm() {
    DEADLINE_MS.store(0, Ordering::Relaxed);
}

fn watchdog() {
    loop {
        crate::sched::sleep_ms(250);
        let deadline = DEADLINE_MS.load(Ordering::Relaxed);
        if deadline != 0 && crate::time::uptime_ms().unwrap_or(0) >= deadline {
            if STAY.load(Ordering::Relaxed) {
                crate::info!("auto: telecomanda: timpul de dupa lista s-a terminat, repornesc");
                crate::serial_println!("auto: TIMPUL DE DUPA LISTA S-A TERMINAT: repornesc");
                let _ = fs::flush_all();
                crate::power::reboot(None);
            }
            crate::error!("auto: ceasul de siguranta: lista nu a terminat la timp, repornesc");
            crate::serial_println!("auto: CEASUL DE SIGURANTA: repornesc");
            crate::power::reboot(None);
        }
    }
}

/// The report file, written in place: every piece is on the stick before the next command starts.
pub(super) struct Report {
    path: String,
    offset: u64,
    ok: bool,
    /// Z5-2 (e25-revizie-os): the text a failed write left out; the next `add` writes it first.
    pending: Vec<u8>,
    /// Z5-2: failed writes in a row (at `REPORT_FAILS_MAX` the report stops, as a dead stick would only make every row wait).
    fails: u8,
}

/// Z5-2 (e25-revizie-os): after this many failed writes in a row the report gives up (before: after the first one).
const REPORT_FAILS_MAX: u8 = 3;

/// Z5-2, test builds: the next N writes of a report are refused (`u8::MAX` = every one from now on, a dead stick).
#[cfg(feature = "test-auto")]
static TEST_REPORT_REFUSE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

impl Report {
    pub(super) fn create(path: &str) -> Report {
        let ok = fs::create(path, Kind::File).is_ok();
        if !ok {
            say(&format!("auto: raportul {} nu s-a putut crea (stick doar citire? lipseste cyber.rw)\n", path));
        }
        Report { path: String::from(path), offset: 0, ok, pending: Vec::new(), fails: 0 }
    }

    pub(super) fn open(path: &str) -> Report {
        match fs::size(path) {
            Ok(n) => Report { path: String::from(path), offset: n, ok: true, pending: Vec::new(), fails: 0 },
            Err(_) => Report::create(path),
        }
    }

    pub(super) fn add(&mut self, text: &str) {
        if !self.ok {
            return;
        }
        let clean = raport::hide_secrets(text, &raport::secrets());
        // P6-444: always at the end of the file — `progress` may have added `pe parcurs` rows since the last `add`.
        self.offset = fs::size(&self.path).unwrap_or(self.offset).max(self.offset);
        self.pending.extend_from_slice(clean.as_bytes());
        #[cfg(feature = "test-auto")]
        let refused = TEST_REPORT_REFUSE
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| if n == 0 { None } else if n == u8::MAX { Some(n) } else { Some(n - 1) })
            .is_ok();
        #[cfg(not(feature = "test-auto"))]
        let refused = false;
        let done = if refused { Err(FsError::Io) } else { fs::write(&self.path, self.offset, &self.pending) };
        match done {
            Ok(n) => {
                self.offset += n as u64;
                self.pending.drain(..n.min(self.pending.len()));
                self.fails = 0;
            }
            Err(e) => {
                // Z5-2: the text waits for the next row; only several failures in a row stop the report.
                self.fails += 1;
                say(&format!("auto: scrierea raportului a esuat ({} din {}): {}\n", self.fails, REPORT_FAILS_MAX, e.message()));
                if self.fails >= REPORT_FAILS_MAX {
                    self.ok = false;
                }
                return;
            }
        }
        let _ = fs::flush(&self.path);
    }
}

/// `<base>.txt`, or `<base>-2.txt` … when it already exists.
pub(super) fn free_name(base: &str) -> String {
    let first = format!("{}.txt", base);
    if matches!(fs::kind(&first), Err(FsError::NotFound)) {
        return first;
    }
    for n in 2..100 {
        let name = format!("{}-{}.txt", base, n);
        if matches!(fs::kind(&name), Err(FsError::NotFound)) {
            return name;
        }
    }
    format!("{}-99.txt", base)
}

pub(super) fn date_stamp() -> String {
    crate::drivers::rtc::now()
        .map(|t| format!("{:04}{:02}{:02}-{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("00000000-0000"))
}

pub(crate) fn now_text() -> String {
    crate::drivers::rtc::now()
        .map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second))
        .unwrap_or_else(|| String::from("ceasul nu s-a citit"))
}

/// P6-754 (RO88-1): the `--reteta` of an `antrenare verifica-pachet` row (1 when not given) against the list's rows that
/// read the package: recipe 0 (no patches) cannot feed a row with `--faza-bucati`; recipe 1 (K 4) cannot feed a
/// `--ferestre-pachet` row without `--faza-bucati` (that row wants K 1). `Some(reason)` = the list does not fit.
pub(super) fn recipe_mismatch(check: &str, commands: &[String]) -> Option<String> {
    let w: Vec<&str> = check.split_whitespace().collect();
    let recipe = w.iter().position(|a| *a == "--reteta").and_then(|k| w.get(k + 1)).copied().unwrap_or("1");
    for row in commands.iter().filter(|c| super::antrenare_verifica_pachet::reads_package(c)) {
        let patches = row.split_whitespace().any(|a| a == "--faza-bucati");
        let windows = row.split_whitespace().any(|a| a == "--ferestre-pachet");
        if recipe == "0" && patches {
            return Some(String::from("antrenare verifica-pachet: REFUZAT (RO88-1): `--reteta 0` (fara bucati), dar un rand al noptii din lista are `--faza-bucati`; scoate `--faza-bucati` din rand (cu `--adunare-fara-acc`) sau `--reteta 0` din verificare; nimic rulat, acordul nu se scrie"));
        }
        if recipe == "1" && windows && !patches {
            return Some(String::from("antrenare verifica-pachet: REFUZAT (RO88-1): reteta 1 (cu bucati, implicita), dar un rand al noptii din lista are `--ferestre-pachet` fara `--faza-bucati` (cere reteta 0); pune `--reteta 0` la verificare (si pachetul de reteta 0) sau `--faza-bucati` in rand; nimic rulat, acordul nu se scrie"));
        }
    }
    None
}

/// Progress on the screen and the serial port (never into the report capture).
pub fn say(text: &str) {
    crate::print!("{}", text);
    crate::serial_print!("{}", text);
}

/// Boot-time self test of the allow-list (every `auto` test build).
#[cfg(feature = "test-auto")]
pub fn self_test() {
    for ok in ["hw", "gpu", "gpu identifica", "gpu pregatire-i6", "gpu tur", "gpu plan", "gpu stare", "run kronos --profil --n 64 Buna", "run kronos-calcul --cauta", "cpu porneste", "raport", "log gpu 40", "compara /usb/a.txt /usb/b.txt", "log --sumar", "log --avertismente 50", "timp uptime", "timp run kronos --n 16 Buna", "agent ping", "agent cheltuieli", "agent Ce memorie e libera?", "agent veghe 0 1", "panou 5", "panou opreste", "panou stare", "help", "test-unelte", "test-unelte --capturi", "paznic", "paznic proba", "paznic proba-nucleu", "antrenare copiaza-date", "antrenare copiaza-pachet", "antrenare copiaza-pachet S181_R0_t152_s1163_start", "instaleaza-os firmware", "instaleaza-os kronos", "antrenare model-513", "antrenare model-pe-stick", "antrenare model-pe-stick 32990 66480", "antrenare model-pe-stick ultimul", "antrenare model-pe-stick ultimul-513", "antrenare punct-513", "antrenare punct-nou", "antrenare punct-nou 88000", "antrenare roteste", "antrenare roteste --pastreaza 2", "instaleaza-os", "instaleaza-os scrie", "usb scriere mare", "usb scriere mica", "usb citire mare", "usb timp"] {
        assert!(allowed(ok).is_ok(), "auto: `{}` trebuia permis", ok);
    }
    for bad in ["instaleaza-os /disk", "instaleaza-os firmware /disk", "instaleaza-os kronos /usb", "antrenare copiaza-date /usb/altceva", "antrenare copiaza-pachet /usb/altceva", "antrenare copiaza-pachet ..", "antrenare copiaza-pachet a/b", "antrenare copiaza-pachet --x", "antrenare copiaza-pachet a b", "antrenare model-513 /tmp/x.ck", "antrenare model-513 --referinta", "antrenare model-pe-stick /usb/altceva", "antrenare model-pe-stick 4 --x", "antrenare model-pe-stick ultimul 4", "antrenare model-pe-stick ultima", "antrenare punct-513 /disk/x.ck", "antrenare punct-nou /disk/x.ck", "antrenare punct-nou 88000 x", "antrenare punct-nou -1", "antrenare roteste /disk", "antrenare roteste --pastreaza", "antrenare date", "test-placa", "test-placa --i9 c135", "gpu i6 --scrie", "gpu i6", "gpu lant", "gpu recupereaza", "gpu recupereaza --sim", "gpu lant --sim", "gpu pregatire-i6 --scrie", "reboot", "run fetch https://x", "http get x", "rtl", "run editor", "mod incarca x", "exit", "test-gata", "timp", "timp reboot", "timp gpu i6 --scrie", "timp timp uptime", "timp run editor", "run kronos --gpu Ana", "run kronos --n 3 --gpu-sim x", "timp run kronos --gpu", "run kronos --conversatie", "agent", "agent veghe", "agent veghe 10", "agent veghe 10 0", "gpu tur --trezire", "timp gpu tur --trezire", "gpu tur --trezire --sim", "panou", "panou porneste", "porneste vechi", "timp porneste vechi", "paznic arma", "paznic proba acum", "paznic proba-nucleu acum", "punte porneste", "punte", "usb", "usb scriere", "usb scriere enorma", "usb timp 5", "timp antrenare verifica-pachet", "timp antrenare punct-nou 117064", "timp antrenare punct-deoparte", "timp antrenare copiaza-pachet"] {
        assert!(allowed(bad).is_err(), "auto: `{}` trebuia refuzat", bad);
    }
    // P6-754 (RO88-1): the recipe of the check against the night rows.
    let night = |x: &str| alloc::vec![String::from("antrenare punct-nou"), format!("test-placa-sim --baza --start-pachet --ferestre-pachet {} --zone-comune", x)];
    assert!(recipe_mismatch("antrenare verifica-pachet --forma 16x768", &night("--faza-bucati")).is_none(), "auto: reteta 1 + --faza-bucati");
    assert!(recipe_mismatch("antrenare verifica-pachet --reteta 0", &night("--adunare-fara-acc")).is_none(), "auto: reteta 0 fara bucati");
    assert!(recipe_mismatch("antrenare verifica-pachet --reteta 0 --forma 16x768", &night("--faza-bucati")).is_some(), "auto: RO88-1 (i)");
    assert!(recipe_mismatch("antrenare verifica-pachet --reteta 1", &night("--adunare-fara-acc")).is_some(), "auto: RO88-1 (ii)");
    assert!(recipe_mismatch("antrenare verifica-pachet", &night("--adunare-fara-acc")).is_some(), "auto: RO88-1 (ii) implicit");
    assert!(recipe_mismatch("antrenare verifica-pachet --reteta 0", &[String::from("test-placa-sim --baza --start-pachet --zone-comune")]).is_none(), "auto: doar --start-pachet");
    crate::info!("test: lista alba a modului automat OK");
    super::reluare::self_test();
    let p = parse("reia 2\nramai\nuptime\nreia 9\n");
    assert!(p.resumes == 2 && p.stay_on && p.commands.len() == 1 && p.warnings.len() == 1, "auto: reia / ramai");
}
