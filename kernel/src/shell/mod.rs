//! The first shell: reads a line from the keyboard and runs a command. Everything it prints goes to
//! the screen and to the serial port (so tests and a serial terminal see it too).

use crate::drivers::keyboard::{Key, wait_key};
use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

mod analiza;
pub mod antrenare;
pub mod antrenare_mini;
#[cfg(feature = "test-gpu-sim")]
pub mod antrenare_sim;
pub mod antrenare_adunare;
pub mod antrenare_bucati;
pub mod antrenare_reteta;
pub mod antrenare_ferestre; // P6-519: the windows of the patch phase
pub mod antrenare_kronos;
pub mod antrenare_kronos_date;
pub mod antrenare_pachet;
pub mod antrenare_pachet_refa; // Echipa 25, pasul 3: the windows drawn again without Python (pachet_kronos)
pub mod antrenare_verifica_pachet; // Echipa 25: is the package good for a night? (pachet_kronos::noapte)
pub mod antrenare_aduna_pachet; // Echipa 25: a night's package from two folders (pachet_kronos::aduna)
pub mod antrenare_pe_stick;
pub mod antrenare_date_w2;
pub mod antrenare_copiaza_date;
pub mod antrenare_copiaza_pachet;
pub mod antrenare_model513;
pub mod reluare; // P6-459 (C-198 3.2): resume after a cut, stay on, rotation of the models
pub mod agentplaca;
pub mod auto;
pub mod copii; // P6-TUF-41: backups on the stick
pub mod sanatate; // P6-TUF-47: the health report at boot, for the panel
pub mod ciclu;
pub mod coada;
pub mod coada_lista; // P6-549 (C-203): a whole list (a night) as one row of the hub's queue
pub mod urgenta; // P6-463 (C-200): the emergency stop through the hub
pub mod compara;
pub mod date_bucati;
pub mod punct_control;
pub mod pierderi_ferestre; // P6-587 (C-210): the loss of every window of a long #513 run
pub mod hubcmd;
pub mod instaleaza;
pub mod live;
pub mod panou;
pub mod arata; // P6-TUF-43: an app started and pictured for the panel
pub mod sinc; // P6-TUF-35: the file sync OS <-> TUF
pub mod lucrare;
pub mod raport;
pub mod randuri; // P6-510: the rows of a long #513 run, first on the own disk
mod testtot;
pub mod unelte_hw; // P6-TUF-69: `test-unelte`, which tools start on this computer
pub mod testpc; // P6-TUF-80: `test-pc`, the check-up of the computer the stick started
#[cfg(feature = "qemu-test")]
pub use raport::self_test as raport_self_test;

const PROMPT: &str = "cyber> ";
const MAX_LINE: usize = 256;

/// Prints to the screen and to the serial port, or to the terminal window this shell runs for.
macro_rules! out {
    ($($arg:tt)*) => {{
        let text = format!($($arg)*);
        emit(&text);
    }};
}

/// While `raport` runs a command, that shell's output goes into the report instead: (shell thread, text so far).
static CAPTURE: crate::sched::Mutex<Option<(u64, String)>> = crate::sched::Mutex::new(None);

fn emit_capture_begin() {
    *CAPTURE.lock() = Some((crate::sched::current_id(), String::new()));
}

fn emit_capture_end() -> String {
    CAPTURE.lock().take().map(|(_, t)| t).unwrap_or_default()
}

/// While the automatic mode runs a command, what programs started by it print is also kept here (P6-41).
static PROGRAM_CAPTURE: crate::sched::Mutex<Option<ProgramCapture>> = crate::sched::Mutex::new(None);

/// P6-431 (C-197 note of 10 Dec 19:40, point a): the copy of a program's output for the report. Until P6-431 the copy
/// simply stopped at 1 MiB, so a long run (4 000 steps, os-654) lost its end — the `rezultat lant:` line the report's
/// verdict is read from ("lantul nu a dat un rezultat"). Now the first `CAPTURE_HEAD` bytes are kept, then always the
/// last `CAPTURE_TAIL` bytes (whole lines), with one line saying how much was left out between them.
pub(crate) struct ProgramCapture {
    head: String,
    tail: String,
    /// Bytes printed after the head that are no longer in the tail.
    dropped: usize,
}

/// P6-431: the start of a program's output kept whole in the report.
pub(crate) const CAPTURE_HEAD: usize = 768 * 1024;
/// P6-431: the end of a program's output always kept (the verdict, the summaries of a long run).
pub(crate) const CAPTURE_TAIL: usize = 256 * 1024;

impl ProgramCapture {
    pub(crate) const fn new() -> Self {
        Self { head: String::new(), tail: String::new(), dropped: 0 }
    }

    pub(crate) fn push(&mut self, text: &str) {
        if self.tail.is_empty() && self.dropped == 0 && self.head.len() + text.len() <= CAPTURE_HEAD {
            self.head.push_str(text);
            return;
        }
        self.tail.push_str(text);
        if self.tail.len() > 2 * CAPTURE_TAIL {
            // Keep the last CAPTURE_TAIL bytes, starting on a whole line (and a char boundary).
            let mut cut = self.tail.len() - CAPTURE_TAIL;
            while !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            let cut = self.tail[cut..].find('\n').map_or(cut, |i| cut + i + 1);
            self.dropped += cut;
            self.tail.drain(..cut);
        }
    }

    pub(crate) fn finish(mut self) -> String {
        if self.tail.len() > CAPTURE_TAIL {
            let mut cut = self.tail.len() - CAPTURE_TAIL;
            while !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            let cut = self.tail[cut..].find('\n').map_or(cut, |i| cut + i + 1);
            self.dropped += cut;
            self.tail.drain(..cut);
        }
        if self.dropped > 0 {
            if !self.head.ends_with('\n') {
                self.head.push('\n');
            }
            self.head.push_str(&format!(
                "[... {} octeti din mijlocul iesirii lasati afara din raport (P6-431: raportul pastreaza primii {} KiB si ultimii {} KiB, deci verdictul de la sfarsit ramane) ...]\n",
                self.dropped, CAPTURE_HEAD >> 10, CAPTURE_TAIL >> 10
            ));
        }
        self.head.push_str(&self.tail);
        self.head
    }
}

/// P6-431: the capture checked on written text: a short output whole; a long one keeps its start, its last line (the
/// verdict) and says how much it left out; the whole report stays under head + tail + one line.
pub fn capture_self_test() -> bool {
    let mut c = ProgramCapture::new();
    c.push("a\n");
    c.push("b\n");
    let short = c.finish() == "a\nb\n";
    let mut c = ProgramCapture::new();
    let row = "kronos --gpu: procesorul in pasul N: 0123456789 0123456789 0123456789 0123456789 0123456789\n";
    let mut total = 0usize;
    for k in 0..40_000 {
        let line = format!("{} {}", k, row);
        total += line.len();
        c.push(&line);
    }
    c.push("kronos: lant: gpu0: rezultat lant: toti pasii au trecut (1 scrieri)\n");
    let out = c.finish();
    let kept_start = out.starts_with("0 kronos --gpu");
    let kept_end = out.ends_with("rezultat lant: toti pasii au trecut (1 scrieri)\n");
    let said = out.lines().filter(|l| l.contains("lasati afara din raport (P6-431")).count() == 1;
    let bounded = out.len() <= CAPTURE_HEAD + CAPTURE_TAIL + 512 && out.len() < total;
    let whole_lines = out.lines().all(|l| l.ends_with("0123456789") || l.contains("rezultat lant") || l.contains("P6-431"));
    short && kept_start && kept_end && said && bounded && whole_lines
}

fn program_capture_begin() {
    *PROGRAM_CAPTURE.lock() = Some(ProgramCapture::new());
}

fn program_capture_end() -> String {
    PROGRAM_CAPTURE.lock().take().map(ProgramCapture::finish).unwrap_or_default()
}

/// P6-109: the exit code of the last program `run` started (0 before every live command; 127 = unknown command).
pub(crate) static LAST_EXIT: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(0);

/// Called by the `write` system call for console output: keeps a copy for the automatic mode's report.
pub fn program_output(text: &str) {
    if let Some(buf) = PROGRAM_CAPTURE.lock().as_mut() {
        buf.push(text);
    }
}

/// C-99: a line printed at once by a long-running command (the GPU wait), on the shell that runs it.
pub(crate) fn live_line(text: &str) {
    emit(text);
    emit("\n");
}

fn emit(text: &str) {
    {
        let mut c = CAPTURE.lock();
        if let Some((id, buf)) = c.as_mut()
            && *id == crate::sched::current_id()
        {
            buf.push_str(text);
            return;
        }
    }
    match crate::term::of_shell(crate::sched::current_id()) {
        Some(t) => crate::term::write(t, text.as_bytes()),
        None => {
            crate::print!("{}", text);
            crate::serial_print!("{}", text);
        }
    }
}

/// The next key: from the keyboard, or from the terminal window (`None` when it has closed).
fn next_key() -> Option<Key> {
    match crate::term::of_shell(crate::sched::current_id()) {
        Some(t) => crate::term::wait_key(t),
        None => Some(wait_key()),
    }
}

/// Runs the shell forever (in test builds, until the `test-gata` command).
pub fn run() {
    out!("\nScrie `help` pentru lista de comenzi.\n");
    loop {
        raport::auto_if_errors();
        out!("{}", PROMPT);
        let Some(line) = read_line() else { return }; // the terminal window closed
        // The remote console (P6-49): only the allow-listed commands, each one noted in the log.
        if !line.trim().is_empty() && crate::term::is_restricted(crate::sched::current_id()) {
            if let Err(why) = remote_allowed(&line) {
                crate::info!("remote: REFUZAT: {} ({})", line.trim(), why);
                out!("REFUZAT: {} (prin remote merg doar comenzile din lista alba; `help` le arata)\n", why);
                continue;
            }
            crate::info!("remote: comanda: {}", line.trim());
        }
        // P6-111 (C-159 step 2): a line typed through the live channel (`scrie` / `tasta`) never writes to the video card
        // and never starts another live session; board commands go only as `comanda`, through the gate and its keys.
        if !line.trim().is_empty() && crate::term::is_live(crate::sched::current_id()) {
            if let Err(why) = live::typed_line(&line) {
                crate::info!("live: rand tastat REFUZAT: {} ({})", line.trim(), why);
                out!("REFUZAT: {}\n", why);
                continue;
            }
            crate::info!("live: rand tastat: {}", line.trim());
        }
        // P6-399 step 4 (C-189): while someone controls the keyboard from afar (`telecomanda`), no line writes to the
        // video card and no live session starts from a shell; board commands go only through their signed paths.
        if !line.trim().is_empty() && crate::net::telecomanda::controlling() {
            if let Err(why) = live::typed_line(&line) {
                crate::info!("telecomanda: rand REFUZAT cat e control de la distanta: {} ({})", line.trim(), why);
                out!("REFUZAT: controlul de la distanta e pornit: {}\n", why);
                continue;
            }
        }
        // A board command keeps the remote control off while it runs (P6-458: the guard is taken in `dispatch`).
        if !dispatch(&line) {
            return;
        }
    }
}

/// The remote console's allow-list (P6-49): the automatic mode's read-only list, plus `help`, `exit`,
/// `remote stare` and `remote opreste`. Nothing that writes to the video card, no `reboot`, no other programs.
pub fn remote_allowed(line: &str) -> Result<(), &'static str> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["help"] | ["exit"] | ["remote", "stare"] | ["remote", "opreste"] => Ok(()),
        ["remote", ..] => Err("prin remote merge doar `remote stare` si `remote opreste`"),
        ["timp", "timp" | "exit", ..] => Err("timp masoara o singura comanda obisnuita"),
        ["timp", rest @ ..] if !rest.is_empty() => remote_allowed(&rest.join(" ")),
        _ => auto::allowed(line),
    }
}

/// Runs one command line. `false` = this shell must end (`exit` in a terminal window, `test-gata`).
fn dispatch(line: &str) -> bool {
    // P6-458 (PLAN-OS 2.4, Cyber-GPU's point 4: "control with today's fences"): a board command keeps the remote control
    // off while it runs, whoever sends the line — typed, the automatic list, the hub's queue, a live session (before,
    // only typed lines took the guard). Nested commands just count once more.
    let _board = live::writes_to_board(line).then(crate::net::telecomanda::board_busy);
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&cmd, args)) = words.split_first() else { return true };
    match cmd {
        "help" => help(),
        "ls" => ls(args.first().copied().unwrap_or("/")),
        "cat" => cat(args),
        "run" => run_program(args),
        "fetch" => run_program(&words), // same as `run fetch ...` (test 6 L: typed without `run`)
        "agent" => run_program(&words), // P6-202 (C-166): the on-board agent, /bin/agent
        "desktop" => run_program(&["desktop"]),
        "mod" => module(args),
        "tastatura" => layout(args),
        "ping" => ping(args),
        "host" => host(args),
        "http" => http(args),
        "mem" => mem(),
        "lspci" => lspci(),
        "antrenare" => match args {
            // P6-121 (C-161 point 3): Kronos's golden step checked in the OS (Cyber-GPU's CPU oracle; the board untouched).
            ["proba"] => antrenare::proba(None, None).iter().for_each(|r| out!("{}\n", r)),
            ["proba", dir] => antrenare::proba(Some(dir), None).iter().for_each(|r| out!("{}\n", r)),
            // P6-151 (C-161 point 5): the sgd weights after 10 steps saved as a checkpoint (safe rewrite), read back.
            ["proba", "--salveaza", path] => antrenare::proba(None, Some(path)).iter().for_each(|r| out!("{}\n", r)),
            ["proba", dir, "--salveaza", path] => antrenare::proba(Some(dir), Some(path)).iter().for_each(|r| out!("{}\n", r)),
            // P6-419 (C191-10): checkpoints in chunks for the big model; power cuts at 4 places (simulation build only).
            #[cfg(feature = "test-gpu-sim")]
            ["control", "proba-bucati", dir] => punct_control::proba_bucati(dir).0.iter().for_each(|r| out!("{}\n", r)),
            // P6-421 (C191-10): the head of a checkpoint (step, phase, last loss, size) without reading its tensors;
            // a look for `lucrare stare` and the board agent. The whole check (SHA-256) stays `antrenare control`.
            ["punct", path] => match punct_control::head(path) {
                Ok(h) => out!("antrenare punct: {}: {} (doar antetul; verificarea intreaga: antrenare control {})\n", path, h.line(), path),
                Err(e) => out!("antrenare punct: {}: {}\n", path, e),
            },
            ["control", path] => match punct_control::load(path) {
                Ok(c) => {
                    let elems: usize = c.tensors.iter().map(|(_, t)| t.len()).sum();
                    out!("antrenare control: {}: CYBKCK01, SHA-256 verificat; {} tensori, {} valori F32\n", path, c.tensors.len(), elems);
                    for (k, v) in &c.meta {
                        out!("antrenare control:   {} = {}\n", k, v);
                    }
                }
                Err(e) => out!("antrenare control: REFUZAT: {}\n", e),
            },
            // P6-150 (C-161 point 5): Kronos's training data (chunks + index.json), checked as Kronos does at start-up.
            ["date", rest @ ..] => date_bucati::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-423 (C191-7): Kronos's data copied from the stick to the own disk (CYBERDATE), checked after.
            ["copiaza-date", rest @ ..] => antrenare_copiaza_date::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-445 (C-197 note 13 Dec 08:25): Kronos's start package from the stick to /disk/antrenare/pachet, checked after.
            ["copiaza-pachet", rest @ ..] => antrenare_copiaza_pachet::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-432 a (C-197): the model of the last #513 checkpoint as KGR1 F32, for `run kronos --model … --examen …`.
            ["model-513", rest @ ..] => antrenare_model513::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-537 (C-201): the #513 models from the own disk to the stick (/usb/kgr-din-os), read back; also in the list.
            ["model-pe-stick", rest @ ..] => antrenare_pe_stick::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-444 (C-197 note 13 Dec 04:15): the last #513 checkpoint at a glance (step, SHA-256), also in the list.
            ["punct-513"] => antrenare_model513::punct_513().iter().for_each(|r| out!("{}\n", r)),
            // P6-627 (C-210 note 26 Dec 09:31): the last #513 checkpoint copied aside before a resumed night (no removal).
            ["punct-deoparte"] => antrenare_model513::punct_deoparte().iter().for_each(|r| out!("{}\n", r)),
            // P6-471 (C-201 p.1 a): the list's agreement that the next run of another row may write over the checkpoint.
            // P6-623 (R31-1): an unfinished checkpoint without its model only with its step named.
            ["punct-nou"] => antrenare_model513::punct_nou(None).iter().for_each(|r| out!("{}\n", r)),
            ["punct-nou", pas] if pas.parse::<usize>().is_ok() => antrenare_model513::punct_nou(pas.parse().ok()).iter().for_each(|r| out!("{}\n", r)),
            // P6-459 (C-198 3.2): the old #513 models next to the checkpoint; deletes only with Adrian's key.
            ["roteste", rest @ ..] => reluare::roteste(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-157 (C-161 points 3 + 5): a whole small training run on Kronos's data, on the processor, with checkpoint.
            ["mini", rest @ ..] => antrenare_mini::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-363 (C-170 U3 b): gradient accumulation in the board's list, SIMULARE only.
            ["adunare-sim", rest @ ..] => antrenare_adunare::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-376 (C-183 G2): Kronos's patch phase (K tokens per patch) in the board's list, SIMULARE only.
            ["bucati-sim", rest @ ..] => antrenare_bucati::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-378 (C-183 A0): the recipe of a Kronos start package -> the long loop's settings (CPU, read only).
            ["reteta", rest @ ..] => antrenare_reteta::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-519 (C-198 1.9): the patch phase's windows and the change to tokens, from a package (CPU, read only).
            ["ferestre-bucati", rest @ ..] => antrenare_ferestre::command(rest).iter().for_each(|r| out!("{}\n", r)),
            ["kronos-sim", rest @ ..] => antrenare_kronos::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-381 (C-183 O1 pasul 2a): checks a Kronos start package (sums, recipe, windows, start keys; CPU, read only).
            ["pachet", rest @ ..] => antrenare_pachet::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // Echipa 25 (pasul 3): the same package, its windows drawn again here from the recipe and the map, byte for byte.
            ["pachet-refa", rest @ ..] => antrenare_pachet_refa::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // Echipa 25: the package folder judged for a night (sums, index <-> windows, recipe, start), before it is used.
            ["verifica-pachet", rest @ ..] => antrenare_verifica_pachet::command(rest).iter().for_each(|r| out!("{}\n", r)),
            ["aduna-pachet", rest @ ..] => antrenare_aduna_pachet::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-383 (C-183 O1 pasul 2b): the W2 data checked against the recipe's `date` sums.
            ["date-w2", rest @ ..] => antrenare_date_w2::command(rest).iter().for_each(|r| out!("{}\n", r)),
            // P6-384 (C-183 O1 pasul 3): package + W2 data + the small Kronos run on the real windows, SIMULARE only.
            ["kronos-date", rest @ ..] => antrenare_kronos_date::command(rest).iter().for_each(|r| out!("{}\n", r)),
            _ => out!("folosire: antrenare proba [dosar] [--salveaza <cale>] (pasul de aur al lui Kronos, pe procesor; implicit {} sau {}) | antrenare control <cale> | antrenare date [dosar] [--tokenizer <cale>] [--felie <inceput> <numar>] (datele lui Kronos pe bucati) | antrenare copiaza-date [sursa] (datele lui Kronos de pe stick pe discul propriu, /disk/antrenare/date) | antrenare copiaza-pachet [nume | sursa] (pachetul de pornire Kronos de pe stick, /usb/antrenare/pachet sau /usb/antrenare/pachete/<nume>, pe /disk/antrenare/pachet) | antrenare model-513 [<punct.ck>] [--referinta] (modelul ultimului punct #513 ca KGR1 F32, pentru run kronos --examen) | antrenare model-pe-stick [<pas>... | ultimul] (modelele #513 de pe disc pe stick, in /usb/kgr-din-os) | antrenare mini [dosar] [--pasi N] [--lot B T] [--samanta s] [--lr x] [--salveaza <cale>] [--din <cale>] (o antrenare mica pe datele lui Kronos, pe procesor) | antrenare reteta <reteta.json> [--ferestre <cale>] | antrenare reteta --proba (reteta pachetului Kronos) | antrenare pachet <dosar> (verifica pachetul de pornire Kronos) | antrenare pachet-refa <dosar> <harta.json> (ferestrele pachetului trase din nou, fara Python) | antrenare verifica-pachet [nume | dosar] [--minute M] [--forma LxE] [--start SHA] [--ferestre SHA] [--pasi N] [--vocabular V] (e bun pachetul pentru o noapte?) | antrenare aduna-pachet <vechi> <nou> <iesire> [aceleasi optiuni] (pachetul noptii din dosarul vechi + fisierele noi ale lui Kronos) | antrenare ferestre-bucati <dosar> [--trecere <pas>] | antrenare ferestre-bucati --proba (ferestrele fazei pe bucati) | antrenare date-w2 <reteta.json> <radacina> (verifica datele W2 cu sumele retetei) | antrenare kronos-date <pachet> <radacina> (pachetul + datele + rularea in mic, SIMULARE)\n", antrenare::DIRS[0], antrenare::DIRS[1]),
        },
        "discuri" => {
            // P6-100 (C-148 point 5): the computer's own disks as seen at start-up (reads only).
            out!("discurile vazute de OS (doar citire, la pornire):\n");
            for row in crate::block::inventory() {
                out!("{}\n", row);
            }
        }
        // P6-365 (C-184): one new, empty partition of the own disk -> FAT32 + cyber.rw, only with the code shown on screen.
        "instaleaza-os" => instaleaza::command(args).iter().for_each(|r| out!("{}\n", r)), // P6-552 (C-203)
        "pregateste-disc" => crate::fs::pregatire::command(args).iter().for_each(|r| out!("{}\n", r)),
        "disc" => match args {
            // P6-146 (C-158 point 7): chunked data and safe rewrites on the own disk marked cyber.rw.
            ["bucati", base] => {
                let c = crate::fs::bucati::chunks(base);
                if c.is_empty() {
                    out!("disc bucati: nu exista {}.000\n", base);
                }
                for (p, n) in &c {
                    out!("  {}  {} octeti\n", p, n);
                }
                if !c.is_empty() {
                    out!("disc bucati: {} bucati, {} octeti in total\n", c.len(), c.iter().map(|(_, n)| n).sum::<u64>());
                }
            }
            ["goleste"] => out!("{}\n", crate::fs::flush_all()),
            ["proba"] => crate::fs::bucati::self_check().0.iter().for_each(|r| out!("{}\n", r)),
            _ => out!("folosire: disc bucati <cale> | disc goleste | disc proba   (proba scrie doar pe /disk cu cyber.rw)\n"),
        },
        "lsusb" => lsusb(),
        "usb" => usb(args),
        "net" => net(),
        "rtl" => rtl(args),
        "hw" => match args {
            [] => hw(),
            ["lista"] => hw_lista(false),
            ["lista", "--detalii"] => hw_lista(true),
            ["uhl"] => analiza::run(false),
            _ => out!("folosire: hw sau hw lista [--detalii] sau hw uhl (= analiza)\n"),
        },
        // P6-351 step 6: the chipset's watchdog (state; the probe only with Adrian's key, never during a test).
        "paznic" => match args {
            [] => out!(
                "{}\n{}\narmarea: {}\n{}\n",
                crate::hw::tco::line(),
                crate::hw::tco::smi_line(),
                if crate::hw::tco::armed_allowed() { "permisa (cheia e pe stick sau build de test)" } else { "doar citire (fara cheia /usb/hub/permite-paznic)" },
                crate::hw::paznic_nucleu::line() // P6-429
            ),
            ["proba"] => match crate::hw::tco::probe() {
                Ok(p) => out!("{}\n", crate::hw::tco::probe_line(&p)),
                Err(e) => out!("paznic proba: nu pornesc ({})\n", e),
            },
            // P6-433 (C-197 note 10 Dec 22:15): the day probe of the watchdog on its own core. In the list every step
            // also goes to the stick before the next one (the last step ends in a restart, the report finds them).
            ["proba-nucleu"] => {
                let file = format!("{}/paznic-nucleu-proba.txt", auto::DIR);
                let mut at = 0u64;
                if auto::unattended() && crate::fs::kind(&file).is_ok() {
                    // An old one (never read) is kept under another name, never deleted.
                    let _ = crate::fs::rename(&file, &auto::free_name(&format!("{}/paznic-nucleu-proba-vechi", auto::DIR)));
                }
                let unattended = auto::unattended() && crate::fs::create(&file, crate::fs::Kind::File).is_ok();
                let mut note = |t: &str| {
                    let row = format!("{} ({})\n", t, auto::now_text());
                    crate::info!("{}", t);
                    emit(&row);
                    if unattended {
                        if let Ok(n) = crate::fs::write(&file, at, row.as_bytes()) {
                            at += n as u64;
                        }
                    }
                };
                match crate::hw::paznic_nucleu::probe(&mut note) {
                    Ok(verdict) => note(&verdict),
                    Err(e) => out!("paznic proba-nucleu: nu pornesc ({})\n", e),
                }
            }
            _ => out!("folosire: paznic | paznic proba | paznic proba-nucleu   (probele repornesc calculatorul daca paznicul merge)\n"),
        },
        "raport" => raport::manual(),
        "test-unelte" => unelte_hw::command(args, &mut |t| emit(t)),
        "test-pc" => testpc::command(args, &mut |t| emit(t)),
        "acasa" | "musafir" => crate::acasa::command(cmd, args, &mut |t| emit(t)),
        "analiza" => match args {
            [] => analiza::run(false), // C-117 (P6-86, P6-87)
            #[cfg(feature = "test-gpu-sim")]
            ["--sim"] => analiza::run(true),
            _ => out!("folosire: analiza   (fara optiuni; inventarul ca UHL pe stick, doar citire)\n"),
        },
        "trimite" => raport::send_to_hub(),
        "ora" => ora(args),
        "test" => match args {
            ["tot"] => testtot::run(),
            _ => out!("folosire: test tot   (autotestul OS-ului pe calculatorul acesta, raport PASS/FAIL pe stick)\n"),
        },
        "hub" if args.first() == Some(&"ruleaza") => hubcmd::command(&args[1..]), // C-87 item 2 (P6-64)
        "hub" if args.first() == Some(&"asculta") => hubcmd::listen_command(&args[1..]), // C-104 (P6-73)
        "hub" if args.first() == Some(&"opreste") && args.len() == 1 => hubcmd::stop_command(),
        "hub" if args.first() == Some(&"nota") => {
            // P6-475 (C-198 4.6): a note written from the OS, a new file in the hub (`integrare/cyber-universe/note-os/`).
            let mut all = alloc::vec!["gh-trimite", "--nota"];
            all.extend_from_slice(&args[1..]);
            run_program(&all)
        }
        "hub" => {
            // C-84 item 2 (P6-61): Adrian's commands, a project's state, the decisions — read from the Cyber Hub.
            // P6-475 (C-198 4.6): also `stari`, `acum`, `note`; `decizii` = "În vigoare acum".
            let mut all = alloc::vec!["gh-ia", "--hub"];
            all.extend_from_slice(args);
            run_program(&all)
        }
        "compara" => match args {
            [a, b] => out!("{}", compara::compare_files(a, b)),
            _ => out!("folosire: compara <fisier1> <fisier2>\n"),
        },
        "gpu" => gpu(args),
        "wifi" => match args {
            // P6-88 (C-118 step W0): the Intel Wi-Fi adapter, read only.
            [] | ["identifica"] => {
                for l in crate::drivers::wifi::identify(false) {
                    out!("{}\n", l);
                }
            }
            #[cfg(feature = "qemu-test")]
            ["identifica", "--sim"] => {
                for l in crate::drivers::wifi::identify(true) {
                    out!("{}\n", l);
                }
            }
            #[cfg(feature = "qemu-test")]
            ["scaneaza", "--sim"] => {
                for l in crate::drivers::wifi::start_simulated(crate::drivers::wifi::imitata::Mode::Good, true) {
                    out!("{}\n", l);
                }
            }
            #[cfg(feature = "qemu-test")]
            ["porneste", "--sim", rest @ ..] => {
                use crate::drivers::wifi::imitata::Mode;
                let mode = match rest {
                    [] => Some(Mode::Good),
                    ["tacuta"] => Some(Mode::Silent),
                    ["negata"] => Some(Mode::NotReady),
                    ["stricata"] => Some(Mode::BadCopy),
                    _ => None,
                };
                match mode {
                    Some(m) => {
                        for l in crate::drivers::wifi::start_simulated(m, false) {
                            out!("{}\n", l);
                        }
                    }
                    None => out!("folosire: wifi porneste --sim [tacuta|negata|stricata]\n"),
                }
            }
            // P6-TUF-91 (W1, W2): on the real adapter, only after DA typed at the keyboard.
            ["porneste"] => wifi_real(false),
            ["scaneaza"] => wifi_real(true),
            _ => out!("folosire: wifi [identifica] | wifi porneste | wifi scaneaza   (placa Wi-Fi Intel; porneste / scaneaza cer DA)\n"),
        },
        "cpu" => cpu(args),
        "log" => show_log(args),
        "timp" => time_command(args),
        "uptime" => uptime(),
        "caderi" => {
            // P6-TUF-11: the programs that crashed since boot and their reports
            for l in crate::cadere::shell_lines() {
                out!("{}\n", l);
            }
        }
        "servicii" => out!("{}", crate::servicii::command(args)), // P6-TUF-40: what starts with the OS
        "arata" => out!("{}", arata::command(args)), // P6-TUF-43: start an app, take its picture, close it
        "planificate" => out!("{}", crate::planificate::command(args)), // P6-TUF-64: the scheduled tasks
        "copii" => out!("{}", copii::command(args)), // P6-TUF-41: backups
        "sanatate" => out!("{}", sanatate::command(args)), // P6-TUF-47: the health report
        "remote" => remote(args),
        "telecomanda" => telecomanda(args),
        "punte" => punte(args),
        "live" => live::command(args), // C-159 step 1 (P6-108, P6-109)
        "agent-disc" => agentplaca::disk_command(args), // C-188 (P6-400): `pregateste-disc` from afar, signed + hub/permite-disc
        "urgenta" => urgenta::command(args), // P6-463 (C-200): the emergency stop through the hub
        "agent-placa" => agentplaca::command(args), // C-166 step 6, part 2 (P6-223): signed board commands of the agent's channel
        "telefon" => out!("{}", live::phone()), // C-158 point 9 (P6-144): the state on the phone
        "sinc" => out!("{}", sinc::command(args)), // P6-TUF-35: the file sync with ~/CyberSync on TUF
        "panou" => out!("{}", panou::command(args)), // C-179 (P6-TUF-01 step 3): the state sent to the live panel on TUF
        "lucrare" => lucrare::command(args), // C-158 point 8 (P6-140): long jobs
        "reboot" => reboot(args),
        "porneste" => porneste(args),
        "exit" => match crate::term::of_shell(crate::sched::current_id()) {
            Some(t) => {
                crate::term::close(t);
                return false;
            }
            None => out!("exit: shell-ul consolei nu se inchide (merge cat calculatorul)\n"),
        },
        #[cfg(feature = "qemu-test")]
        "test-gata" => return false,
        // Test builds: put a line in the log (scenario `raport`: a token must not reach the report).
        #[cfg(feature = "qemu-test")]
        "test-jurnal" => crate::info!("test-jurnal: {}", args.join(" ")),
        // Test builds: a command that never ends (scenario `auto-ceas`: the safety clock must restart the machine).
        #[cfg(feature = "test-auto")]
        "test-blocheaza" => {
            crate::info!("test-blocheaza: ma blochez intentionat");
            loop {
                core::hint::spin_loop();
            }
        }
        // Test builds (P6-391): a panic in the middle of the list (scenario `auto-panica`: the machine must restart by itself).
        #[cfg(feature = "test-auto")]
        "test-panica" => panic!("test-panica: panica intentionata in lista automata"),
        // Test builds (P6-472, C-201 p.2 a): a kernel page fault in the middle of the list (scenario `auto-exceptie`).
        #[cfg(feature = "test-auto")]
        "test-exceptie" => {
            crate::info!("test-exceptie: citesc o adresa nemapata a nucleului");
            // SAFETY: deliberately not sound — a read of an address no page table maps, so the processor raises #PF in
            // kernel mode; this exists only in the test build, to prove the fatal-exception path restarts the machine.
            let v = unsafe { core::ptr::read_volatile(0xffff_c000_0000_0000u64 as *const u64) };
            crate::info!("test-exceptie: citit {:#x} (nu trebuia)", v);
        }
        // Test builds: waits up to <seconds> for a file (scenario `auto-agent`: the background agent's first tour).
        #[cfg(feature = "test-auto")]
        "test-asteapta" => match args {
            [path, secs] => {
                let limit = secs.parse::<u64>().unwrap_or(10) * 1000;
                let t0 = crate::time::uptime_ms().unwrap_or(0);
                let mut ms = 0;
                while crate::fs::kind(path).is_err() && ms < limit {
                    crate::sched::sleep_ms(200);
                    ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
                }
                match crate::fs::kind(path) {
                    Ok(_) => out!("test-asteapta: {} exista dupa {} ms\n", path, ms),
                    Err(_) => out!("test-asteapta: {} NU exista dupa {} ms\n", path, ms),
                }
            }
            _ => out!("folosire: test-asteapta <fisier> <secunde>\n"),
        },
        _ => {
            LAST_EXIT.store(127, core::sync::atomic::Ordering::Relaxed);
            out!("comanda necunoscuta: {} (scrie help)\n", cmd)
        }
    }
    true
}

/// P6-118 (C-161 point 1): the answer to a `DA` question. During a live session nobody is at the keyboard and keys sent
/// through the channel must never answer it: the answer comes at once and is never `DA` (the command stops as without DA).
/// `wifi porneste` / `wifi scaneaza` (P6-TUF-91): everything checked first (adapter, firmware file, its checksum), then
/// the DA question; only after DA the driver writes to the adapter. The scan is passive (the radio does not transmit).
fn wifi_real(scan: bool) {
    let (lines, ready) = crate::drivers::wifi::prepare_real();
    for l in &lines {
        out!("{}\n", l);
    }
    let Some(ready) = ready else { return };
    out!(
        "Pornesc placa Wi-Fi{}: scriu in registrele ei si ii incarc firmware-ul. Radioul doar asculta.\n",
        if scan { " si scanez pasiv retelele din jur" } else { "" }
    );
    out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva opreste: ");
    let Some(answer) = read_da() else { return };
    if answer.trim() != "DA" {
        out!("wifi: oprit, nimic scris in placa\n");
        crate::info!("wifi: oprit la confirmare (nimic scris)");
        return;
    }
    for l in crate::drivers::wifi::run_real(ready, scan) {
        out!("{}\n", l);
    }
}

fn read_da() -> Option<String> {
    if live::in_session() {
        out!("\ncere DA de la tastatura: doar cu Adrian de fata (in modul viu intrebarea primeste raspuns pe loc, fara DA)\n");
        crate::info!("live: o intrebare DA a primit raspuns pe loc, fara DA");
        return Some(String::new());
    }
    read_line()
}

/// Reads one line, echoing it; Backspace erases the last character. `None` if the terminal closed.
fn read_line() -> Option<String> {
    let mut line = String::new();
    loop {
        match next_key()? {
            Key::Enter => {
                out!("\n");
                return Some(line);
            }
            Key::Backspace => {
                if line.pop().is_some() {
                    out!("\x08");
                }
            }
            Key::Char(c) if line.len() < MAX_LINE && !c.is_control() => {
                line.push(c);
                out!("{}", c);
            }
            _ => {}
        }
    }
}

fn help() {
    out!("comenzi:\n");
    out!("  help             aceasta lista\n");
    out!("  ls [director]    continutul unui director (implicit /)\n");
    out!("  cat <fisier>...  afiseaza fisiere\n");
    out!("  run <program> [argumente]  porneste un program (din /bin daca nu dai calea)\n");
    out!("  desktop          porneste desktopul (Esc il inchide si revine aici)\n");
    out!("  mod list|install <pachet.cum>|start|stop|remove <nume>  module\n");
    out!("  ping <adresa>    trimite 4 ping-uri (ICMP); merge si cu un nume\n");
    out!("  host <nume>      afla adresa IPv4 a unui nume (DNS)\n");
    out!("  fetch <url>      descarca o pagina (HTTP/HTTPS), la fel ca `run fetch <url>`\n");
    out!("  agent ping|cheltuieli|<intrebare>  agentul de bord (Claude prin API; cheia in claude.cheie, plafonul in agent.setari)\n");
    out!("  http <nume> [port] [cale]  cere o pagina web (HTTP prin TCP), arata inceputul\n");
    out!("  tastatura [ro|us]  aranjamentul tastaturii (romana standard sau engleza SUA)\n");
    out!("  mem              memoria libera si cea folosita\n");
    out!("  lspci            dispozitivele PCI (discuri, USB, retea...)\n");
    out!("  discuri          discurile calculatorului (controler, model, marime, partitii, cyber.rw); doar citire\n");
    out!("  pregateste-disc  o partitie noua si goala (>= 90 GiB) de pe discul propriu -> FAT32 + cyber.rw; doar cu codul de pe ecran\n");
    out!("  disc             bucati <cale> | goleste | proba: date in bucati de cel mult 4 GiB, golirea discurilor\n");
    out!("  lsusb            dispozitivele USB conectate\n");
    out!("  net              placa de retea (adresa MAC, pachete)\n");
    out!("  rtl porneste [variante]  reporneste placa Realtek cu variantele date (fara: ca la pornire; `rtl` le arata)\n");
    out!("  gpu [identifica|plan]  placile video (nivel 0: doar citire; NVIDIA: registrele de identitate)\n");
    out!("  gpu pregatire-i6 pregatirea pasului I6 (doar citire); gpu i6 --scrie = prima scriere (doar stick-ul de test)\n");
    out!("  wifi [identifica] placa Wi-Fi Intel (AX201): configuratia PCI si registrele de identitate, doar citire (W0)\n");
    out!("  gpu tur          turul de citire (doar citire, un rand `fapt` pe fapt); gpu lant = pasii ferestrei in lant (cere DA)\n");
    out!("  gpu tur --trezire  laptopul (GA106): Memory Space pornit pentru tur, repus la final (cere DA; doar stick-ul de test)\n");
    out!("  gpu recupereaza  dupa un lant oprit: Booter Unload coboara WPR2 fara repornire (cere DA; doar stick-ul de test)\n");
    out!("  hw               raport hardware pe o pagina (pentru o singura poza)\n");
    out!("  hw lista [--detalii]  tot hardware-ul: procesor, memorie, PCI, Wi-Fi, USB, ACPI (doar citire)\n");
    out!("  analiza          inventarul hardware ca UHL (uhl-inventory/0.1) pe stick: raport/uhl/<calculator>/<sesiune>/ (doar citire)\n");
    out!("  raport           scrie pe stick /usb/raport/<data>-<nr>.txt: hw, lspci, net, jurnalele (fara chei)\n");
    out!("  ora [server [port]]  ora din retea (SNTP, implicit pool.ntp.org) fata de ceasul calculatorului (nu-l schimba)\n");
    out!("  test tot         autotestul OS-ului (procesor, ceas, stick, retea, placa video): PASS/FAIL + raport pe stick\n");
    out!("  arata <aplicatie>  porneste aplicatia, ii face o captura (capturi/panou-<aplicatie>.png), o inchide (P6-TUF-43)\n");
    out!("  copii [acum|verifica|pune-la-loc|cheie]  copiile de rezerva criptate de pe stick (/usb/copii, P6-TUF-41)\n");
    out!("  servicii         ce porneste cu OS-ul; servicii opreste|porneste <nume> (P6-TUF-40)\n");
    out!("  planificate      ce ruleaza la ora fixa; adauga|sterge|opreste|porneste|ruleaza, cu Sigur? (P6-TUF-64)\n");
    out!("  hub [comenzi|stare|decizii] [proiect]  citeste din Cyber Hub comenzile lui Adrian, starea, deciziile\n");
    out!("  hub stari | acum | note           starile tuturor proiectelor, ce asteapta de la Adrian, notele trimise din OS\n");
    out!("  hub nota <text>                   o nota noua in hub (integrare/cyber-universe/note-os/), scrisa din OS\n");
    out!("  hub ruleaza [--arata]  ruleaza comenzile lui Adrian din hub (os-comenzi.md), doar din lista alba; raport -> hub\n");
    out!("  hub asculta [--la N]   la fiecare N minute (implicit 2) ia si ruleaza comenzile noi din hub; Esc opreste\n");
    out!("  hub opreste      opreste bucla `hub asculta` pornita la pornire (/usb/hub/asculta)\n");
    out!("  live <minute>    canalul viu (C-159): comenzi semnate din hub, live/<sesiune>/ pe ramura os/live; cere /usb/hub/live.cheie\n");
    out!("  instaleaza-os [scrie|firmware|kronos]  pune OS-ul de pe stick (sau doar firmware-ul placii / modelele si textele lui Kronos) pe discul propriu, langa date; scrie doar cu hub/permite-disc (C-203)\n");
    out!("  agent-disc <nr> <semn> pregateste-disc-semnat <sectoare> sata <partitie>  doar semnat de centru + hub/permite-disc (C-188)\n");
    out!("  agent-placa <nr> <semn> test-placa ...  doar agentul de bord: test pe placa semnat de centru (C-166 pasul 6)\n");
    out!("  lucrare <nume>   lucrare lunga din /usb/lucrari/<nume>.txt (ora, rapoarte, oprire, reluare); lucrare stare | opreste <nume>\n");
    out!("  sinc acum        sincronizeaza /usb/sincron cu ~/CyberSync pe TUF (P6-TUF-35; sinc <minute> / opreste / stare)\n");
    out!("  panou <secunde>  trimite starea spre panoul live de pe TUF (P6-TUF-01; panou opreste / panou stare)\n");
    out!("  telefon          starea pe telefon (C-158 p.9): rezumat + ecranul urcate in hub, live/telefon/ (ramura os/live)\n");
    out!("  trimite          rapoartele noi din /usb/raport -> hub (rezultate/os-automat/<data>/), doar cu /usb/github.token\n");
    out!("  log [cuvant] [n] ultimele n randuri din jurnal (implicit 30), doar cele cu cuvantul\n");
    out!("  log --avertismente [n]  doar avertismentele si erorile; log --sumar = cate randuri pe nivel si pe modul\n");
    out!("  timp <comanda>   cat a durat comanda (ms) si cum s-a schimbat memoria\n");
    out!("  uptime           de cat timp merge sistemul\n");
    out!("  caderi           programele cazute de la pornire si rapoartele lor (raport/cadere-*.txt)\n");
    out!("  sanatate         raportul de sanatate: disc, stick, memorie, retea, ceas, caderi, jurnal ([trimite] = la panou)\n");
    out!("  compara <f1> <f2>  randurile care difera intre doua rapoarte sau jurnale\n");
    out!("  remote porneste [port]|opreste|stare  consola text prin retea (cheia din remote.cheie; implicit portul 2323)\n");
    out!("  telecomanda porneste [port]|opreste|stare|vedere  ecranul prin retea (cheia telecomanda.cheie; portul 2324; control doar cu parola unica de pe ecran)\n");
    out!("  telecomanda releu porneste|opreste|stare  acelasi ecran de oriunde: OS-ul suna releul de pe TUF (adresa: telecomanda.releu pe stick)\n");
    out!("  punte porneste|opreste|stare  puntea Claude: OS-ul suna releul de pe TUF si raspunde la cereri (cheia punte.cheie; oprita implicit)\n");
    out!("  cpu [porneste]   nucleele procesorului (porneste = porneste-le pe celelalte)\n");
    out!("  usb citire [mare|mica]  citirea de pe stick: 64 KiB pe comanda (varianta noua) sau 4 KiB (implicit)\n");
    out!("  usb scriere [mare|mica] scrierea pe stick: 64 KiB pe comanda (varianta noua) sau 4 KiB (implicit)\n");
    out!("  usb timp                cat au durat scrierile si sincronizarile pe stick de la pornire (si viteza lor)\n");
    out!("  porneste [windows|os [--o-data|--fara-garda]|vechi]  ce porneste stick-ul data viitoare (fara: arata; vechi = schimba cu versiunea de rezerva)\n");
    out!("  reboot [acpi|cf9|8042|triplu]  reporneste (implicit: toate metodele, pe rand)\n");
    out!("  exit             inchide terminalul (doar in fereastra Terminal)\n");
}

/// P6-102 (C-152 point 2): the boot switch on the stick (`kernel/src/pornire.rs`).
fn porneste(args: &[&str]) {
    use crate::pornire::{choose, status, Choice};
    let choice = match args {
        [] => {
            out!("{}\n", status("/usb"));
            let first = |p: &str| {
                fs::read_all(p).ok().and_then(|v| String::from_utf8_lossy(&v).lines().next().map(|l| String::from(l.trim())))
            };
            out!(
                "porneste: versiuni pe stick: acum {}, de rezerva {} (porneste vechi = le schimba)\n",
                first("/usb/VERSIUNE").unwrap_or_else(|| String::from("-")),
                first("/usb/boot/vechi/VERSIUNE").unwrap_or_else(|| String::from("niciuna"))
            );
            return;
        }
        ["windows"] => Choice::Windows,
        ["os"] => Choice::OsGuarded,
        ["os", "--o-data"] => Choice::OsOnce,
        ["os", "--fara-garda"] => Choice::OsUnguarded,
        // P6-TUF-08 (centre 09:35): the version kept in boot/vechi/ and the running one swap places; red, refused while
        // the board may be busy.
        ["vechi"] => {
            if let Some(why) = crate::revenire::swap_refused("/usb") {
                out!("porneste vechi: refuzat: {}\n", why);
                return;
            }
            match crate::revenire::swap_with_old("/usb") {
                Ok((now, kept)) => out!(
                    "porneste vechi: gata - pe stick e acum {}; {} e pastrata in boot/vechi/ (inca un `porneste vechi` o aduce inapoi). Reporneste calculatorul (reboot).\n",
                    now, kept
                ),
                Err(e) => out!("porneste vechi: nu s-a schimbat nimic sau doar o parte: {}\n", e),
            }
            return;
        }
        _ => {
            out!("folosire: porneste [windows | os [--o-data | --fara-garda] | vechi]\n");
            return;
        }
    };
    match choose("/usb", choice) {
        Ok(msg) => out!("{}\n", msg),
        Err(e) => out!("porneste: {}\n", e),
    }
}

fn remote(args: &[&str]) {
    use crate::net::remote;
    match args {
        ["porneste"] | ["porneste", _] => {
            let port = match args.get(1).map(|p| p.parse::<u16>()) {
                None => remote::PORT_DEFAULT,
                Some(Ok(p)) if p != 0 => p,
                Some(_) => {
                    out!("remote: port gresit (1-65535)\n");
                    return;
                }
            };
            match remote::start(port) {
                Ok(msg) | Err(msg) => out!("{}\n", msg),
            }
        }
        ["opreste"] => out!("{}\n", if remote::stop() { "remote: opresc serviciul" } else { "remote: serviciul nu merge" }),
        ["stare"] | [] => out!("{}\n", remote::status()),
        _ => out!("folosire: remote porneste [port] | remote opreste | remote stare\n"),
    }
}

/// P6-560 (C-202): the Claude bridge, started only here.
fn punte(args: &[&str]) {
    use crate::net::punte as p;
    match args {
        ["porneste"] => match p::start() {
            Ok(msg) | Err(msg) => out!("{}\n", msg),
        },
        ["opreste"] => out!("{}\n", if p::stop() { "punte: o opresc" } else { "punte: nu merge" }),
        ["stare"] | [] => out!("{}\n", p::status()),
        _ => out!("folosire: punte porneste|opreste|stare\n"),
    }
}

/// P6-399 (C-189): the remote screen, view only.
fn telecomanda(args: &[&str]) {
    use crate::net::{telecomanda as t, telecomanda_releu as relay};
    match args {
        ["porneste"] | ["porneste", _] => {
            let port = match args.get(1).map(|p| p.parse::<u16>()) {
                None => t::PORT_DEFAULT,
                Some(Ok(p)) if p != 0 => p,
                Some(_) => {
                    out!("telecomanda: port gresit (1-65535)\n");
                    return;
                }
            };
            match t::start(port) {
                Ok(msg) | Err(msg) => out!("{}\n", msg),
            }
        }
        // P6-491 (PLAN-OS 2.3 c): the same screen through the relay: the OS calls out.
        ["releu", "porneste"] => match relay::start() {
            Ok(msg) | Err(msg) => out!("{}\n", msg),
        },
        ["releu", "opreste"] => out!("{}\n", if relay::stop() { "telecomanda: opresc releul" } else { "telecomanda: releul nu merge" }),
        ["releu", "stare"] | ["releu"] => out!("{}\n", relay::status()),
        ["opreste"] => out!("{}\n", if t::stop() { "telecomanda: opresc serviciul" } else { "telecomanda: serviciul nu merge" }),
        ["stare"] | [] => out!("{}\n", t::status()),
        ["vedere"] => out!("{}\n", if t::take_control_back() { "telecomanda: controlul oprit, doar vedere" } else { "telecomanda: nimeni nu controleaza" }),
        _ => out!("folosire: telecomanda porneste [port] | telecomanda opreste | telecomanda stare | telecomanda vedere | telecomanda releu porneste|opreste|stare\n"),
    }
}

fn ls(path: &str) {
    match fs::list(path) {
        Ok(entries) if entries.is_empty() => out!("(gol)\n"),
        Ok(entries) => {
            for (name, kind) in entries {
                match kind {
                    Kind::Dir => out!("  {}/\n", name),
                    Kind::File => out!("  {}  ({} octeti)\n", name, fs::size(&join(path, &name)).unwrap_or(0)),
                }
            }
        }
        Err(e) => out!("ls: {}: {}\n", path, e.message()),
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{}{}", dir, name) } else { format!("{}/{}", dir, name) }
}

fn cat(args: &[&str]) {
    if args.is_empty() {
        out!("folosire: cat <fisier>...\n");
    }
    for path in args {
        // P6-23: the key and the token never go on the screen (a terminal window may belong to the Claude app).
        if crate::proc::rights::canonical(path).is_some_and(|c| crate::proc::rights::is_secret(&c)) {
            out!("cat: {}: fisier secret (il citesc doar programele care il cer)\n", path);
            continue;
        }
        match fs::read_all(path) {
            Ok(data) => out!("{}", String::from_utf8_lossy(&data)),
            Err(e) => out!("cat: {}: {}\n", path, e.message()),
        }
    }
}

fn run_program(args: &[&str]) {
    let Some(&name) = args.first() else {
        out!("folosire: run <program> [argumente]\n");
        return;
    };
    let path = if name.contains('/') { String::from(name) } else { format!("/bin/{}", name) };
    // P6-62 step 3: `kronos --gpu` runs the whole window chain (it writes to the board): the same `DA` as `gpu lant`.
    let gpu = path == "/bin/kronos" && args.iter().any(|a| matches!(*a, "--gpu" | "--gpu-sim"));
    if gpu {
        for l in crate::drivers::gpu::LANT_WARNING {
            out!("{}\n", l);
        }
        out!("kronos --gpu: lantul de mai sus ruleaza o data, apoi textul tau pe placa (fiecare simbol comparat cu procesorul);\n");
        out!("la orice eroare kronos continua pe procesor.\n");
        out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva = doar procesorul: ");
        let Some(answer) = read_da() else { return };
        if answer.trim() == "DA" {
            crate::info!("gpu: kronos --gpu: confirmat cu DA");
            crate::drivers::gpu_tur::KRONOS_ARMED.store(true, core::sync::atomic::Ordering::SeqCst);
        } else {
            out!("kronos --gpu: fara DA, placa nu e atinsa; kronos merge pe procesor\n");
        }
    }
    let spawned = crate::proc::spawn_path(&path, args);
    if gpu {
        // Whatever happens, the permission never outlives this one program.
        if let Ok(id) = &spawned {
            let code = crate::proc::wait(*id);
            LAST_EXIT.store(code, core::sync::atomic::Ordering::Relaxed);
            crate::drivers::gpu_tur::KRONOS_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
            if code != 0 {
                out!("({} a iesit cu codul {})\n", name, code);
            }
            return;
        }
        crate::drivers::gpu_tur::KRONOS_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    }
    match spawned {
        Ok(id) => {
            let code = crate::proc::wait(id);
            LAST_EXIT.store(code, core::sync::atomic::Ordering::Relaxed);
            if code != 0 {
                out!("({} a iesit cu codul {})\n", name, code);
            }
        }
        Err(e) => {
            LAST_EXIT.store(126, core::sync::atomic::Ordering::Relaxed);
            out!("run: {}: {}\n", path, e.message())
        }
    }
}

fn ping(args: &[&str]) {
    let Some(target) = args.first() else {
        out!("folosire: ping <a.b.c.d sau nume>\n");
        return;
    };
    if crate::net::config().is_none() {
        out!("ping: nicio placa de retea\n");
        return;
    }
    if !crate::net::wait_ready(3000) {
        out!("ping: reteaua nu are inca adresa (DHCP)\n");
        return;
    }
    let ip = match crate::net::dns::resolve(target) {
        Ok((ip, _)) => ip,
        Err(e) => {
            out!("ping: {}: {}\n", target, e.message());
            return;
        }
    };
    for seq in 1..=4u16 {
        match crate::net::icmp::ping(ip, seq, 2000) {
            Some(ms) => out!("raspuns de la {}.{}.{}.{}: seq={} timp={} ms\n", ip[0], ip[1], ip[2], ip[3], seq, ms),
            None => out!("seq={}: niciun raspuns\n", seq),
        }
        crate::sched::sleep_ms(200);
    }
}

fn host(args: &[&str]) {
    let Some(name) = args.first() else {
        out!("folosire: host <nume>\n");
        return;
    };
    match crate::net::dns::resolve(name) {
        Ok((ip, cache)) => {
            out!("{} = {}.{}.{}.{}{}\n", name, ip[0], ip[1], ip[2], ip[3], if cache { " (din memorie)" } else { "" })
        }
        Err(e) => out!("host: {}: {}\n", name, e.message()),
    }
}

/// Fetches a page over plain HTTP (TCP) and shows the start of the answer: a manual check of the
/// network stack on a real machine.
fn http(args: &[&str]) {
    use crate::net::{dns, tcp};
    let Some(name) = args.first() else {
        out!("folosire: http <nume> [port] [cale]\n");
        return;
    };
    let port = match args.get(1).map(|p| p.parse::<u16>()) {
        None => 80,
        Some(Ok(p)) => p,
        Some(Err(_)) => {
            out!("http: port invalid\n");
            return;
        }
    };
    let path = args.get(2).copied().unwrap_or("/");
    let ip = match dns::resolve(name) {
        Ok((ip, _)) => ip,
        Err(e) => {
            out!("http: {}: {}\n", name, e.message());
            return;
        }
    };
    let conn = match tcp::connect(ip, port, 5000) {
        Ok(c) => c,
        Err(e) => {
            out!("http: {}:{}: {}\n", name, port, e.message());
            return;
        }
    };
    let request = alloc::format!("GET {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: CyberUniverse\r\nConnection: close\r\n\r\n", path, name);
    let mut body = Vec::new();
    let mut error = tcp::send(conn, request.as_bytes(), 5000).err();
    while error.is_none() {
        match tcp::recv(conn, 4096, 10_000) {
            Ok(d) if d.is_empty() => break,
            Ok(d) => body.extend_from_slice(&d),
            Err(e) => error = Some(e),
        }
    }
    tcp::close(conn, 1000);
    let shown = &body[..body.len().min(400)];
    out!("{}\n", String::from_utf8_lossy(shown));
    match error {
        Some(e) => out!("http: {} (primiti {} octeti)\n", e.message(), body.len()),
        None => out!("-- {} octeti primiti\n", body.len()),
    }
}

fn layout(args: &[&str]) {
    use crate::drivers::keyboard::{Layout, layout, set_layout};
    match args {
        ["ro"] => set_layout(Layout::Ro),
        ["us"] => set_layout(Layout::Us),
        [] => {}
        _ => {
            out!("folosire: tastatura ro | tastatura us\n");
            return;
        }
    }
    out!("tastatura: {}\n", if layout() == Layout::Ro { "romana (standard)" } else { "engleza (SUA)" });
}

fn module(args: &[&str]) {
    use crate::modmgr;
    let report = |r: Result<(), modmgr::ModError>| {
        if let Err(e) = r {
            out!("mod: {}\n", e.message());
        }
    };
    match args {
        ["list"] | [] => match modmgr::installed() {
            Ok(list) if list.is_empty() => out!("(niciun modul instalat in {})\n", modmgr::ROOT),
            Ok(list) => {
                for m in list {
                    let state = if modmgr::is_running(&m.name) { "merge" } else { "oprit" };
                    out!("  {} {}  [{}]  {}\n", m.name, m.version, state, m.description);
                }
            }
            Err(e) => out!("mod: {}\n", e.message()),
        },
        ["install", package] => report(modmgr::install(package).map(|m| out!("instalat: {} {}\n", m.name, m.version))),
        ["start", name] => report(modmgr::start(name).map(|_| ())),
        ["stop", name] => report(modmgr::stop(name)),
        ["remove", name] => report(modmgr::remove(name)),
        ["aproba", name] => report(modmgr::approve(name).map(|r| out!("aprobat: {}\n", if r.is_empty() { String::from("doar dosarul lui") } else { r.join(", ") }))),
        ["drepturi", name] => out!("{}: aprobate: {}\n", name, modmgr::approved(name).join(", ")),
        // P6-TUF-73 (coada #72): the version kept from before the last update; back to it (and forward again).
        ["versiuni", name] => match (modmgr::installed().map(|l| l.into_iter().find(|m| m.name == *name)), modmgr::previous(name)) {
            (Ok(Some(m)), p) => out!("{}: acum {}; dinainte {}\n", name, m.version, p.map(|p| p.version).unwrap_or_else(|| String::from("-"))),
            _ => out!("mod: modulul nu e instalat\n"),
        },
        ["inapoi", name] => report(modmgr::rollback(name).map(|(b, n)| out!("{}: inapoi la {} ({} pastrata)\n", name, b.version, n.version))),
        _ => out!("folosire: mod list | mod install <pachet.cum> | mod start|stop|remove|aproba|drepturi|versiuni|inapoi <nume>\n"),
    }
}

fn mem() {
    use crate::mem::{frame, heap, map::PAGE_SIZE};
    let (heap_used, heap_mapped) = heap::stats();
    out!(
        "memorie: libera {} MiB, folosita {} KiB (heap {} / {} KiB)\n",
        frame::free_frames() * PAGE_SIZE / (1024 * 1024),
        frame::used_frames() * PAGE_SIZE / 1024,
        heap_used / 1024,
        heap_mapped / 1024
    );
}

fn lspci() {
    for d in crate::pci::devices() {
        out!("  {:02x}:{:02x}.{}  {:04x}:{:04x}  {}\n", d.bus, d.dev, d.func, d.vendor, d.device, d.kind());
    }
}

fn gpu(args: &[&str]) {
    match args.first().copied() {
        #[cfg(feature = "test-gpu-sim")]
        Some("identifica") if args.get(1) == Some(&"--sim") => {
            for l in crate::drivers::gpu::identify_sim() {
                out!("{}\n", l);
            }
        }
        #[cfg(not(feature = "test-gpu-sim"))]
        Some("identifica") if args.get(1) == Some(&"--sim") => {
            out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
        }
        None | Some("identifica") => {
            for l in crate::drivers::gpu::identify() {
                out!("{}\n", l);
            }
        }
        Some(w @ ("gfw" | "vbios")) => {
            use crate::drivers::gpu::InitStep;
            let rest = &args[1..];
            let details = w == "vbios" && rest.contains(&"--detalii");
            let sim = rest.contains(&"--sim");
            if let Some(bad) = rest.iter().find(|a| **a != "--sim" && !(w == "vbios" && **a == "--detalii")) {
                out!("gpu {}: optiune necunoscuta: {} (folosire: gpu {} [--sim]{})\n", w, bad, w, if w == "vbios" { " [--detalii]" } else { "" });
                return;
            }
            let step = match (w, details) {
                ("gfw", _) => InitStep::Gfw,
                (_, false) => InitStep::Vbios,
                (_, true) => InitStep::VbiosDetails,
            };
            if sim {
                #[cfg(feature = "test-gpu-sim")]
                {
                    for l in crate::drivers::gpu::init_step_sim(step) {
                        out!("{}\n", l);
                    }
                }
                #[cfg(not(feature = "test-gpu-sim"))]
                {
                    let _ = step;
                    out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
                }
            } else {
                for l in crate::drivers::gpu::init_step(step) {
                    out!("{}\n", l);
                }
            }
        }
        Some("fwsec") => {
            // P6-35 (C-38): step I3b, read only.
            let rest = &args[1..];
            if let Some(bad) = rest.iter().find(|a| **a != "--sim") {
                out!("gpu fwsec: optiune necunoscuta: {} (folosire: gpu fwsec [--sim])\n", bad);
                return;
            }
            if rest.contains(&"--sim") {
                #[cfg(feature = "test-gpu-sim")]
                for l in crate::drivers::gpu::init_step_sim(crate::drivers::gpu::InitStep::Fwsec) {
                    out!("{}\n", l);
                }
                #[cfg(not(feature = "test-gpu-sim"))]
                out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
            } else {
                for l in crate::drivers::gpu::init_step(crate::drivers::gpu::InitStep::Fwsec) {
                    out!("{}\n", l);
                }
            }
        }
        Some("firmware") => {
            // P6-35 (C-38): step I4 — the GSP files on the stick; no access to the card at all.
            let rest = &args[1..];
            if let Some(bad) = rest.iter().find(|a| **a != "--sim") {
                out!("gpu firmware: optiune necunoscuta: {} (folosire: gpu firmware [--sim])\n", bad);
                return;
            }
            if rest.contains(&"--sim") {
                #[cfg(feature = "test-gpu-sim")]
                for l in crate::drivers::gpu::firmware_check_sim() {
                    out!("{}\n", l);
                }
                #[cfg(not(feature = "test-gpu-sim"))]
                out!("gpu: --sim exista doar in build-ul de test (fisierele de proba gpu-sim nu intra in sistemul pornit de pe stick)\n");
            } else {
                out!("gpu firmware: citesc fisierele de pe stick (cel mai mare ~64 MB, poate dura cateva secunde)...\n");
                for l in crate::drivers::gpu::firmware_check() {
                    out!("{}\n", l);
                }
            }
        }
        Some("pregatire-i6") => {
            // P6-40 (C-52): step 1 of the I6 window, read only (16 MiB read-only window), journal live on the stick.
            let rest = &args[1..];
            if let Some(bad) = rest.iter().find(|a| **a != "--sim") {
                out!("gpu pregatire-i6: optiune necunoscuta: {} (folosire: gpu pregatire-i6 [--sim])\n", bad);
                return;
            }
            if rest.contains(&"--sim") {
                #[cfg(feature = "test-gpu-sim")]
                for l in crate::drivers::gpu_i6::prepare_i6_sim() {
                    out!("{}\n", l);
                }
                #[cfg(not(feature = "test-gpu-sim"))]
                out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
            } else {
                for l in crate::drivers::gpu_i6::prepare_i6() {
                    out!("{}\n", l);
                }
            }
        }
        Some("i6") => i6(&args[1..]),
        Some("tur") => {
            // P6-42 (C-55): the read-only tour, one `fapt` line per fact; allowed in the automatic loop.
            let rest = &args[1..];
            if let Some(bad) = rest.iter().find(|a| !matches!(**a, "--sim" | "--trezire")) {
                out!("gpu tur: optiune necunoscuta: {} (folosire: gpu tur [--trezire])\n", bad);
                return;
            }
            if rest.contains(&"--trezire") {
                return tur_trezire(rest.contains(&"--sim"));
            }
            if rest.contains(&"--sim") {
                #[cfg(feature = "test-gpu-sim")]
                for l in crate::drivers::gpu_tur::tour_sim() {
                    out!("{}\n", l);
                }
                #[cfg(not(feature = "test-gpu-sim"))]
                out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
            } else {
                for l in crate::drivers::gpu_tur::tour() {
                    out!("{}\n", l);
                }
            }
        }
        Some("lant") => lant(&args[1..]),
        Some("variante") => {
            // P6-78 (C-108): the numbered I8 variants; no card access.
            for l in crate::drivers::gpu_tur::variants_list() {
                out!("{}\n", l);
            }
        }
        Some("recupereaza") => recupereaza(&args[1..]),
        Some("dieta-sim") => {
            // P6-107 (C-154): test build only: the driver's diet for the next `kronos --gpu-sim` (in the stick's system
            // only the cycle turns it on, around its ordinary test).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::DIET_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu dieta-sim: pornita (SIMULARE: pushbuffer prin umbra, inregistrari nezerorizate)\n");
                }
                Some("2") if args.len() == 2 => {
                    // P6-119 (C-157 point 3): the second diet (on top of the first one, as in the cycle).
                    crate::drivers::gpu_tur::DIET_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::DIET2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu dieta-sim: dieta 2 pornita (SIMULARE: doua inregistrari, asteptarea planificata, amprenta dupa ceas, argmax pe biti)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::DIET_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::DIET2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu dieta-sim: oprita\n");
                }
                _ => out!("folosire: gpu dieta-sim on|2|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu dieta-sim: exista doar in build-ul de test (pe stick dieta o porneste doar ciclul)\n");
        }
        Some("argmax-sim") => {
            // P6-123 (C-155 point 3): test build only: the argmax program after the copy, checked, for the next
            // `kronos --gpu-sim` (in the stick's system only the cycle turns it on, with `test-placa … --argmax-placa`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ARGMAX_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ARGMAX_TOP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu argmax-sim: pornita (SIMULARE: copia logit-urilor + programul argmax in acelasi simbol, verificat)\n");
                }
                // P6-126 (C-155 point 4): the argmax without the copy, the token chosen on the board.
                Some("fara-copie") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ARGMAX_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ARGMAX_TOP_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu argmax-sim: fara copie (SIMULARE: doar programul argmax, simbolul ales pe placa, verificat dupa placa)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ARGMAX_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ARGMAX_TOP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu argmax-sim: oprita\n");
                }
                _ => out!("folosire: gpu argmax-sim on|fara-copie|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu argmax-sim: exista doar in build-ul de test (pe stick argmax-ul pe placa il porneste doar ciclul, test-placa --argmax-placa)\n");
        }
        Some("bariera-sim") => {
            // P6-218 (cyber-gpu `adc783c`): test build only: the grid-barrier probe after the next `kronos --gpu-sim`'s
            // texts (in the stick's system only the cycle turns it on, with `test-placa … --bariera`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::BARRIER_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu bariera-sim: pornita (SIMULARE: dupa texte, grid_barrier cu G = SM-uri x 1 si x 2, R = 1 si 1001)\n");
                }
                Some("on") if args.get(2).copied() == Some("larg") && args.len() == 3 => {
                    // P6-232: the wide run (G = SMs x 8, then x 16)
                    crate::drivers::gpu_tur::BARRIER_WIDE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu bariera-sim: pornita larg (SIMULARE: dupa texte, grid_barrier cu G = SM-uri x 8 si x 16, R = 1 si 1001)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::BARRIER_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::BARRIER_WIDE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu bariera-sim: oprita\n");
                }
                _ => out!("folosire: gpu bariera-sim on [larg]|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu bariera-sim: exista doar in build-ul de test (pe stick proba barierei o porneste doar ciclul, test-placa --bariera)\n");
        }
        Some("colsum-sim") => {
            // P6-134 (C-161 point 4): test build only: the `colsum` probe (5 sets) after the next `kronos --gpu-sim`'s
            // texts (in the stick's system only the cycle turns it on, with `test-placa … --colsum`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::COLSUM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu colsum-sim: pornita (SIMULARE: dupa texte, colsum de 5 ori, judecat pe procesor)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::COLSUM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu colsum-sim: oprita\n");
                }
                _ => out!("folosire: gpu colsum-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu colsum-sim: exista doar in build-ul de test (pe stick proba colsum o porneste doar ciclul, test-placa --colsum)\n");
        }
        Some("proba-gol-sim") => {
            // P6-338 (C-173 3a): test build only: the gap probe right after `i10-cost-lansare` of the next chain
            // (`gpu lant --sim`, `kronos --gpu-sim`); in the stick's system only the cycle turns it on
            // (`test-placa … --proba-gol-lansari`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::GAP_PROBE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu proba-gol-sim: pornita (dupa i10-cost-lansare: 4 serii x 64 lansari add64 intr-o trimitere; SIMULARE: ceasul modelului)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::GAP_PROBE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu proba-gol-sim: oprita\n");
                }
                _ => out!("folosire: gpu proba-gol-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu proba-gol-sim: exista doar in build-ul de test (pe stick proba o porneste doar ciclul, test-placa --proba-gol-lansari)\n");
        }
        Some("mm-tc-sim") => {
            // P6-137 (C-161 point 4): test build only: the `mm_tc` probe (5 small sets; qkv-513 uploaded and read back,
            // its launches skipped in SIMULARE) after the next `kronos --gpu-sim`'s texts (in the stick's system only the
            // cycle turns it on, `test-placa … --mm-tc`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita (SIMULARE: dupa texte, mm_tc pe 5 seturi, judecat pe procesor; qkv-513 doar urcat si recitit)\n");
                }
                // P6-197: `on128` = the same probe with `mm_tc128` beside `mm_tc` on every set.
                Some("on128") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC128_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc128 (SIMULARE: dupa texte, mm_tc apoi mm_tc128 pe 5 seturi, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                // P6-207: `onpf` = the same probe with `mm_tc_pf` beside `mm_tc` on every set.
                // P6-210: `onv4` = `mm_tc_pf` and `mm_tc_v4` beside `mm_tc` (v4 only on the aligned sets).
                Some("onv4") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_PF_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_pf si mm_tc_v4 (SIMULARE: dupa texte, mm_tc, mm_tc_pf, mm_tc_v4 pe seturile aliniate, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                // P6-212: `on128v4` = `mm_tc_v4` and `mm_tc128_v4` beside `mm_tc` (both only on the aligned sets).
                Some("on128v4") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC128_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v4 si mm_tc128_v4 (SIMULARE: dupa texte, mm_tc, mm_tc_v4, mm_tc128_v4 pe seturile aliniate, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                // P6-242: `onv5` = `mm_tc_v4` and `mm_tc_v5` beside `mm_tc`, then all three again at the 64 KiB step.
                Some("onv5") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v4, mm_tc_v5 si treapta 64 KiB (SIMULARE: dupa texte, mm_tc, mm_tc_v4, mm_tc_v5 pe seturile aliniate, si @64k, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                // P6-246: `onv6` = `mm_tc_v4`, `mm_tc_v5` and `mm_tc_v6` beside `mm_tc`, then all four again at the 64 KiB step.
                Some("onv6") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v4, mm_tc_v5, mm_tc_v6 si treapta 64 KiB (SIMULARE: dupa texte, mm_tc, mm_tc_v4, mm_tc_v5, mm_tc_v6 pe seturile aliniate, si @64k, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                // P6-247: `onv6dxdw` = `onv6`, plus `qkv-513-dx` / `qkv-513-dw` after `qkv-513` (only uploaded and read back).
                Some("onv6dxdw") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v4, mm_tc_v5, mm_tc_v6, treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc, mm_tc_v4, mm_tc_v5, mm_tc_v6 pe seturile aliniate, si @64k, comparate bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-248: `onv7` = `onv6dxdw` plus `mm_tc_v7` after `mm_tc_v6` (on every aligned set and on the big sets' upload).
                Some("onv7") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V5_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v4, mm_tc_v5, mm_tc_v6, mm_tc_v7, treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc, mm_tc_v4, mm_tc_v5, mm_tc_v6, mm_tc_v7 pe seturile aliniate, si @64k, comparate bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-270: `onv8r64` = `onv8r` with the companions only at the 64 KiB step (`--mm-tc-doar-64k`, note P3f).
                // P6-274: `onv9` = `onv8r64` plus the six `mm_tc_v9` programs right after v8r (the P3h board row, only @64k).
                Some("onv9") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n, mm_tc_v8r si cele sase mm_tc_v9 doar la treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc simplu + @64k, companionii doar @64k pe seturile lor, comparati bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-277: `onv9100k` = `onv9` plus v8n / v8r / v9 at the 100 KiB step (the P3j board row).
                Some("onv9100k") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n, mm_tc_v8r si cele sase mm_tc_v9 doar la treapta 64 KiB, plus v8n, v8r si v9 la treapta 100 KiB, si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc simplu + @64k, companionii @64k si @100k pe seturile lor, comparati bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-279: `doardw` = `onv9100k` plus the short dW row (`--mm-tc-doar-dw`: only qkv-513-dw, only the dW programs).
                Some("doardw") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_ONLY_DW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu randul scurt dW (SIMULARE: mm_tc simplu + @64k pe seturile mici, insotitorii doar v8n, v8r, mm_tc_v9_tn, mm_tc_v9n_tn la 64 si 100 KiB; dintre seturile mari doar qkv-513-dw, urcat si recitit)\n");
                }
                // P6-284 (C-169 I2): `s8` = `mm_tc` + the int8 matmul `mm_s8` right before it (50 small sets bit for bit; the
                // three #513 shapes uploaded and read back, their launches skipped in simulation).
                Some("s8") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_S8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_s8 inaintea probei mm_tc (SIMULARE: 50 de seturi mici judecate bit cu bit pe model; qkv-513, qkv-513-dx, qkv-513-dw doar urcate si recitite; apoi mm_tc)\n");
                }
                // P6-290 (C-168 v10 F2): `f16` = `mm_tc` + `mm_tc_v10n_nt` / `mm_tc_v10_nt` right before it (the note's small sets
                // bit for bit against `mm_tc`; qkv-513 uploaded and read back, its launches skipped in simulation).
                Some("f16") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_F16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v10n_nt si mm_tc_v10_nt (operanzii f16) inaintea probei mm_tc (SIMULARE: seturile mici judecate bit cu bit fata de mm_tc pe model; qkv-513 doar urcat si recitit; apoi mm_tc)\n");
                }
                // P6-294 (C-168 v10 F4a): `f16dxdw` = `mm_tc` + the f16 dX / dW programs right before it (the note's 24 small
                // sets bit for bit against `mm_tc`; dX / dW uploaded and read back, their launches skipped in simulation).
                Some("f16dxdw") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_F16_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu dX / dW pe operanzii f16 (mm_tc_v10_nn, mm_tc_v10n_nn_t2, mm_tc_v10_tn, mm_tc_v10n_tn_t2) inaintea probei mm_tc (SIMULARE: seturile mici judecate bit cu bit fata de mm_tc pe model; dX si dW doar urcate si recitite; apoi mm_tc)\n");
                }
                // P6-297 (C-169 S2): `q8s2` = `mm_tc` + the short 8-bit row right before it (the small sets bit for bit
                // against the oracle on the model; the lot-6 shapes only planned in simulation).
                Some("q8s2") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::Q8_S2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu randul scurt pe 8 biti (q8_linear: q8_rows, q8_colmax, q8_cols_t, q8_rescale, mm_s8_v9n_nt, mm_s8_v9n_nt_rs) inaintea probei mm_tc (SIMULARE: seturile mici judecate bit cu bit fata de oracol pe model; qkv / fc / proj doar planificate; apoi mm_tc)\n");
                }
                // P6-336 (C-169 §63): `s8desparte` = `mm_tc` + the split probe of `mm_s8_v9n_nt_rs` right before it (the small
                // sets of D0 bit for bit and D2's "C untouched" on the model; the 8 shapes only prepared in simulation).
                Some("s8desparte") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_S8_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu proba de despartire a lui mm_s8_v9n_nt_rs (D0 / D1 / D2) inaintea probei mm_tc (SIMULARE: seturile mici judecate pe model; cele 8 forme doar pregatite; apoi mm_tc)\n");
                }
                // P6-340 (C-169 §70): `s8d3` = `s8desparte` + D3, the persistent `mm_s8_v9n_nt_rs_pp` (bit for bit on the
                // small sets on the model, one of 216 tiles too; the 8 shapes only prepared in simulation).
                Some("s8d3") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_S8_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_S8_D3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu proba de despartire a lui mm_s8_v9n_nt_rs si D3 (programul persistent mm_s8_v9n_nt_rs_pp) inaintea probei mm_tc (SIMULARE: seturile mici judecate pe model; cele 8 forme doar pregatite; apoi mm_tc)\n");
                }
                // P6-299: `q8s2invers` = `q8s2` with the large shapes in the order proj -> fc -> qkv.
                Some("q8s2invers") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::Q8_S2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::Q8_S2_REVERSE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu randul scurt pe 8 biti, formele mari in ordinea inversa (proj -> fc -> qkv) inaintea probei mm_tc (SIMULARE)\n");
                }
                // P6-286 (C-169 I3): `s8v9` = `mm_tc` + `mm_s8_v9n_nt` / `mm_s8_v9_nt` right before it (the note's small sets bit
                // for bit; qkv / dX / dW uploaded and read back, their launches skipped in simulation).
                Some("s8v9") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_S8V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_s8_v9n_nt si mm_s8_v9_nt inaintea probei mm_tc (SIMULARE: seturile mici judecate bit cu bit pe model; qkv, dX, dW doar urcate si recitite; apoi mm_tc)\n");
                }
                // P6-279: `diag` = `mm_tc` + the three diagnostic programs and their martor on the tiled qkv-513, at 64 and 100 KiB (note P3l).
                Some("diag") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DIAG_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu proba de diagnostic (SIMULARE: mm_tc simplu + @64k pe seturile mici; apoi qkv-513 cu operanzii repetati, urcat si recitit; martorul mm_tc_v9n_nt si cele trei mm_tc_d* urcate, lansarile sarite in simulare)\n");
                }
                // P6-347 (C-180 step 1): `d3h` = `diag` + `mm_tc_d3h` / `mm_tc_d3p` after `mm_tc_d3_noldg` (operands in [0, 1]).
                Some("d3h") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_100K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DIAG_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::PROBA_D3H_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu proba d3h (SIMULARE: proba de diagnostic + mm_tc_d3h si mm_tc_d3p dupa mm_tc_d3_noldg, operanzii repetati mutati in [0, 1]; lansarile sarite in simulare)\n");
                }
                Some("onv8r64") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n, mm_tc_v8r doar la treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc simplu + @64k, companionii doar @64k pe seturile aliniate, comparati bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-263: `onv8r` = `onv8` plus `mm_tc_v8r` right after v8 / v8n (the P3d board row's companions).
                Some("onv8r") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n, mm_tc_v8r, treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc si companionii pe seturile aliniate, si @64k, comparati bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-258: `onv8` = `mm_tc_v6`, `mm_tc_v7`, then `mm_tc_v8` + `mm_tc_v8n` (the board row's companions), the
                // 64 KiB step and the backward qkv sets.
                Some("onv8") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_DXDW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n, treapta 64 KiB si seturile inapoi qkv-513-dx / -dw (SIMULARE: dupa texte, mm_tc, mm_tc_v6, mm_tc_v7, mm_tc_v8, mm_tc_v8n pe seturile aliniate, si @64k, comparate bit cu bit; qkv-513, qkv-513-dx si qkv-513-dw doar urcate si recitite)\n");
                }
                // P6-214: `on64k` = `mm_tc_pf` beside `mm_tc`, then both again at the 64 KiB step.
                Some("on64k") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_PF_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_pf si treapta 64 KiB (SIMULARE: dupa texte, mm_tc, mm_tc@64k, mm_tc_pf, mm_tc_pf@64k pe fiecare set, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                Some("onpf") if args.len() == 2 => {
                    crate::drivers::gpu_tur::MM_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::MM_TC_PF_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: pornita cu mm_tc_pf (SIMULARE: dupa texte, mm_tc apoi mm_tc_pf pe 5 seturi, comparate bit cu bit; qkv-513 doar urcat si recitit)\n");
                }
                Some("off") if args.len() == 2 => {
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
                    crate::drivers::gpu_tur::MM_TC_ONLY_64K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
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
                    crate::drivers::gpu_tur::Q8_S2_REVERSE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mm-tc-sim: oprita\n");
                }
                _ => out!("folosire: gpu mm-tc-sim on|on128|onpf|onv4|onv5|onv6|onv6dxdw|onv7|onv8|onv8r|onv8r64|onv9|onv9100k|doardw|diag|s8|s8v9|f16|f16dxdw|q8s2|q8s2invers|s8desparte|s8d3|on128v4|on64k|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu mm-tc-sim: exista doar in build-ul de test (pe stick proba mm_tc o porneste doar ciclul, test-placa --mm-tc)\n");
        }
        Some("lot-sim") => {
            // P6-145 (C-157 point 7): test build only: after the texts of the next `kronos --gpu-sim` with the argmax without
            // the copy, the same generation in batches on one doorbell (in the stick's system only the cycle turns it on,
            // `test-placa … --argmax-fara-copie --lot`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::BATCH_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lot-sim: pornit (SIMULARE: dupa texte, aceeasi generare pe loturi: embed_dev, mai multe pozitii pe o sonerie)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::BATCH_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lot-sim: oprit\n");
                }
                _ => out!("folosire: gpu lot-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu lot-sim: exista doar in build-ul de test (pe stick lotul il porneste doar ciclul, test-placa --argmax-fara-copie --lot)\n");
        }
        Some("token32-sim") => {
            // P6-240 (cyber-gpu `ce8324a`): test build only: after the texts of the next `kronos --gpu-sim`, the same texts
            // with `token32` (one launch per token, G = SMs x 8 then x 16); on the stick only the cycle turns it on,
            // `test-placa … --token32`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu token32-sim: pornit (SIMULARE: dupa texte, aceleasi texte cu token32, o lansare pe simbol, G = SM-uri x 8 apoi x 16)\n");
                }
                Some("v2") if args.len() == 2 => {
                    // P6-243 (cyber-gpu `16a0cf5`): token32, then token32_v2 (only the changed words of the list).
                    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu token32-sim: pornit cu v2 (SIMULARE: dupa token32, aceleasi texte cu token32_v2, doar cuvintele schimbate ale listei)\n");
                }
                Some("v2c") if args.len() == 2 => {
                    // P6-255 (cyber-gpu `e117394`): token32, token32_v2, then token32_v2c (the clock area) at G = 768.
                    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2C_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu token32-sim: pornit cu v2c (SIMULARE: dupa token32_v2, aceleasi texte cu token32_v2c la G = 768, zona ceasului)\n");
                }
                Some("v3") if args.len() == 2 => {
                    // P6-257 (cyber-gpu `b93e876`): token32, token32_v2, then token32_v3 (layernorms folded).
                    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu token32-sim: pornit cu v3 (SIMULARE: dupa token32_v2, aceleasi texte cu token32_v3, LayerNorm lipit in inmultirea urmatoare)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TOKEN32_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V2C_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TOKEN32_V3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu token32-sim: oprit\n");
                }
                _ => out!("folosire: gpu token32-sim on|v2|v2c|v3|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu token32-sim: exista doar in build-ul de test (pe stick il porneste doar ciclul, test-placa --token32)\n");
        }
        Some("atentie-placi-sim") => {
            // P6-141 (C-161 point 4): test build only: the tiled attention probe (5 small sets; atentie-513-b4 uploaded
            // and read back, its launches skipped in SIMULARE) after the next `kronos --gpu-sim`'s texts (in the stick's
            // system only the cycle turns it on, `test-placa … --atentie-placi`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-placi-sim: pornita (SIMULARE: dupa texte, atentia pe placi pe 5 seturi, judecata pe procesor; atentie-513-b4 doar urcat si recitit)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-placi-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie-placi-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie-placi-sim: exista doar in build-ul de test (pe stick proba o porneste doar ciclul, test-placa --atentie-placi)\n");
        }
        Some("atentie2-sim") => {
            // P6-149 (cyber-gpu note C-157_P2m): test build only: with `gpu atentie-placi-sim on`, the new programs
            // (`attn_*_2`) beside the old ones on the same buffers (in the stick's system only the cycle turns it on,
            // `test-placa … --atentie-placi --atentie2`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie2-sim: pornita (SIMULARE: in proba atentiei pe placi, dupa lantul vechi, lantul nou attn_*_2 pe acelasi buffer, comparat cuvant cu cuvant)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie2-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie2-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie2-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --atentie-placi --atentie2)\n");
        }
        Some("ram-vram-sim") => {
            // P6-161 (C-157, cyber-gpu `9359f21`): test build only: the copy object right after I9 and the RAM ↔ VRAM probe
            // (M = 256 KiB) after the next `kronos --gpu-sim`'s texts (on the stick only the cycle turns it on,
            // `test-placa … --ram-vram`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::RAM_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu ram-vram-sim: pornita (SIMULARE: motorul de copiere pe canalul de lucru, apoi dupa texte copiile RAM <-> VRAM, M = 256 KiB)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::RAM_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu ram-vram-sim: oprita\n");
                }
                _ => out!("folosire: gpu ram-vram-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu ram-vram-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --ram-vram)\n");
        }
        Some("adam-ram-sim") => {
            // P6-163 (C-157, cyber-gpu `ab9b537`): test build only: the copy object right after I9 and, after the next
            // `kronos --gpu-sim`'s texts (and after the RAM <-> VRAM probe, if on), the golden step with m, v in RAM beside
            // today's tiled plan (on the stick only the cycle turns it on, `test-placa … --ram-vram --adam-ram`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ADAM_RAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu adam-ram-sim: pornit (SIMULARE: motorul de copiere pe canalul de lucru, apoi dupa texte pasul de aur mic cu m, v in RAM langa planul de azi)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ADAM_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu adam-ram-sim: oprit\n");
                }
                _ => out!("folosire: gpu adam-ram-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu adam-ram-sim: exista doar in build-ul de test (pe stick il porneste doar ciclul, test-placa --ram-vram --adam-ram)\n");
        }
        Some("stare-ram-sim") => {
            // P6-589 (C-210 M-1 p. 2a): test build only: the copy object right after I9 and, after the next
            // `kronos --gpu-sim`'s texts (and after the RAM <-> VRAM probe, if on), the state-in-RAM probe (on the stick only
            // the cycle turns it on, `test-placa … --ram-vram --stare-ram`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::STATE_RAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu stare-ram-sim: pornit (SIMULARE: motorul de copiere pe canalul de lucru, apoi dupa texte starea de antrenare in RAM, V si MV langa starea pe placa)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::STATE_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::STATE_RAM_LOW_FULL.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu stare-ram-sim: oprit\n");
                }
                Some("jos") if args.len() == 2 => {
                    // P6-596: the RAM below 4 GiB taken right before the state is asked for (the state must come from above).
                    crate::drivers::gpu_tur::STATE_RAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::STATE_RAM_LOW_FULL.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu stare-ram-sim: pornit, cu RAM-ul de sub 4 GiB ocupat inaintea starii (SIMULARE)\n");
                }
                _ => out!("folosire: gpu stare-ram-sim on|off|jos\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu stare-ram-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --ram-vram --stare-ram)\n");
        }
        Some("p-comun-sim") => {
            // P6-597 (C-210 M-2 "P comun"): test build only: the copy object right after I9 and, after the next
            // `kronos --gpu-sim`'s texts (and after the RAM <-> VRAM probe), the shared-P probe (on the stick only the cycle
            // turns it on, `test-placa … --ram-vram --p-comun`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::P_ONLY_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p-comun-sim: pornit (SIMULARE: motorul de copiere pe canalul de lucru, apoi dupa texte proba P comun langa P pe fiecare strat)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::P_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p-comun-sim: oprit\n");
                }
                _ => out!("folosire: gpu p-comun-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu p-comun-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --ram-vram --p-comun)\n");
        }
        Some("viteza-pas-sim") => {
            // P6-291 (C-170 U1 a): test build only: the next #513 run sends the max-speed request again after half its
            // steps and the model accepts it; on the stick it is `test-placa … --viteza-513` (with DECIZII.md's decision).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::sim_step_boost(true);
                    out!("gpu viteza-pas-sim: pornit (SIMULARE: cererea de viteza maxima trimisa din nou dupa jumatate din pasii #513 si inaintea fiecarei forme mari q8_s2)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::sim_step_boost(false);
                    out!("gpu viteza-pas-sim: oprit\n");
                }
                _ => out!("folosire: gpu viteza-pas-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu viteza-pas-sim: exista doar in build-ul de test (pe stick: test-placa ... --viteza-513)\n");
        }
        Some("tablou-pas-sim") => {
            // P6-192 (A4): test build only: a polling dashboard model lent to the next training run (#513's steps and the
            // race read it while they work); on the stick it is the early dashboard (`test-placa --tablou-viteza …`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::sim_step_dashboard(true);
                    out!("gpu tablou-pas-sim: pornit (SIMULARE: tabloul de bord citit dupa fiecare pas #513 si dupa fiecare forma a cursei)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::sim_step_dashboard(false);
                    out!("gpu tablou-pas-sim: oprit\n");
                }
                _ => out!("folosire: gpu tablou-pas-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu tablou-pas-sim: exista doar in build-ul de test (pe stick: test-placa --tablou-viteza ...)\n");
        }
        Some("date-reale-sim") => {
            // P6-261: test build only: #513's step of the next `antrenare-mini-sim vram-513…` run on the real data (the
            // S141 draw checked without data; without #513's weights on the stick the step refuses by name); on the stick
            // it is `test-placa … --antrenare-513 … --date-reale`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_REAL_DATA_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu date-reale-sim: pornit (pasul #513 cu greutatile #513 de pe stick, loturile S141, lr 5e-5)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_REAL_DATA_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu date-reale-sim: oprit\n");
                }
                _ => out!("folosire: gpu date-reale-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu date-reale-sim: exista doar in build-ul de test (pe stick: test-placa ... --antrenare-513 ... --date-reale)\n");
        }
        Some("lot513-sim") => {
            // P6-208: test build only: #513's batch for the next `antrenare-mini-sim vram-513…` run (0 = the default 2);
            // on the stick it is `test-placa … --antrenare-513 … --lot-513 N`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(n) if args.len() == 2 && n <= crate::shell::ciclu::TRAIN_513_BATCH_MAX => {
                    crate::drivers::gpu_tur::TRAIN_513_BATCH.store(n, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lot513-sim: lotul pasului #513 = {} (0 = implicit 2)\n", n);
                }
                _ => out!("folosire: gpu lot513-sim <0..16>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu lot513-sim: exista doar in build-ul de test (pe stick: test-placa ... --antrenare-513 ... --lot-513 N)\n");
        }
        Some("pasi513-sim") => {
            // P6-409: test build only: #513's number of steps for the next `antrenare-mini-sim vram-513…` run (0 = the
            // default; SIMULARE runs at most `SIM_STEPS_513_MAX`); on the stick it is `test-placa … --pasi-513 N`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(n) if args.len() == 2 && n <= crate::shell::ciclu::TRAIN_513_STEPS_MAX => {
                    crate::drivers::gpu_tur::TRAIN_513_STEPS.store(n, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pasi513-sim: pasii #513 = {} (0 = implicit)\n", n);
                }
                _ => out!("folosire: gpu pasi513-sim <0..{}>\n", crate::shell::ciclu::TRAIN_513_STEPS_MAX),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pasi513-sim: exista doar in build-ul de test (pe stick: test-placa ... --antrenare-513 ... --pasi-513 N)\n");
        }
        Some("oprire513-sim") => {
            // P6-672: test build only: the planted stop of one part of a #513 step (`gpu oprire513-sim <pas> <parte>
            // <lansare>`, all from 1; `gpu oprire513-sim 0 0 0` = off). Never on the board.
            #[cfg(feature = "test-gpu-sim")]
            match (args.get(1).and_then(|n| n.parse::<u64>().ok()), args.get(2).and_then(|n| n.parse::<u64>().ok()), args.get(3).and_then(|n| n.parse::<u64>().ok())) {
                (Some(0), Some(0), Some(0)) if args.len() == 4 => {
                    crate::drivers::gpu_tur::TRAIN_513_STOP_PLANT_SIM.store(0, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu oprire513-sim: oprit\n");
                }
                (Some(s), Some(pp), Some(l)) if args.len() == 4 && (1..=100_000).contains(&s) && (1..=0xffff).contains(&pp) && (1..=0xffff).contains(&l) => {
                    crate::drivers::gpu_tur::TRAIN_513_STOP_PLANT_SIM.store((s << 32) | (pp << 16) | l, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu oprire513-sim: partea {} a pasului {} se opreste la lansarea {} (SIMULARE)\n", pp, s, l);
                }
                _ => out!("folosire: gpu oprire513-sim <pas> <parte> <lansare> (0 0 0 = oprit)\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu oprire513-sim: exista doar in build-ul de test\n");
        }
        Some("punct513-sim") => {
            // P6-426: test build only: #513's checkpoints every M steps for the next `antrenare-mini-sim vram-513…` run, and
            // the simulated power cut after step K (0 = none); `gpu punct513-sim 0 0` = off. On the stick it is
            // `test-placa … --pasi-513 N --punct-513 M` (never a cut).
            #[cfg(feature = "test-gpu-sim")]
            match (args.get(1).and_then(|n| n.parse::<usize>().ok()), args.get(2).and_then(|n| n.parse::<usize>().ok())) {
                (Some(m), Some(k)) if args.len() == 3 => {
                    crate::drivers::gpu_tur::TRAIN_513_CKPT_EVERY.store(m, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_CKPT_CUT.store(k, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu punct513-sim: punct de control la fiecare {} pasi, pana dupa pasul {} (0 = oprit / fara pana)\n", m, k);
                }
                _ => out!("folosire: gpu punct513-sim <M> <K>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu punct513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N --punct-513 M)\n");
        }
        Some("punct513-esec-sim") => {
            // Z4-2 part 2 (e25-revizie-os): test build only: the checkpoint after step K is not written (as on a full
            // disk), so the run stops there; 0 = none.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(k) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_CKPT_FAIL.store(k, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu punct513-esec-sim: punctul de control dupa pasul {} nu se scrie (0 = niciunul)\n", k);
                }
                _ => out!("folosire: gpu punct513-esec-sim <K>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu punct513-esec-sim: exista doar in build-ul de test\n");
        }
        Some("loc513-sim") => {
            // Z4-2 (e25-revizie-os): test build only: the free room (MiB) of the checkpoint disk for the next #513 runs
            // (0 = the real one). On the board the check uses the disk's own free room.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<u64>().ok()) {
                Some(n) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FREE_MIB.store(n, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu loc513-sim: locul liber pentru punctele #513 = {} MiB (0 = cel adevarat)\n", n);
                }
                _ => out!("folosire: gpu loc513-sim <MiB>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu loc513-sim: exista doar in build-ul de test (pe placa: locul adevarat al discului)\n");
        }
        Some("proba513-sim") => {
            // P6-471 (C-201 p.1 b): test build only: a long #513 run of at most N steps is a probe (`punct-proba.ck`, no
            // model at its end); 0 = none (the test build's default). On the board: N <= 26000 steps.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(n) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_MAX.store(n, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu proba513-sim: rularile #513 de cel mult {} pasi sunt probe (punct-proba.ck; 0 = niciuna)\n", n);
                }
                _ => out!("folosire: gpu proba513-sim <N>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu proba513-sim: exista doar in build-ul de test (pe placa: probele = randurile de cel mult 26000 de pasi)\n");
        }
        Some("rata513-sim") => {
            // P6-435: test build only: #513's long run takes its rate after the clock of the T433 recipe fixture (1 = on,
            // 0 = off); on the stick it is `test-placa … --pasi-513 N [--punct-513 M] --rata-kronos`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1" | "2")) if args.len() == 2 => {
                    // P6-612: 2 = the same clock counted in steps (`--rata-pe-pas`).
                    crate::drivers::gpu_tur::TRAIN_513_LR_KRONOS.store(v != "0", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_LR_PER_STEP.store(v == "2", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu rata513-sim: rata dupa ceasul retetei Kronos = {}\n", match v { "1" => "DA", "2" => "DA, ceasul numara pasi (--rata-pe-pas)", _ => "NU" });
                }
                _ => out!("folosire: gpu rata513-sim <0|1|2>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu rata513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N --rata-kronos)\n");
        }
        Some("buget513-sim") => {
            // P6-435 f: test build only: with `gpu rata513-sim 1`, the recipe's clock counts as at its budget after step K
            // (0 = the real clock); on the stick the stop comes from the clock itself (`--rata-kronos`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(k) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_BUDGET_SIM_STEP.store(k, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu buget513-sim: ceasul retetei ajunge la buget dupa pasul {} (0 = ceasul adevarat)\n", k);
                }
                _ => out!("folosire: gpu buget513-sim <K>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu buget513-sim: exista doar in build-ul de test (pe stick: oprirea la buget vine din ceas, cu --rata-kronos)\n");
        }
        Some("start513-sim") => {
            // P6-435 b: test build only: #513's long run starts from a Kronos-like `start_f32.kgr` made in memory (1 = on,
            // 0 = off); on the stick it is `test-placa … --pasi-513 N [--punct-513 M] [--rata-kronos] --start-pachet`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_START_PACKAGE.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu start513-sim: startul din pachetul Kronos = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu start513-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu start513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N --start-pachet)\n");
        }
        Some("loturi2-sim") => {
            // P6-435 d: test build only: with the accumulation (`gpu pas-adunare-sim on`) on a long run, the two
            // micro-batches of a step are two different batches (1 = on, 0 = off); on the stick it is
            // `test-placa … --pas-q8-adunare-2 … --pasi-513 N … --adunare-loturi`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                // P6-447: 4 = four different batches per step (`--adunare-loturi-4`).
                // P6-602: 8 = eight different batches per step (`--adunare-loturi-8`, only with `gpu zone-comune-sim 1`).
                Some(v @ ("0" | "1" | "4" | "8")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MICRO_DISTINCT.store(v != "0", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MICRO_N.store(match v { "4" => 4, "8" => 8, _ => 2 }, core::sync::atomic::Ordering::SeqCst);
                    match v {
                        "8" => out!("gpu loturi2-sim: loturi diferite in adunare = DA, 8 pe pas\n"),
                        "4" => out!("gpu loturi2-sim: loturi diferite in adunare = DA, 4 pe pas\n"),
                        "1" => out!("gpu loturi2-sim: loturi diferite in adunare = DA\n"),
                        _ => out!("gpu loturi2-sim: loturi diferite in adunare = NU\n"),
                    }
                }
                _ => out!("folosire: gpu loturi2-sim <0|1|4|8>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu loturi2-sim: exista doar in build-ul de test (pe stick: test-placa ... --pas-q8-adunare-2 ... --pasi-513 N --adunare-loturi)\n");
        }
        Some("ecran-ab-sim") => {
            // P6-458 (PLAN-OS 2.4): test build only: a long run in A / B blocks of the screen's load (1 = on, 0 = off);
            // on the stick it is `test-placa … --pasi-513 N … --ecran-ab`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_SCREEN_AB.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu ecran-ab-sim: blocurile A / B ale ecranului = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu ecran-ab-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu ecran-ab-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N --ecran-ab)\n");
        }
        Some("ferestre513-sim") => {
            // P6-435 c: test build only: a long run on the package's window list (1 = on, 0 = off; in SIMULARE a list
            // made in memory over the test disk's data); on the stick it is `test-placa … --pasi-513 N … --ferestre-pachet`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_WINDOWS_PACKAGE.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu ferestre513-sim: ferestrele din pachetul Kronos = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu ferestre513-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu ferestre513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N ... --ferestre-pachet)\n");
        }
        Some("amprenta513-sim") => {
            // P6-629 (R35-5 in SIMULARE): test build only: 1 = a SIMULARE run on the package's windows carries the K5 data
            // fingerprint as on the board; 0 (default) = it signs as before K5. On the stick there is no such word.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FINGERPRINT_SIM.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu amprenta513-sim: amprenta datelor in punctele #513 = {}\n", if v == "1" { "DA (ca pe placa, SIMULARE)" } else { "NU (ca inainte de K5)" });
                }
                _ => out!("folosire: gpu amprenta513-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu amprenta513-sim: exista doar in build-ul de test\n");
        }
        Some("deoparte513-sim") => {
            // P6-629 (R35-5 in SIMULARE): test build only: `gpu deoparte513-sim <pas> suma` = the SHA-256 of the copy that
            // `antrenare punct-deoparte` put aside for step <pas> of /tmp/punct-513/punct.ck; `strica` = byte 64 of it XOR 1
            // (the same size; a second `strica` puts it back). Nothing else is touched.
            #[cfg(feature = "test-gpu-sim")]
            match (args.get(1).and_then(|n| n.parse::<usize>().ok()), args.get(2).copied()) {
                (Some(step), Some(what @ ("suma" | "strica"))) if args.len() == 3 => {
                    let copy = crate::shell::antrenare_model513::aside_path(crate::drivers::gpu_i14::CKPT_513_PATH_SIM, step);
                    if what == "strica" {
                        let mut b = [0u8; 1];
                        match crate::fs::read(&copy, 64, &mut b) {
                            Ok(1) => {
                                b[0] ^= 1;
                                match crate::fs::write(&copy, 64, &b).and_then(|_| crate::fs::flush(&copy)) {
                                    Ok(_) => out!("gpu deoparte513-sim: {}: octetul 64 schimbat (XOR 1), aceeasi marime\n", copy),
                                    Err(e) => out!("gpu deoparte513-sim: {}: {}\n", copy, e.message()),
                                }
                            }
                            _ => out!("gpu deoparte513-sim: {}: nu pot citi octetul 64\n", copy),
                        }
                    }
                    // The first reading is remembered; every later one says whether the copy is still those bytes.
                    match crate::shell::punct_control::file_sha(&copy) {
                        Ok(sha) => {
                            let mut first = DEOPARTE_513_SIM_SHA.lock();
                            let same = match first.as_ref() {
                                Some(f) => if *f == sha { "aceeasi suma ca la prima citire: DA" } else { "aceeasi suma ca la prima citire: NU" },
                                None => "prima citire, tinuta minte",
                            };
                            if first.is_none() {
                                *first = Some(sha.clone());
                            }
                            out!("gpu deoparte513-sim: {}: sha256 {}; {}\n", copy, sha, same);
                        }
                        Err(e) => out!("gpu deoparte513-sim: {}: {}\n", copy, e),
                    }
                }
                _ => out!("folosire: gpu deoparte513-sim <pas> <suma|strica>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu deoparte513-sim: exista doar in build-ul de test\n");
        }
        Some("pierderi513-sim") => {
            // P6-587 (C-210): test build only: a long run writes the loss of every window (1 = on, 0 = off); on the stick
            // it is `test-placa … --ferestre-pachet --pierderi-ferestre`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_WINDOW_LOSSES.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pierderi513-sim: pierderea pe fereastra = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu pierderi513-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pierderi513-sim: exista doar in build-ul de test (pe stick: test-placa ... --ferestre-pachet --pierderi-ferestre)\n");
        }
        Some("nefinit513-sim") => {
            // C-210 (centre notes 24 Dec 15:49 / 16:27): test build only: `--nefinit-unde` on (K >= 1) with a NaN planted at
            // step K (the norm and one value of the copy of `g` read back; SIMULARE), or off (0). On the stick:
            // `test-placa … --pasi-513 N … --nefinit-unde`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|v| v.parse::<usize>().ok()) {
                Some(k) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_NONFINITE_WHERE.store(k > 0, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_NONFINITE_PLANT_SIM.store(k, core::sync::atomic::Ordering::SeqCst);
                    if k > 0 {
                        out!("gpu nefinit513-sim: --nefinit-unde = DA, NaN plantat la pasul {} (SIMULARE)\n", k);
                    } else {
                        out!("gpu nefinit513-sim: --nefinit-unde = NU\n");
                    }
                }
                _ => out!("folosire: gpu nefinit513-sim <0|K>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu nefinit513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N ... --nefinit-unde)\n");
        }
        Some("garda513-sim") => {
            // P6-616 (C-210 notes 25 Dec 07:51 / 10:05): test build only: the guard of the loss scale on (1), on with a NaN
            // norm planted at the first attempt of step K (`2 K`), or off (0). On the stick:
            // `test-placa … --pas-q8-adunare-2 … --garda-scara`.
            #[cfg(feature = "test-gpu-sim")]
            match (args.get(1).and_then(|v| v.parse::<usize>().ok()), args.get(2).and_then(|v| v.parse::<usize>().ok())) {
                (Some(on), plant) if on <= 2 && args.len() == if on == 2 { 3 } else { 2 } && (on != 2 || plant.is_some_and(|k| k >= 1)) => {
                    let k = if on == 2 { plant.unwrap_or(0) } else { 0 };
                    crate::drivers::gpu_tur::TRAIN_513_SCALE_GUARD.store(on > 0, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_SCALE_GUARD_PLANT_SIM.store(k, core::sync::atomic::Ordering::SeqCst);
                    match (on, k) {
                        (0, _) => out!("gpu garda513-sim: --garda-scara = NU\n"),
                        (_, 0) => out!("gpu garda513-sim: --garda-scara = DA (SIMULARE)\n"),
                        (_, k) => out!("gpu garda513-sim: --garda-scara = DA, norma NaN plantata la prima incercare a pasului {} (SIMULARE)\n", k),
                    }
                }
                _ => out!("folosire: gpu garda513-sim <0|1|2 K>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu garda513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pas-q8-adunare-2 ... --garda-scara)\n");
        }
        Some("din-deoparte513-sim") => {
            // P6-634 (C-210 note 26 Dec 20:52 (ii)): test build only: a `--nefinit-unde` run resumes from the copy put aside
            // after step N (`antrenare punct-deoparte`) instead of punct.ck (N), or from punct.ck as today (0). On the stick:
            // `test-placa … --nefinit-unde --din-deoparte N`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|v| v.parse::<usize>().ok()) {
                Some(n) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FROM_ASIDE.store(n, core::sync::atomic::Ordering::SeqCst);
                    if n == 0 {
                        out!("gpu din-deoparte513-sim: --din-deoparte = NU (punct.ck, ca azi)\n");
                    } else {
                        out!("gpu din-deoparte513-sim: --din-deoparte = {} (SIMULARE)\n", n);
                    }
                }
                _ => out!("folosire: gpu din-deoparte513-sim <0|N>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu din-deoparte513-sim: exista doar in build-ul de test (pe stick: test-placa ... --nefinit-unde --din-deoparte N)\n");
        }
        Some("garda-creste513-sim") => {
            // P6-633 (C-210, PREDAREA Cyber-GPU 521): test build only: the guard's good steps before S doubles back (0 =
            // 2 000 as today; with a plant, 0 = 2). N is not bounded here so a scenario sees the doubling in a few steps;
            // on the stick: `test-placa … --garda-scara --garda-creste N` (N 100 ... 2 000).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|v| v.parse::<u32>().ok()) {
                Some(n) if args.len() == 2 && n <= 2000 => {
                    crate::drivers::gpu_tur::TRAIN_513_GUARD_GROW_AFTER.store(n, core::sync::atomic::Ordering::SeqCst);
                    if n == 0 {
                        out!("gpu garda-creste513-sim: --garda-creste = NU (2000, ca azi)\n");
                    } else {
                        out!("gpu garda-creste513-sim: --garda-creste = {} (SIMULARE)\n", n);
                    }
                }
                _ => out!("folosire: gpu garda-creste513-sim <0|N>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu garda-creste513-sim: exista doar in build-ul de test (pe stick: test-placa ... --garda-scara --garda-creste N)\n");
        }
        Some("scara513-sim") => {
            // C-210 (centre note 24 Dec 18:01, PREDAREA Cyber-GPU 1951888): test build only: the #513 run's loss scale S
            // (`--scara-513 S`; a power of two 1 024 … 16 384, checked by `nefinit::probe_scale` at the run), or 0 = today's.
            // On the stick: `test-placa … --nefinit-unde --scara-513 S`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|v| v.parse::<u32>().ok()) {
                Some(x) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_SCALE.store(x, core::sync::atomic::Ordering::SeqCst);
                    if x > 0 {
                        out!("gpu scara513-sim: --scara-513 = {} (SIMULARE)\n", x);
                    } else {
                        out!("gpu scara513-sim: --scara-513 = NU (S de azi, 16384)\n");
                    }
                }
                _ => out!("folosire: gpu scara513-sim <0|S>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu scara513-sim: exista doar in build-ul de test (pe stick: test-placa ... --nefinit-unde --scara-513 S)\n");
        }
        Some("mareste16-sim") => {
            // P6-601 (C-210, the growth path): test build only: the #513 run's start model grown before the arena (1 = on,
            // 0 = off; SIMULARE: the small model 2 -> 4 layers, Spread). On the stick: `test-placa … --zone-comune
            // [--greutati-o-data] --mareste-16`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_GROW16.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mareste16-sim: modelul marit = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu mareste16-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu mareste16-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune --mareste-16)\n");
        }
        Some("mareste24-sim") => {
            // C-216 (e25-drum24): test build only: the growth of `--mareste-24` (1 = on, 0 = off; SIMULARE: the small model
            // 2 -> 4 layers, as `mareste16-sim`; only a probe takes it: `gpu proba513-sim <N>` first). On the stick:
            // `test-placa … --pasi-513 N … --zone-comune [--greutati-o-data] --mareste-24`, N at most 26000.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_GROW24.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu mareste24-sim: modelul marit la 24 (doar proba) = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu mareste24-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu mareste24-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune --mareste-24, doar intr-o proba)\n");
        }
        Some("zone-comune-sim") => {
            // P6-600 (C-210, C-205 zones): test build only: the accumulation of #513 on one set of chain zones (1 = on,
            // 0 = off); `2` = also the weights once (VITEZA nr. 4). On the stick: `test-placa … --zone-comune
            // [--greutati-o-data]`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1" | "2")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_SHARED_ZONES.store(v != "0", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_WEIGHTS_ONCE.store(v == "2", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu zone-comune-sim: zonele comune = {}, greutatile o data = {}\n", if v != "0" { "DA" } else { "NU" }, if v == "2" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu zone-comune-sim <0|1|2>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu zone-comune-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune [--greutati-o-data])\n");
        }
        Some("zone-moarte-sim") => {
            // P6-613 (C-210 R-3, PREDAREA Cyber-GPU d52979c): test build only: `dlogits` + `dwide` out of the arena on the
            // shared zones (1 = on, 0 = off); `cap` = also the f16 head over the 8-bit step (`--pas-q8-v10 --pas-q8-cap`, as
            // the board's own chain has it; after `pas-dw-sim`, which clears it). On the stick: `test-placa … --zone-comune
            // [--greutati-o-data] --fara-zone-moarte`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 || (v == "1" && args.len() == 3 && args[2] == "cap") => {
                    crate::drivers::gpu_tur::TRAIN_513_DEAD_ZONES_OUT.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    if args.len() == 3 {
                        crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                        crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    }
                    out!("gpu zone-moarte-sim: dlogits + dwide scoase din arena = {}\n", if v == "0" { "NU" } else if args.len() == 3 { "DA, cu capul f16" } else { "DA" });
                }
                _ => out!("folosire: gpu zone-moarte-sim <0|1> [cap]\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu zone-moarte-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune --fara-zone-moarte)\n");
        }
        Some("p-impaturit-sim") => {
            // P6-622 (C-210 R-8, PREDAREA Cyber-GPU b6f38fa): test build only: every layer's P zone folded and the three
            // folded attention programs in every final list (1 = on, 0 = off); the small model then has T = 128 (the fold
            // needs T a multiple of 64, at least 128). On the stick: `test-placa … --zone-comune … --p-impaturit`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_P_FOLDED.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p-impaturit-sim: P impaturit (R-8) = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu p-impaturit-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu p-impaturit-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune ... --p-impaturit)\n");
        }
        Some("fara-acc-sim") => {
            // P6-663 (C-216 E): test build only: the next long run with the accumulation adds into `g` without `acc`
            // (on the stick: `test-placa … --adunare-loturi-4 … --zone-comune … --adunare-fara-acc`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_NO_ACC.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu fara-acc-sim: adunarea fara acc = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu fara-acc-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu fara-acc-sim: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune ... --adunare-fara-acc)\n");
        }
        Some(w @ ("act-comun-sim" | "ln-comun-sim")) => {
            // P6-670 (C-216 E b, PREDAREA Cyber-GPU R-4): test build only: the next long run on the shared zones with one
            // `act` zone (`act-comun-sim`) / one `h1` `h2` pair (`ln-comun-sim`) for all layers, rebuilt on the way back
            // (1 = on, 0 = off). On the stick: `test-placa … --zone-comune … --act-comun --ln-comun`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    let act = w == "act-comun-sim";
                    let flag = if act { &crate::drivers::gpu_tur::TRAIN_513_ACT_SHARED } else { &crate::drivers::gpu_tur::TRAIN_513_LN_SHARED };
                    flag.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu {}: {} (R-4) = {}\n", w, if act { "act comun" } else { "ln comun (h1 / h2)" }, if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu {} <0|1>\n", w),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu {}: exista doar in build-ul de test (pe stick: test-placa ... --zone-comune ... --act-comun --ln-comun)\n", w);
        }
        Some("trecere513-sim") => {
            // P6-657 (C-210 note 28 Dec 14:58 (1), PF-4): test build only: the end of the patch phase of the next
            // `--faza-bucati` run moved to S seconds of the recipe's clock (0 = the recipe's end). Not bounded here, so a
            // scenario sees the change in a few steps; on the stick: `test-placa … --faza-bucati … --trecere-proba S`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).and_then(|v| v.parse::<u32>().ok()) {
                Some(n) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_PATCH_END_PROBE_S.store(n, core::sync::atomic::Ordering::SeqCst);
                    if n == 0 {
                        out!("gpu trecere513-sim: --trecere-proba = NU (capatul retetei, ca azi)\n");
                    } else {
                        out!("gpu trecere513-sim: --trecere-proba = {} s (SIMULARE)\n", n);
                    }
                }
                _ => out!("folosire: gpu trecere513-sim <0|S>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu trecere513-sim: exista doar in build-ul de test (pe stick: test-placa ... --faza-bucati ... --trecere-proba S)\n");
        }
        Some("bucati513-sim") => {
            // P6-519 step 2: test build only: #513's long run on Kronos's patch phase (K = 4; 0 = off). No row of the
            // stick sets it: on the board the phase needs Adrian's separate "da" (4 new programs).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "4")) if args.len() == 2 || (v == "4" && args.len() == 3 && args[2] == "cap") => {
                    crate::drivers::gpu_tur::TRAIN_513_PATCH_K.store(if v == "4" { 4 } else { 0 }, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PATCH_ROW.store(false, core::sync::atomic::Ordering::SeqCst);
                    // `cap`: over a `pas-dw-sim nt-plin-q8-…`, the f16 head too, as the board's own chain has it
                    // (`--pas-q8-v10 --pas-q8-cap`; `pas-dw-sim off` clears it).
                    if args.len() == 3 {
                        crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                        crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    }
                    out!("gpu bucati513-sim: faza pe bucati = {}\n", if v == "0" { "NU" } else if args.len() == 3 { "DA, K 4, cu capul f16" } else { "DA, K 4" });
                }
                // P6-519 step 4: the token run after the patch phase (and, for both, one small model with the same windows).
                Some("trecere") if args.len() == 3 && matches!(args[2], "0" | "1") => {
                    crate::drivers::gpu_tur::TRAIN_513_PHASE_CHANGE.store(args[2] == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu bucati513-sim: trecerea la simboluri din punctul fazei pe bucati = {}\n", if args[2] == "1" { "DA" } else { "NU" });
                }
                // P6-519 step 5: the row `--faza-bucati` itself: the phase comes from its checkpoint (with the f16 head, as `4 cap`).
                Some("rand") if args.len() == 2 => {
                    use core::sync::atomic::Ordering::SeqCst;
                    crate::drivers::gpu_tur::TRAIN_513_PATCH_ROW.store(true, SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(true, SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(true, SeqCst);
                    out!("gpu bucati513-sim: randul --faza-bucati = DA, cu capul f16\n");
                }
                _ => out!("folosire: gpu bucati513-sim <0|4> [cap] | trecere <0|1> | rand\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu bucati513-sim: exista doar in build-ul de test (pe placa faza pe bucati cere \"da\" separat)\n");
        }
        Some("norme513-sim") => {
            // P6-410: test build only: the group norms of #513's steps 1-10 for the next `antrenare-mini-sim vram-513…`
            // run (1 = on, 0 = off); on the stick it is `test-placa … --pasi-513 N --norme-grupuri`.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(v @ ("0" | "1")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_GROUP_NORMS.store(v == "1", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu norme513-sim: normele pe grupuri la pasii 1-10 = {}\n", if v == "1" { "DA" } else { "NU" });
                }
                _ => out!("folosire: gpu norme513-sim <0|1>\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu norme513-sim: exista doar in build-ul de test (pe stick: test-placa ... --pasi-513 N --norme-grupuri)\n");
        }
        Some("antrenare-mini-sim") => {
            // P6-164 (C-161): test build only: after the next `kronos --gpu-sim`'s texts (and every other probe that is
            // on), the whole training step of `antrenare mini` done by the board's list on the simulated board, beside the
            // oracle (on the stick only the cycle turns it on, `test-placa … --antrenare-mini`).
            // P6-198: #513's mixed step is off for every choice but `vram-513-mixt` (which turns it back on).
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_513_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
            // P6-205: one SM shared-memory step on #513's step is off for every choice but `vram-513-treapta`.
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_513_SM_STEP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
            // P6-213: the waves model's choice is off for every choice but `vram-513-mm-model`.
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_513_MM_MODEL_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
            // P6-215: a trailing `rapid` after `mixt` / `vram-513-mixt` = the mixed step on the fast `mm_tc` programs.
            #[cfg(feature = "test-gpu-sim")]
            let rapid = (3..=5).contains(&args.len()) && args[2] == "rapid" && matches!(args[1], "mixt" | "vram-513-mixt");
            // P6-216: a further `ram` after `vram-513-mixt rapid` = #513's batch and results through pinned RAM.
            #[cfg(feature = "test-gpu-sim")]
            let via_ram = rapid && args.len() >= 4 && args[3] == "ram" && args[1] == "vram-513-mixt";
            // P6-217: a further `doua` after `ram` = two batch slots (the next step prepared while the board works).
            #[cfg(feature = "test-gpu-sim")]
            let slots = via_ram && args.len() == 5 && args[4] == "doua";
            #[cfg(feature = "test-gpu-sim")]
            let via_ram = via_ram && (args.len() == 4 || slots);
            #[cfg(feature = "test-gpu-sim")]
            let rapid = rapid && (args.len() == 3 || via_ram);
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_MIXED_FAST_IN_CYCLE.store(rapid, core::sync::atomic::Ordering::SeqCst);
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_513_VIA_RAM_IN_CYCLE.store(via_ram, core::sync::atomic::Ordering::SeqCst);
            #[cfg(feature = "test-gpu-sim")]
            crate::drivers::gpu_tur::TRAIN_513_SLOTS_IN_CYCLE.store(slots, core::sync::atomic::Ordering::SeqCst);
            #[cfg(feature = "test-gpu-sim")]
            if via_ram {
                out!("gpu antrenare-mini-sim: lotul si rezultatele #513 prin RAM fixata (pack_mixed_fast_via_ram)\n");
            }
            #[cfg(feature = "test-gpu-sim")]
            if slots {
                out!("gpu antrenare-mini-sim: doua locuri de lot #513 (Plan::with_batch_slots; pasul urmator pregatit cat lucreaza placa)\n");
            }
            #[cfg(feature = "test-gpu-sim")]
            let args = if rapid { &args[..2] } else { args };
            #[cfg(feature = "test-gpu-sim")]
            if rapid {
                out!("gpu antrenare-mini-sim: inmultirile pasului mixt pe mm_tc_v4 / mm_tc_pf (pack_mixed_fast)\n");
            }
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit (SIMULARE: dupa texte, pasul intreg al lui antrenare mini facut de lista placii, langa oracol)\n");
                }
                // P6-167: `mixt` = the same, as the mixed step (every matmul on `mm_tc`).
                Some("mixt") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, pasul mixt (SIMULARE: dupa texte, pasul intreg al lui antrenare mini cu toate inmultirile pe mm_tc, langa oracol)\n");
                }
                // P6-169: `vram` = the F32 step with the resident arena (made once in VRAM).
                Some("vram") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM (SIMULARE: dupa texte, pasul intreg al lui antrenare mini cu arena facuta o data in VRAM, langa oracol)\n");
                }
                // P6-175: `vram-lipit` = the resident run without gluing, then glued (`ln_back_res` + `mm_train_gelu`).
                Some("vram-lipit") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, nelipit apoi lipit (SIMULARE: ln_back_res + mm_train_gelu, comparat bit cu bit)\n");
                }
                // P6-172: `vram-513` = the resident run, then #513's step (here on the small model: pieces + parts).
                Some("vram-513") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 (SIMULARE: pe modelul mic, arena pe bucati, pasul in parti, langa oracol)\n");
                }
                // P6-185: `vram-513-placi3` = as `vram-513`, #513's step built with `Plan::new_tiles3`.
                Some("vram-513-placi3") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe atentia pe placi gen 3 (SIMULARE: pe modelul mic, Plan::new_tiles3, langa oracol)\n");
                }
                // P6-188: `vram-513-placi3-mm` = as `vram-513-placi3`, #513's `mm_train` launches on `mm_train_tile`.
                Some("vram-513-placi3-mm") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe atentia pe placi gen 3 si inmultirile pe mm_train_tile (SIMULARE: pe modelul mic, Plan::new_tiles3 + with_mm_tile, langa oracol)\n");
                }
                // P6-189: `vram-513-placi3-mm-cs` = as `vram-513-placi3-mm`, #513's `colsum` split over rows.
                Some("vram-513-placi3-mm-cs") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3, mm_train_tile si colsum impartit (SIMULARE: pe modelul mic, Plan::new_tiles3 + with_mm_tile + with_colsum_split, langa oracol)\n");
                }
                // P6-198: `vram-513-mixt` = as `vram-513-placi3-mm-cs`, #513's mixed step (every product on `mm_tc`, S = 2^14).
                Some("vram-513-mixt") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MIXED_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul mixt #513 pe placi gen 3 si colsum impartit, toate inmultirile pe mm_tc (SIMULARE: pe modelul mic, S = 16384, langa oracol)\n");
                }
                // P6-196: `vram-513-mm-alegere` = as `vram-513-placi3-mm-cs`, #513's products on the os-416 race's pick.
                Some("vram-513-mm-alegere") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3, colsum impartit si inmultirile pe varianta aleasa de cursa os-416 (SIMULARE: pe modelul mic, Plan::new_tiles3 + with_mm_choice + with_colsum_split, langa oracol)\n");
                }
                // P6-205: `vram-513-treapta` = as `vram-513-mm-alegere`, #513's step packed with one SM shared-memory step.
                Some("vram-513-treapta") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_SM_STEP_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3, colsum impartit si inmultirile pe varianta aleasa de cursa os-416, o singura treapta a memoriei comune pe tot pasul (SIMULARE: pe modelul mic, with_mm_choice + pack_with_sm_step, langa oracol)\n");
                }
                // P6-213: `vram-513-mm-model` = as `vram-513-treapta`, the choice from the waves model at 64 KiB.
                Some("vram-513-mm-model") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_SM_STEP_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_MODEL_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3, colsum impartit, inmultirile pe alegerea modelului valurilor la 64 KiB si o singura treapta a memoriei comune pe tot pasul (SIMULARE: pe modelul mic, wave_model::predicted_choice + with_mm_choice + pack_with_sm_step, langa oracol)
");
                }
                // P6-193: `vram-513-placi3-mm-lipit` = as `vram-513-placi3-mm`, #513's step glued on the 64x64 tiles.
                Some("vram-513-placi3-mm-lipit") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3, lipit pe mm_train_tile_gelu (SIMULARE: pe modelul mic, Plan::new_tiles3 + with_fused_back + with_fused_gelu + with_mm_tile_gelu, langa oracol)\n");
                }
                // P6-190: `vram-513-cursa` = as `vram-513-placi3-mm`, then the night race of `mm_train_tile`'s variants.
                // P6-195: `vram-513-proba64` = the same, but only the witness and `mm_tv_64x64k8` on the qkv shape.
                // P6-201: `vram-513-ocupare` = the same, but the occupancy probe (10 runs, the QMD's step) on the qkv shape.
                Some(which @ ("vram-513-cursa" | "vram-513-proba64" | "vram-513-ocupare")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(which == "vram-513-proba64", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(which == "vram-513-ocupare", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    if which == "vram-513-ocupare" {
                        out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3 si mm_train_tile, apoi proba ocuparii pe forma qkv (SIMULARE: pe modelul mic, treapta memoriei comune din QMD, fata de prima rulare)\n");
                    } else if which == "vram-513-proba64" {
                        out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3 si mm_train_tile, apoi proba mm_tv_64x64k8 pe forma qkv (SIMULARE: pe modelul mic, fata de martor)\n");
                    } else {
                        out!("gpu antrenare-mini-sim: pornit, arena in VRAM, apoi pasul #513 pe placi gen 3 si mm_train_tile, apoi cursa mm (SIMULARE: pe modelul mic, variantele lui mm_train_tile fata de martor)\n");
                    }
                }
                // P6-178: `vram-ram` = the resident run with the batch through the window, then through RAM.
                Some("vram-ram") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: pornit, arena in VRAM, lotul prin fereastra apoi prin RAM (SIMULARE: comparat bit cu bit)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_MINI_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_MIXED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_VRAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TILES3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_COLSUM_SPLIT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_MM_CHOICE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_TILE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_RACE_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_PROBE_64K8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_RAM_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_MINI_FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu antrenare-mini-sim: oprit\n");
                }
                _ => out!("folosire: gpu antrenare-mini-sim on|mixt|vram|vram-lipit|vram-513|vram-513-placi3|vram-513-placi3-mm|vram-513-placi3-mm-cs|vram-513-placi3-mm-lipit|vram-513-mm-alegere|vram-513-treapta|vram-513-mm-model|vram-513-mixt|vram-513-cursa|vram-513-proba64|vram-513-ocupare|vram-ram|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu antrenare-mini-sim: exista doar in build-ul de test (pe stick il porneste doar ciclul, test-placa --antrenare-mini)\n");
        }
        Some("atentie3-sim") => {
            // P6-160 (cyber-gpu note C-157_P2n): test build only: with `gpu atentie2-sim on` too, the third generation
            // (`attn_*_3`) after the second on the same buffers (on the stick only the cycle turns it on,
            // `test-placa … --atentie-placi --atentie2 --atentie3`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE3_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie3-sim: pornita (SIMULARE: in proba atentiei pe placi, dupa lantul attn_*_2, lantul attn_*_3 pe acelasi buffer, comparat cuvant cu cuvant cu cel vechi)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE3_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie3-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie3-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie3-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --atentie-placi --atentie2 --atentie3)\n");
        }
        Some("atentie4-sim") => {
            // P6-168 (cyber-gpu note C-157_P2q): test build only: with `gpu atentie2-sim on` and `gpu atentie3-sim on`
            // too, the fourth generation (`attn_back_tile_4` new) after the third on the same buffers (on the stick only
            // the cycle turns it on, `test-placa … --atentie-placi --atentie2 --atentie3 --atentie4`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie4-sim: pornita (SIMULARE: in proba atentiei pe placi, dupa lantul attn_*_3, lantul attn_fwd_tile3 -> attn_back_tile0_3 -> attn_back_tile_4 pe acelasi buffer, comparat cuvant cu cuvant cu cel vechi)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TILE4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie4-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie4-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie4-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --atentie-placi --atentie2 --atentie3 --atentie4)\n");
        }
        Some("atentie-tc-sim") => {
            // P6-227 (cyber-gpu note C-157_P2zm): test build only: with `gpu atentie2-sim on` and `gpu atentie3-sim on`
            // too, `attn_back_tile_tc` and `attn_back_tile_tc16` after the newest chain, on the same P / dS (on the stick
            // only the cycle turns it on, `test-placa … --atentie-placi --atentie2 --atentie3 --atentie-tc`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: pornita (SIMULARE: in proba atentiei pe placi, dupa ultimul lant nou, attn_back_tile_tc si attn_back_tile_tc16 pe aceleasi P / dS, judecate cu attn_tc::judge si comparate cuvant cu cuvant)\n");
                }
                Some("on") if args.get(2).copied() == Some("v4") && args.len() == 3 => {
                    // P6-233: with v4 / v4pf after tc16
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: pornita cu v4 (SIMULARE: dupa tc16, attn_back_tile_tc16_v4 si _v4pf pe seturile aliniate, comparate cuvant cu cuvant cu tc16)\n");
                }
                Some("on") if args.get(2).copied() == Some("tc0") && args.len() == 3 => {
                    // P6-234: with attn_back_tile0_tc after the dQ / dK / dV programs
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC0_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: pornita cu tc0 (SIMULARE: dupa tc / tc16, attn_back_tile0_tc pe aceleasi P / dO / V, fata de dS-ul F32 si de attn_tc::back0_model)\n");
                }
                Some("on") if args.get(2).copied() == Some("tc0-v4") && args.len() == 3 => {
                    // P6-235: with attn_back_tile0_tc and then attn_back_tile0_tc_v4
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC0_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC0_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: pornita cu tc0-v4 (SIMULARE: dupa attn_back_tile0_tc, attn_back_tile0_tc_v4 pe seturile aliniate, comparat cuvant cu cuvant cu tc)\n");
                }
                Some("on") if matches!(args.get(2).copied(), Some("64k") | Some("v4-64k")) && args.len() == 3 => {
                    // P6-238: the tensor-core programs (and v4 / v4pf with `v4-64k`) once more at the 64 KiB step
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC_V4_IN_CYCLE.store(args.get(2).copied() == Some("v4-64k"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC_64K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: pornita cu treapta 64 KiB (SIMULARE: dupa fiecare program pe circuitele speciale, acelasi program la treapta 64 KiB, comparat cuvant cu cuvant cu rularea de azi)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_TC_64K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC0_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::ATTN_TC0_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie-tc-sim on [v4|tc0|tc0-v4|64k|v4-64k]|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie-tc-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --atentie-placi --atentie2 --atentie3 --atentie-tc)\n");
        }
        Some("atentie-fwd-tc-sim") => {
            // P6-262 (cyber-gpu note C-168_P4a): test build only: with `gpu atentie-placi-sim on`, after the tiled
            // attention probe, `attn_fwd_tc` beside `attn_fwd_tile3` (on the stick only the cycle turns it on,
            // `test-placa … --atentie-placi --atentie2 --atentie3 --atentie-fwd-tc`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_FWD_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-fwd-tc-sim: pornita (SIMULARE: dupa proba atentiei pe placi, attn_fwd_tc langa attn_fwd_tile3 pe 4 seturi mici aliniate + atentie-513-b4, judecate cu attn_fwd_tc_probe::judge)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::ATTN_FWD_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-fwd-tc-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie-fwd-tc-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie-fwd-tc-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa --atentie-placi --atentie2 --atentie3 --atentie-fwd-tc)\n");
        }
        Some("atentie-tc16-sim") => {
            // P6-231 (cyber-gpu notes C-157_P2zm step 2 / C-157_P2zp): test build only: in the next
            // `antrenare-mini-sim vram-513-mixt rapid …`, dQ / dK / dV on `attn_back_tile_tc16` (on the stick only the
            // cycle turns it on, `test-placa … --mixt-513-rapid … --atentie-tc16`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: pornita (SIMULARE: in pasul mixt rapid #513, dQ / dK / dV pe attn_back_tile_tc16)\n");
                }
                // P6-237: `on v4` = the same, with the aligned launches on `attn_back_tile_tc16_v4` (`--atentie-v4`).
                Some("on") if args.len() == 3 && args[2] == "v4" => {
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: pornita cu v4 (SIMULARE: in pasul mixt rapid #513, dQ / dK / dV pe attn_back_tile_tc16_v4 unde forma e aliniata, altfel tc16)\n");
                }
                // P6-241: `on [v4] ds` = the same, with the 12 dS launches on `attn_back_tile0_tc_v4` / `_tc` (`--atentie-ds`).
                // P6-331: a last `v5` = dS on `attn_back_tile0_tc_v5` in v4's slot (`--pas-atentie-v5`, note C-173_A1_attn0-v5).
                // P6-333: a last `v6` = dS on `attn_back_tile0_tc_v6` (no dP in memory; `--pas-atentie-v6`, note C-173_A2_attn0-v6).
                Some("on") if matches!(&args[2..], ["ds"] | ["v4", "ds"] | ["ds", "v5"] | ["v4", "ds", "v5"] | ["ds", "v6"] | ["v4", "ds", "v6"]) => {
                    let v4 = args[2] == "v4";
                    let v5 = args.last() == Some(&"v5");
                    let v6 = args.last() == Some(&"v6");
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(v4, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(v5, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(v6, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: pornita cu dS (SIMULARE: in pasul mixt rapid #513, dQ / dK / dV pe circuitele f16 si dS pe attn_back_tile0_tc_v4 unde forma e aliniata, altfel attn_back_tile0_tc)\n");
                    if v5 {
                        out!("gpu atentie-tc16-sim: dS pe attn_back_tile0_tc_v5 in locul lui v4 (SIMULARE, --pas-atentie-v5)\n");
                    }
                    if v6 {
                        out!("gpu atentie-tc16-sim: dS pe attn_back_tile0_tc_v6 in locul lui v4 (SIMULARE, --pas-atentie-v6)\n");
                    }
                }
                // P6-398: `on v4 ds [v5] f1 | h16 | f1 h16` = the D1 pair in both slots (`--pas-atentie-h16`) and / or
                // `attn_fwd_tc_f1` in `attn_fwd_tc`'s slot (`--pas-atentie-f1`; needs `gpu pas-atentie-fwd-tc-sim on`).
                Some("on") if matches!(&args[2..], ["v4", "ds", "f1"] | ["v4", "ds", "h16"] | ["v4", "ds", "f1", "h16"] | ["v4", "ds", "v5", "f1"] | ["v4", "ds", "v5", "h16"] | ["v4", "ds", "v5", "f1", "h16"]) => {
                    let v5 = args.contains(&"v5");
                    let f1 = args.contains(&"f1");
                    let h16 = args.contains(&"h16");
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(v5, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_F1_IN_CYCLE.store(f1, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_H16_IN_CYCLE.store(h16, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: pornita cu dS (SIMULARE: in pasul mixt rapid #513, dQ / dK / dV pe circuitele f16 si dS pe attn_back_tile0_tc_v4 unde forma e aliniata, altfel attn_back_tile0_tc)\n");
                    if f1 {
                        out!("gpu atentie-tc16-sim: atentia inainte pe attn_fwd_tc_f1 in locul lui attn_fwd_tc (SIMULARE, --pas-atentie-f1)\n");
                    }
                    if h16 {
                        out!("gpu atentie-tc16-sim: dS in f16 pe attn_back_tile0_tc_h16 si dQKV pe attn_back_tile_tc16_h16 (SIMULARE, --pas-atentie-h16)\n");
                    }
                }
                // P6-405: `on v4 ds [v5] fa` = the step's attention on FlashAttention F7 (`--pas-atentie-fa`; needs
                // `gpu pas-atentie-fwd-tc-sim on` and the 8-bit step, as the line; the small model then has T = 64).
                Some("on") if matches!(&args[2..], ["v4", "ds", "fa"] | ["v4", "ds", "v5", "fa"]) => {
                    let v5 = args.contains(&"v5");
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(v5, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_F1_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_H16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_FA_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: pornita cu dS (SIMULARE: in pasul mixt rapid #513, dQ / dK / dV pe circuitele f16 si dS pe attn_back_tile0_tc_v4 unde forma e aliniata, altfel attn_back_tile0_tc)\n");
                    out!("gpu atentie-tc16-sim: atentia pe FlashAttention F7 (attn_fwd_fa, attn_dsum, attn_back_kv_fa, attn_back_tile_tc16_h16_dq; SIMULARE, --pas-atentie-fa, modelul mic cu T = 64)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V4_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_DS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_FA_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_F1_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_H16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_TC16_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu atentie-tc16-sim: oprita\n");
                }
                _ => out!("folosire: gpu atentie-tc16-sim on [v4] [ds [v5|v6]] | on v4 ds [v5] [f1] [h16] | on v4 ds [v5] fa | off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu atentie-tc16-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --mixt-513-rapid --atentie-tc16)\n");
        }
        Some("pas-v8-garda-sim") => {
            // P6-264 (cyber-gpu note C-168_P3e): test build only, with `pas-v8-sim on`: the long-sum guard.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8_LONG_K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8-garda-sim: pornita (SIMULARE: in pasul mixt rapid #513, cu --pas-v8, produsele cu suma k >= 8 192 inapoi pe mm_tc_v7)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8_LONG_K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8-garda-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v8-garda-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v8-garda-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v8 ...)\n");
        }
        Some("pas-atentie-fwd-tc-sim") => {
            // P6-265 (cyber-gpu note C-168_P4b): test build only, with `pas-v8-sim on`: `attn_fwd_tc` in the step.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_FWD_TC_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-atentie-fwd-tc-sim: pornita (SIMULARE: in pasul mixt rapid #513, cu --pas-v8, atentia inainte aliniata pe attn_fwd_tc)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_ATTN_FWD_TC_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-atentie-fwd-tc-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-atentie-fwd-tc-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-atentie-fwd-tc-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v8 ...)\n");
        }
        Some("pas-v8r-sim") => {
            // P6-269 (cyber-gpu note C-168_P3g): test build only, with `pas-v8-sim on`: `mm_tc_v8r` where the rule picks v8.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8R_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8r-sim: pornita (SIMULARE: in pasul mixt rapid #513, cu --pas-v8, mm_tc_v8r unde regula alege mm_tc_v8)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8R_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8r-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v8r-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v8r-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v8 ... --pas-v8r)\n");
        }
        Some("pas-coada-pf-sim") => {
            // P6-273 (cyber-gpu note C-168_P5e): test build only, with `pas-gelu-lipit-sim on`: the `_pf` programs in the
            // `_gelu` slots (and, with `pas-rezidual-inainte-sim on`, in the `_res` slots).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_TAIL_PF_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-coada-pf-sim: pornita (SIMULARE: in pasul mixt rapid #513, peste --pas-gelu-lipit, programele _pf in locurile _gelu / _res)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_TAIL_PF_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-coada-pf-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-coada-pf-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-coada-pf-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-gelu-lipit ... --pas-coada-pf)\n");
        }
        Some("pas-treapta-sim") => {
            // P6-280 (cyber-gpu note C-168_P3m): test build only, with `pas-v9-sim on` and `pas-100k-sim on`: the
            // shared-memory step per launch (`pack_mixed_fast_attn14_tiered`); `lat` also the wide `mm_tc_v9_nt` on the head.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(w @ ("lat" | "ingust")) if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TIER_WIDE_NT_IN_CYCLE.store(w == "lat", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-treapta-sim: pornita {} (SIMULARE: treapta memoriei comune pe lansare, 100 KiB doar pe lansarile v9, peste --pas-100k)\n", if w == "lat" { "cu capul lat" } else { "fara capul lat" });
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_TIER_WIDE_NT_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-treapta-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-treapta-sim lat|ingust|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-treapta-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v9 --pas-100k --pas-treapta)\n");
        }
        Some("pas-dw-sim") => {
            // P6-281 (cyber-gpu note C-168_P3n): test build only, with `pas-treapta-sim lat`: dW on `mm_tc_v9n_tn`;
            // `lat` also the wide `mm_tc_v9_tn` on the head's dW (`V9TierWide { wide_tn: true }`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some(w @ ("v9" | "lat" | "plin" | "nt-plin" | "nt-plin-v10" | "nt-plin-v10-cap" | "nt-plin-v10-cap-dw" | "nt-plin-v10-cap-x16" | "nt-plin-v10-opt" | "nt-plin-v10-cap-x16-opt" | "nt-plin-v10-cap-x16-o16-opt" | "nt-plin-v10-cap-x16-o16-r-opt" | "nt-plin-v10-opt2" | "nt-plin-v10-cap-x16-o16-r-opt2" | "nt-plin-v10-cap-x16-o16-r3-opt2" | "nt-plin-q8" | "nt-plin-q8-v2" | "nt-plin-q8-v3" | "nt-plin-q8-rcm" | "nt-plin-q8-rcm-dy" | "nt-plin-q8-rcm-dy-pf" | "nt-plin-q8-wq-pf" | "nt-plin-q8-wqa-pf" | "nt-plin-q8-wqa-cst-pf" | "nt-plin-q8-wqa-cst-csw-lns-pf" | "nt-plin-q8-wqa-cst-csw-lns-pp" | "nt-plin-q8-wqa-cst-wsu" | "nt-plin-q8-wqa-cst-wsf" | "nt-plin-q8-wqa-cst-rw" | "nt-plin-q8-wqa-cst-pmax" | "nt-plin-q8-wqa-cst-pmax2" | "nt-plin-q8-v10" | "nt-plin-q8-v10-cap")) if args.len() == 2 => {
                    // P6-308: `nt-plin-v10-cap` = `nt-plin-v10` + the head's backward on v10 (note C-168_V10_F4c_cap);
                    // `-dw` only cap-dW.
                    // P6-302: `nt-plin-q8-v10` = `nt-plin-q8` + the head on v10 (note C-169_S4e).
                    // P6-301: `nt-plin-q8` = `nt-plin` + the 8-bit step (note C-169_S4d); `-v2` with `q8_cols_t_v2`.
                    // P6-293: `nt-plin-v10` = `nt-plin` + v10 F3b (the 13 `_nt` on `mm_tc_v10*`; note C-168_V10_F3b).
                    // P6-285: `nt-plin` = `lat` + P3p (`_nt` after filling, dW on the old rule; note C-168_P3p).
                    // P6-282: `plin` = `lat` + the "after filling" wave rule (note C-168_P3o).
                    crate::drivers::gpu_tur::TRAIN_513_DW_V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_DW_WIDE_IN_CYCLE.store(w != "v9", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_DW_FILLED_IN_CYCLE.store(w == "plin", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_NT_FILLED_IN_CYCLE.store(w.starts_with("nt-plin"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_V10_IN_CYCLE.store(w.starts_with("nt-plin-v10"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_IN_CYCLE.store(w.starts_with("nt-plin-v10-cap"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_V10_CAP_DW_ONLY_IN_CYCLE.store(w == "nt-plin-v10-cap-dw", core::sync::atomic::Ordering::SeqCst);
                    // P6-309: `-x16` = + eroarea on xent_h16 (note C-168_V10_F4d_xent-h16); `-opt` = + opt:pas on
                    // opt_step_h16, the weight copies at start-up (note C-168_V10_F3d_opt-h16).
                    crate::drivers::gpu_tur::TRAIN_513_V10_X16_IN_CYCLE.store(w.starts_with("nt-plin-v10-cap-x16"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_IN_CYCLE.store(w.starts_with("nt-plin-v10") && (w.ends_with("-opt") || w.ends_with("-opt2")), core::sync::atomic::Ordering::SeqCst);
                    // P6-318: `-opt2` = `-opt` with opt_step_h16_v2 (note C-168_V10_F3e_opt-h16-v2).
                    crate::drivers::gpu_tur::TRAIN_513_V10_OPT_V2_IN_CYCLE.store(w.starts_with("nt-plin-v10") && w.ends_with("-opt2"), core::sync::atomic::Ordering::SeqCst);
                    // P6-310: `-o16` = + eroarea on xent_o16 (note C-168_V10_F4e_xent-o16).
                    crate::drivers::gpu_tur::TRAIN_513_V10_O16_IN_CYCLE.store(w.contains("-o16"), core::sync::atomic::Ordering::SeqCst);
                    // P6-315: `-r` = + eroarea on xent_r (note C-168_V10_F4f_xent-r).
                    crate::drivers::gpu_tur::TRAIN_513_V10_XR_IN_CYCLE.store(w.contains("-o16-r-"), core::sync::atomic::Ordering::SeqCst);
                    // P6-323: `-r3` = + eroarea on xent_r3 in place of xent_r (note C-168_V10_F4h_xent-r3).
                    crate::drivers::gpu_tur::TRAIN_513_V10_XR3_IN_CYCLE.store(w.contains("-o16-r3-"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_IN_CYCLE.store(w.starts_with("nt-plin-q8"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_V2_IN_CYCLE.store(w == "nt-plin-q8-v2", core::sync::atomic::Ordering::SeqCst);
                    // P6-317: `nt-plin-q8-v3` = `nt-plin-q8` with `q8_cols_t_v3` (note C-169_S2c_q8-cols-t-v3).
                    // P6-320: `nt-plin-q8-rcm` = `nt-plin-q8-v3` with the weight copies on `q8_rows_cm` (note C-169_S5B).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_V3_IN_CYCLE.store(w == "nt-plin-q8-v3" || w.starts_with("nt-plin-q8-rcm") || w == "nt-plin-q8-wq-pf" || w.starts_with("nt-plin-q8-wqa"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_RCM_IN_CYCLE.store(w.starts_with("nt-plin-q8-rcm"), core::sync::atomic::Ordering::SeqCst);
                    // P6-326: `nt-plin-q8-rcm-dy` = `nt-plin-q8-rcm` with dY read once (note C-169_S6_q8-dy-cm).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_DY_IN_CYCLE.store(w.starts_with("nt-plin-q8-rcm-dy"), core::sync::atomic::Ordering::SeqCst);
                    // P6-327: `nt-plin-q8-rcm-dy-pf` = `nt-plin-q8-rcm-dy` with the `_pf` products (note C-169_S7_mm-s8-pf).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PF_IN_CYCLE.store(w == "nt-plin-q8-rcm-dy-pf" || w == "nt-plin-q8-wq-pf" || (w.starts_with("nt-plin-q8-wqa") && !w.ends_with("-pp") && !w.ends_with("-wsu") && !w.ends_with("-wsf") && !w.ends_with("-rw") && !w.ends_with("-pmax") && !w.ends_with("-pmax2")), core::sync::atomic::Ordering::SeqCst);
                    // P6-329: `nt-plin-q8-wq-pf` = `nt-plin-q8-v3` with the weight copies in 3 launches (`q8_wq`) and the
                    // `_pf` products (note C-173_1b_q8-wq).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_WQ_IN_CYCLE.store(w == "nt-plin-q8-wq-pf" || w.starts_with("nt-plin-q8-wqa"), core::sync::atomic::Ordering::SeqCst);
                    // P6-334: `nt-plin-q8-wqa-pf` = `nt-plin-q8-wq-pf` with dY and X of the dX / dW pairs on `q8_wq` too
                    // (note C-173_1a_q8-wqa).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_WQA_IN_CYCLE.store(w.starts_with("nt-plin-q8-wqa"), core::sync::atomic::Ordering::SeqCst);
                    // P6-335: `nt-plin-q8-wqa-cst-pf` = `nt-plin-q8-wqa-pf` with the column sums' second pass in one
                    // `colsum_tab` launch (note C-173_1a2_q8-cst).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_CST_IN_CYCLE.store(w.starts_with("nt-plin-q8-wqa-cst"), core::sync::atomic::Ordering::SeqCst);
                    // P6-337: `nt-plin-q8-wqa-cst-csw-lns-pf` = `nt-plin-q8-wqa-cst-pf` with the pairs' bias sums in
                    // `q8_wmax_cs` and the LayerNorm sums on `ln_back_res_cs` (notes C-169_S65_q8-csw, C-169_S67_q8-lns).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_CSW_IN_CYCLE.store(w.starts_with("nt-plin-q8-wqa-cst-csw-lns"), core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_LNS_IN_CYCLE.store(w.starts_with("nt-plin-q8-wqa-cst-csw-lns"), core::sync::atomic::Ordering::SeqCst);
                    // P6-340: `nt-plin-q8-wqa-cst-csw-lns-pp` = the same without `-pf`, the plain `_rs` products on the
                    // persistent `mm_s8_v9n_nt_rs_pp` (note C-169_S70_mm-s8-pp, `finish_pp` last).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PP_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-csw-lns-pp", core::sync::atomic::Ordering::SeqCst);
                    // P6-342: `nt-plin-q8-wqa-cst-wsu` / `-wsf` = `nt-plin-q8-wqa-cst-pf` without `-pf`, the scales on
                    // `q8_wscale_u` / inside `q8_wmax_sc` (notes C-169_S72_q8-wsu / -wsf, the last rewrite).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_WSU_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-wsu", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_WSF_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-wsf", core::sync::atomic::Ordering::SeqCst);
                    // P6-343: `nt-plin-q8-wqa-cst-rw` = `nt-plin-q8-wqa-cst-pf` without `-pf`, `ln_fwd_q8` / `q8_rows` on the
                    // one-warp-per-row `ln_fwd_q8_w` / `q8_rows_w` (note C-169_S75_q8-rw, `finish_rows_w` last).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_RW_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-rw", core::sync::atomic::Ordering::SeqCst);
                    // P6-345: `nt-plin-q8-wqa-cst-pmax` = `nt-plin-q8-wqa-cst-pf` without `-pf`, the pairs' producers on
                    // their `_pm` twins and the pairs on the new tables (note C-169_S77_q8-pmax, `finish_pmax`).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-pmax", core::sync::atomic::Ordering::SeqCst);
                    // P6-346: `nt-plin-q8-wqa-cst-pmax2` = `nt-plin-q8-wqa-cst-pmax` + the attention producers on their `_pm`
                    // twins (note C-169_S81_q8-pmax2, `finish_pmax_attn`).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX2_IN_CYCLE.store(w == "nt-plin-q8-wqa-cst-pmax2", core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(w.starts_with("nt-plin-q8-v10"), core::sync::atomic::Ordering::SeqCst);
                    // P6-316: `nt-plin-q8-v10-cap` = + the f16 head over the 8-bit step (note C-169_F4q_pas-q8-cap-f16).
                    crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(w == "nt-plin-q8-v10-cap", core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-dw-sim: pornita {} (SIMULARE: dW pe mm_tc_v9n_tn, peste --pas-treapta)\n", match w { "nt-plin-v10-opt" => "cu P3p + v10 F3b + opt:pas pe opt_step_h16 (copiile greutatilor la pornire)", "nt-plin-v10-cap-x16" => "cu P3p + v10 F3b + capul inapoi pe v10 + eroarea pe xent_h16", "nt-plin-v10-cap-x16-opt" => "cu P3p + v10 F3b + capul pe v10 + xent_h16 + opt_step_h16", "nt-plin-v10-cap-x16-o16-opt" => "cu P3p + v10 F3b + capul pe v10 + xent_h16 + xent_o16 + opt_step_h16", "nt-plin-v10-cap-x16-o16-r-opt" => "cu P3p + v10 F3b + capul pe v10 + xent_h16 + xent_o16 + xent_r + opt_step_h16", "nt-plin-v10-opt2" => "cu P3p + v10 F3b + opt:pas pe opt_step_h16_v2 (copiile greutatilor la pornire)", "nt-plin-v10-cap-x16-o16-r-opt2" => "cu P3p + v10 F3b + capul pe v10 + xent_h16 + xent_o16 + xent_r + opt_step_h16_v2", "nt-plin-v10-cap-x16-o16-r3-opt2" => "cu P3p + v10 F3b + capul pe v10 + xent_h16 + xent_o16 + xent_r3 + opt_step_h16_v2", "nt-plin-v10-cap" => "cu P3p + v10 F3b + capul inapoi pe v10 (dW + dX)", "nt-plin-v10-cap-dw" => "cu P3p + v10 F3b + dW-ul capului pe v10", "nt-plin-q8-v10" => "cu P3p + pasul pe 8 biti + capul pe v10", "nt-plin-q8-v10-cap" => "cu P3p + pasul pe 8 biti + capul pe v10 + capul inapoi si eroarea pe f16 (F4q)", "nt-plin-q8-v2" => "cu P3p + pasul pe 8 biti, q8_cols_t_v2", "nt-plin-q8-v3" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3", "nt-plin-q8-rcm" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor pe q8_rows_cm", "nt-plin-q8-rcm-dy" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor si dY pe q8_rows_cm", "nt-plin-q8-rcm-dy-pf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor si dY pe q8_rows_cm + inmultirile _pf", "nt-plin-q8-wq-pf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + inmultirile _pf", "nt-plin-q8-wqa-pf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + inmultirile _pf", "nt-plin-q8-wqa-cst-pf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + inmultirile _pf", "nt-plin-q8-wqa-cst-csw-lns-pf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + sumele bias in q8_wmax_cs + sumele LayerNorm pe ln_back_res_cs + inmultirile _pf", "nt-plin-q8-wqa-cst-csw-lns-pp" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + sumele bias in q8_wmax_cs + sumele LayerNorm pe ln_back_res_cs + inmultirile pe programul persistent mm_s8_v9n_nt_rs_pp", "nt-plin-q8-wqa-cst-wsu" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + scarile pe q8_wscale_u", "nt-plin-q8-wqa-cst-wsf" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + scarile facute de q8_wmax_sc", "nt-plin-q8-wqa-cst-rw" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + ln_fwd_q8_w si q8_rows_w (un warp pe rand)", "nt-plin-q8-wqa-cst-pmax" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + maximele perechilor facute de producatori (_gelu_pm / _geluf_pm, q8_wscale_g)", "nt-plin-q8-wqa-cst-pmax2" => "cu P3p + pasul pe 8 biti, q8_cols_t_v3 + copiile greutatilor in 3 lansari (q8_wq) + perechile dX / dW pe q8_wq + sumele pe coloane pe colsum_tab + maximele perechilor facute de producatori si de atentie (_gelu_pm / _geluf_pm, attn_fwd_tc_pm / attn_back_tile_tc16_v4_pm, q8_wscale_g)", "nt-plin-q8" => "cu P3p + pasul pe 8 biti (cele 48 Linear pe int8)", "nt-plin-v10" => "cu P3p + v10 (cele 13 _nt pe mm_tc_v10*)", "nt-plin" => "cu P3p (_nt dupa umplere, dW vechi)", "plin" => "cu regula dupa umplere", "lat" => "cu dW-ul capului lat", _ => "fara dW lat" });
                }
                Some("off") if args.len() == 2 => {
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
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_PMAX2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::TRAIN_513_Q8_CAP_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-dw-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-dw-sim v9|lat|plin|nt-plin|nt-plin-v10|nt-plin-v10-cap|nt-plin-v10-cap-dw|nt-plin-v10-cap-x16|nt-plin-v10-opt|nt-plin-v10-cap-x16-opt|nt-plin-v10-cap-x16-o16-opt|nt-plin-v10-cap-x16-o16-r-opt|nt-plin-v10-opt2|nt-plin-v10-cap-x16-o16-r-opt2|nt-plin-v10-cap-x16-o16-r3-opt2|nt-plin-q8|nt-plin-q8-v2|nt-plin-q8-v3|nt-plin-q8-rcm|nt-plin-q8-rcm-dy|nt-plin-q8-rcm-dy-pf|nt-plin-q8-wq-pf|nt-plin-q8-wqa-pf|nt-plin-q8-wqa-cst-pf|nt-plin-q8-wqa-cst-csw-lns-pf|nt-plin-q8-wqa-cst-csw-lns-pp|nt-plin-q8-wqa-cst-wsu|nt-plin-q8-wqa-cst-wsf|nt-plin-q8-wqa-cst-rw|nt-plin-q8-wqa-cst-pmax|nt-plin-q8-wqa-cst-pmax2|nt-plin-q8-v10|nt-plin-q8-v10-cap|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-dw-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-treapta --pas-dw-lat / --pas-v9-plin / --pas-v9-nt-plin [--pas-v10 [--pas-v10-cap [--pas-v10-cap-x16 [--pas-v10-cap-o16 [--pas-v10-cap-r | --pas-v10-cap-r3]]] | --pas-v10-cap-dw | --pas-v10-fara-cap] [--pas-v10-opt | --pas-v10-opt2] | --pas-q8 [--pas-q8-v2 [--pas-q8-fara-v10] | --pas-q8-v1] [--pas-q8-v10 [--pas-q8-cap | --pas-q8-fara-cap]]]; capul f16 si -v2 implicite, P6-313; -v10 implicit, P6-316; -cap implicit, P6-319)\n");
        }
        Some("pas-100k-sim") => {
            // P6-278 (cyber-gpu note C-168_P3k): test build only, with `pas-rezidual-inainte-sim on`: the whole fast mixed
            // step at the 100 KiB shared-memory step (`pack_mixed_fast_attn14_ga10x`; with `pas-v9-sim on`, v9n_nn / _nt).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_STEP_100K_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-100k-sim: pornita (SIMULARE: pasul mixt rapid #513 intreg la treapta de 100 KiB, peste --pas-rezidual-inainte-lipit)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_STEP_100K_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-100k-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-100k-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-100k-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-rezidual-inainte-lipit ... --pas-100k)\n");
        }
        Some("pas-v9-sim") => {
            // P6-275 (cyber-gpu note C-168_P3i): test build only, with `pas-v8-sim on`: the three `mm_tc_v9n` programs
            // where the wave rule picks `mm_tc_v8n` (`pack_mixed_fast_attn14`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V9_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v9-sim: pornita (SIMULARE: in pasul mixt rapid #513, peste --pas-v8, mm_tc_v9n unde regula alege mm_tc_v8n)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V9_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v9-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v9-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v9-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-rezidual-inainte-lipit ... --pas-v9)\n");
        }
        Some("pas-rezidual-inainte-sim") => {
            // P6-272 (cyber-gpu note C-168_P5d): test build only, with `pas-gelu-lipit-sim on`: the forward residual glued
            // into the tail of "out" / "proj" (`mm_tc_v7_res` / `mm_tc_v8_res` / `mm_tc_v8n_res` / `mm_tc_v8r_res`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_RES_FWD_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-rezidual-inainte-sim: pornita (SIMULARE: in pasul mixt rapid #513, peste --pas-gelu-lipit, out / proj aduna si reziduul pe mm_tc_*_res)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_RES_FWD_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-rezidual-inainte-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-rezidual-inainte-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-rezidual-inainte-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-gelu-lipit ... --pas-rezidual-inainte-lipit)\n");
        }
        Some("pas-gelu-inainte-sim") => {
            // P6-271 (cyber-gpu note C-168_P5c): test build only, with `pas-gelu-lipit-sim on`: GELU's forward glued into
            // the tail of "fc" (`mm_tc_v7_geluf` / `mm_tc_v8_geluf` / `mm_tc_v8n_geluf`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FWD_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-gelu-inainte-sim: pornita (SIMULARE: in pasul mixt rapid #513, peste --pas-gelu-lipit, fc scrie si GELU inainte pe mm_tc_*_geluf)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FWD_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-gelu-inainte-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-gelu-inainte-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-gelu-inainte-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-gelu-lipit ... --pas-gelu-inainte-lipit)\n");
        }
        Some("pas-gelu-lipit-sim") => {
            // P6-268 (cyber-gpu note C-168_P5b): test build only, with `pas-rezidual-lipit-sim on`: GELU' glued into the
            // fast products' tail (`mm_tc_v7_gelu` / `mm_tc_v8_gelu` / `mm_tc_v8n_gelu`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FAST_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-gelu-lipit-sim: pornita (SIMULARE: in pasul mixt rapid #513, peste rezidual lipit, GELU' in coada lui mm_tc_v7 / v8 / v8n)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_GELU_FAST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-gelu-lipit-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-gelu-lipit-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-gelu-lipit-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-rezidual-lipit --pas-gelu-lipit)\n");
        }
        Some("pas-rezidual-lipit-sim") => {
            // P6-266 (cyber-gpu note C-168_P5a): test build only, with `pas-v8-sim on`: `ln_back_res` in the fast step.
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_BACK_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-rezidual-lipit-sim: pornita (SIMULARE: in pasul mixt rapid #513, cu --pas-v8, ln_back_res in locul lui ln_back + vadd)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_FUSED_BACK_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-rezidual-lipit-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-rezidual-lipit-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-rezidual-lipit-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v8 ...)\n");
        }
        Some("pas-v8-sim") => {
            // P6-259 (cyber-gpu note C-168_P3b): test build only: with `pas-v5/v6/v7-sim on`, the aligned products on
            // the program `mm_tc_v8::pick` gives (v7 / v8 / v8n; on the stick only the cycle, `test-placa … --pas-v7 --pas-v8`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8-sim: pornita (SIMULARE: in pasul mixt rapid #513, inmultirile aliniate pe mm_tc_v7 / mm_tc_v8 / mm_tc_v8n, alese pe forma)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v8-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v8-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v8-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v7 --pas-v8)\n");
        }
        Some("pas-v7-sim") => {
            // P6-254 (cyber-gpu note C-157_P2zzr): test build only: with `pas-v5-sim on` and `pas-v6-sim on`, the aligned
            // products on `mm_tc_v7` first (on the stick only the cycle turns it on, `test-placa … --pas-v6 --pas-v7`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V7_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v7-sim: pornita (SIMULARE: in pasul mixt rapid #513, inmultirile aliniate intai pe mm_tc_v7)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V7_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v7-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v7-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v7-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v6 --pas-v7)\n");
        }
        Some("pas-v6-sim") => {
            // P6-247 (cyber-gpu note C-157_P2zzh): test build only: with `pas-v5-sim on`, the aligned products on
            // `mm_tc_v6` first (on the stick only the cycle turns it on, `test-placa … --pas-v5 --pas-v6`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V6_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v6-sim: pornita (SIMULARE: in pasul mixt rapid #513, inmultirile aliniate intai pe mm_tc_v6)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V6_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v6-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v6-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v6-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-v5 --pas-v6)\n");
        }
        Some("pas-adunare-sim") => {
            // P6-366 (C-170 G3 b, cyber-gpu note C-170_G3_adunarea-cu-capul-v10): test build only: in the next
            // `antrenare-mini-sim vram-513-mixt rapid ram doua` over `pas-dw-sim nt-plin-q8-…`, every step an N = 2 step on
            // the same batch twice (on the stick only the cycle turns it on, `test-placa … --pas-q8 … --pas-q8-adunare-2`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_Q8_ACCUM2_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-adunare-sim: pornita (SIMULARE: in pasul #513 pe 8 biti, fiecare pas = 2 micro-loturi pe acelasi lot, lantul A pe g = acc + lantul G + vadd + optimizatorul pe S x 2)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_Q8_ACCUM2_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-adunare-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-adunare-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-adunare-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --pas-q8 ... --pas-q8-adunare-2)\n");
        }
        Some("pas-v5-sim") => {
            // P6-245 (cyber-gpu note C-157_P2zzf): test build only: in the next `antrenare-mini-sim vram-513-mixt rapid …`
            // with `atentie-tc16-sim on …`, the aligned products on `mm_tc_v5` (on the stick only the cycle turns it on,
            // `test-placa … --atentie-tc16 … --pas-v5`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V5_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v5-sim: pornita (SIMULARE: in pasul mixt rapid #513, inmultirile aliniate pe mm_tc_v5)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::TRAIN_513_MM_V5_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-v5-sim: oprita\n");
                }
                _ => out!("folosire: gpu pas-v5-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-v5-sim: exista doar in build-ul de test (pe stick o porneste doar ciclul, test-placa ... --atentie-tc16 ... --pas-v5)\n");
        }
        Some("pas-aur-sim") => {
            // P6-136 (C-161 point 4): test build only: the small golden step (10 steps of sgd and of adamw_513) after
            // the next `kronos --gpu-sim`'s texts (in the stick's system only the cycle turns it on, `test-placa … --pas-aur`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::GOLDEN_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-aur-sim: pornit (SIMULARE: dupa texte, pasul de aur mic de 10 ori pe sgd si pe adamw_513)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::GOLDEN_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu pas-aur-sim: oprit\n");
                }
                _ => out!("folosire: gpu pas-aur-sim on|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu pas-aur-sim: exista doar in build-ul de test (pe stick pasul de aur il porneste doar ciclul, test-placa --pas-aur)\n");
        }
        Some("p8-sim") => {
            // P6-117 (C-161 point 2): test build only: P8 (`mma16_f16`, 6 sets) after the next `kronos --gpu-sim`'s texts
            // (in the stick's system only the cycle turns it on, with `test-placa … --p8`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::P8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p8-sim: pornita (SIMULARE: dupa texte, mma16_f16 de 6 ori, judecat pe procesor)\n");
                }
                // P6-200: `s8` = P8, then the int8 probe `mma16_s8` (11 sets, bit for bit).
                Some("s8") if args.len() == 2 => {
                    crate::drivers::gpu_tur::P8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::P8_S8_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p8-sim: pornita cu mma16_s8 (SIMULARE: dupa texte, mma16_f16 de 6 ori, apoi mma16_s8 de 11 ori, judecat pe procesor)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::P8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::P8_S8_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu p8-sim: oprita\n");
                }
                _ => out!("folosire: gpu p8-sim on|s8|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu p8-sim: exista doar in build-ul de test (pe stick P8 il porneste doar ciclul, test-placa --p8)\n");
        }
        Some("lipit-sim") => {
            // P6-110 (C-155 point 1): test build only: P3's comparison (plain list, then glued) for the next
            // `kronos --gpu-sim` (in the stick's system only the cycle turns it on, with `test-placa … --lipit`).
            #[cfg(feature = "test-gpu-sim")]
            match args.get(1).copied() {
                Some("on") if args.len() == 2 => {
                    crate::drivers::gpu_tur::FUSED_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: pornita (SIMULARE: textul de doua ori, lista simpla apoi cea lipita)\n");
                }
                Some("singur") if args.len() == 2 => {
                    // P6-112: the glued list alone, as the cycle's default.
                    crate::drivers::gpu_tur::FUSED_ONLY_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: singura (SIMULARE: doar lista lipita, ca implicit in ciclu)\n");
                }
                Some("ln") if args.len() == 2 => {
                    // P6-114 (C-155 point 2): the glued list with the old LayerNorm, then with the new one, compared.
                    crate::drivers::gpu_tur::LN_NEW_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: ln nou (SIMULARE: textul de doua ori, lista lipita cu LayerNorm vechi apoi cu layernorm256)\n");
                }
                Some("ln-singur") if args.len() == 2 => {
                    // P6-120: the new LayerNorm alone, as the cycle's default from os-336 on.
                    crate::drivers::gpu_tur::LN_ONLY_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: ln singur (SIMULARE: doar lista lipita cu layernorm256, ca implicit in ciclu)\n");
                }
                Some("sferturi") if args.len() == 2 => {
                    // P6-124 (C-155 point 4): the glued list, then the glued list on quarters (`Fused32`), compared.
                    crate::drivers::gpu_tur::QUARTERS_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: sferturi (SIMULARE: textul de doua ori, lista lipita apoi lista lipita pe sferturi, q8_fused32)\n");
                }
                Some("ln-32") if args.len() == 2 => {
                    // P6-128 (C-157 point 2): `lipita-ln`, then `lipita-ln-32` (every product on quarters), compared.
                    crate::drivers::gpu_tur::LN32_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: ln-32 (SIMULARE: textul de doua ori, lipita-ln apoi lipita-ln-32, toate inmultirile pe sferturi)\n");
                }
                Some("ln-32-singur") if args.len() == 2 => {
                    // P6-135 (note C-157_P2i): `lipita-ln-32` alone, as the cycle's default from this Release on.
                    crate::drivers::gpu_tur::LN32_ONLY_IN_CYCLE.store(true, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: ln-32 singur (SIMULARE: doar lipita-ln-32, toate inmultirile pe sferturi, ca implicit in ciclu)\n");
                }
                Some("off") if args.len() == 2 => {
                    crate::drivers::gpu_tur::LN32_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::LN32_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::FUSED_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::LN_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::FUSED_ONLY_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::LN_NEW_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    crate::drivers::gpu_tur::QUARTERS_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
                    out!("gpu lipit-sim: oprita\n");
                }
                _ => out!("folosire: gpu lipit-sim on|singur|ln|ln-singur|sferturi|ln-32|ln-32-singur|off\n"),
            }
            #[cfg(not(feature = "test-gpu-sim"))]
            out!("gpu lipit-sim: exista doar in build-ul de test (pe stick lista lipita o porneste doar ciclul, test-placa --lipit)\n");
        }
        Some("stare") => {
            // P6-105 (C-152 point 5): the last dashboard read at the end of a chain; the board is not touched.
            if let Some(bad) = args[1..].first() {
                out!("gpu stare: optiune necunoscuta: {} (folosire: gpu stare)\n", bad);
                return;
            }
            for l in crate::drivers::gpu_tur::dashboard_status() {
                out!("{}\n", l);
            }
        }
        Some("plan") => {
            for l in crate::drivers::gpu::PLAN {
                out!("{}\n", l);
            }
        }
        Some(other) => out!("gpu: necunoscut: {} (folosire: gpu identifica | gpu gfw | gpu vbios [--detalii] | gpu fwsec | gpu firmware | gpu pregatire-i6 | gpu i6 --scrie | gpu tur [--trezire] | gpu lant [--varianta N] [--i9 c125|c133|c135] | gpu variante | gpu recupereaza | gpu stare | gpu plan)\n", other),
    }
}

/// P6-42 (C-55): `gpu lant [--sim] [--eroare]` — the window steps in a chain. Asks for `DA` before anything; refused by
/// the automatic loop (shell/auto.rs). Writes only in the test-stick build; elsewhere the chain runs read only.
fn lant(rest: &[&str]) {
    // P6-78 (C-108): `--varianta N` picks one of Cyber-GPU's numbered I8 variants (`gpu variante`); checked here,
    // before the warning and the `DA`, so a wrong number writes nothing.
    let mut variant: Option<u8> = None;
    // P6-91 (C-125): `--i9 c125` = Cyber-GPU's new I9 try (V2 + V3), off by default; checked here, before the `DA`.
    let mut i9: Option<crate::drivers::gpu_golden::I9Choice> = None;
    let mut opts: Vec<&str> = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if *a == "--varianta" {
            let n = it.next().and_then(|v| v.parse::<u8>().ok());
            match n.filter(|n| nvidia_ga104::gsp::variants::get(*n).is_some()) {
                Some(n) if variant.is_none() => variant = Some(n),
                _ => {
                    out!(
                        "gpu lant: --varianta cere un numar din `gpu variante` (1-{}); nimic scris in placa\n",
                        nvidia_ga104::gsp::variants::list().len()
                    );
                    return;
                }
            }
        } else if *a == "--i9" {
            match it.next().and_then(|v| crate::drivers::gpu_golden::i9_option(v)) {
                Some(o) if i9.is_none() => i9 = Some(o),
                _ => {
                    out!("gpu lant: --i9 cere c125 (varianta C-125), c133 (varianta C-133), c135 (varianta C-135) sau os302 (implicita); nimic scris in placa\n");
                    return;
                }
            }
        } else {
            opts.push(a);
        }
    }
    let i9 = i9.unwrap_or_default();
    let rest = &opts[..];
    if let Some(bad) = rest.iter().find(|a| !matches!(**a, "--sim" | "--eroare" | "--doar-citire" | "--date-vechi" | "--flr-proba" | "--ciclu-viteza" | "--ciclu-viteza-refuz" | "--tablou" | "--tablou-refuz" | "--tablou-viteza" | "--viteza-1800")) {
        out!("gpu lant: optiune necunoscuta: {} (folosire: gpu lant [--varianta N] [--i9 c125|c133|c135] [--flr-proba] [--tablou])\n", bad);
        return;
    }
    let sim = rest.contains(&"--sim");
    if sim && !cfg!(feature = "test-gpu-sim") {
        out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
        return;
    }
    // P6-94 (C-139): `--date-vechi` = the GPU model serves stale data until an invalidation (the os-305 hypothesis), so
    // the I14 ladder and its journal rows can be seen in SIMULATION. Only with `--sim`.
    // P6-106: `--ciclu-viteza[-refuz]` = the chain as the cycle runs it (the boost asked), only in SIMULATION.
    if rest.iter().any(|a| a.starts_with("--ciclu-viteza")) && !sim {
        out!("gpu lant: --ciclu-viteza exista doar cu --sim (viteza maxima o cere doar ciclul); nimic scris in placa\n");
        return;
    }
    // P6-142: `--tablou-viteza` = the dashboard before the max-speed request (the cycle's chain), only in SIMULATION here.
    if rest.contains(&"--tablou-viteza") && !sim {
        out!("gpu lant: --tablou-viteza exista doar cu --sim (pe placa il cere ciclul: test-placa --tablou-viteza); nimic scris in placa\n");
        return;
    }
    // P6-251 (P2zzm): `--viteza-1800` = the cycle's request held 1 800 s, only with `--ciclu-viteza` here (in SIMULARE).
    if rest.contains(&"--viteza-1800") && !rest.iter().any(|a| a.starts_with("--ciclu-viteza")) {
        out!("gpu lant: --viteza-1800 exista doar cu --sim --ciclu-viteza (pe placa il cere ciclul: test-placa --viteza-1800); nimic scris in placa\n");
        return;
    }
    if rest.contains(&"--date-vechi") && !sim {
        out!("gpu lant: --date-vechi exista doar cu --sim (ipoteza C-139 in modelul gpu-sim); nimic scris in placa\n");
        return;
    }
    for l in crate::drivers::gpu::LANT_WARNING {
        out!("{}\n", l);
    }
    out!("{}\n", crate::drivers::gpu_tur::variant_line(variant));
    out!("{}\n", crate::drivers::gpu_golden::i9_line(i9));
    if !sim && !cfg!(feature = "gpu-scrie") {
        out!("(acest sistem nu poate scrie in placa: lantul va rula doar citire, oprit inainte de primul pas care scrie)\n");
    }
    out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva opreste: ");
    let Some(answer) = read_da() else { return };
    if answer.trim() != "DA" {
        out!("gpu lant: oprit, nimic scris in placa\n");
        crate::info!("gpu: lant: oprit la confirmare (nimic scris)");
        return;
    }
    crate::info!(
        "gpu: lant: confirmat cu DA{}; {}; {}",
        if sim { " (SIMULARE)" } else { "" },
        crate::drivers::gpu_tur::variant_line(variant),
        crate::drivers::gpu_golden::i9_line(i9)
    );
    #[cfg(feature = "test-gpu-sim")]
    if sim {
        let stale = rest.contains(&"--date-vechi");
        crate::drivers::gpu_i10::SIM_STALE_READS.store(stale, core::sync::atomic::Ordering::Relaxed);
        if stale {
            out!("SIMULARE: modelul gpu-sim serveste date vechi pana la o invalidare (ipoteza C-139, linii de 128 B)\n");
        }
        let flr_trial = rest.contains(&"--flr-proba");
        let cycle = rest.iter().any(|a| a.starts_with("--ciclu-viteza"));
        crate::drivers::gpu_tur::BOOST_IN_CYCLE.store(cycle, core::sync::atomic::Ordering::SeqCst);
        crate::drivers::gpu_golden::BOOST_DURATION_S.store(
            if rest.contains(&"--viteza-1800") { crate::shell::ciclu::BOOST_LONG_S } else { 0 },
            core::sync::atomic::Ordering::SeqCst,
        );
        *crate::drivers::gpu_tur::SIM_BOOST_RULE.lock() =
            rest.contains(&"--ciclu-viteza-refuz").then_some(gpu_sim::fake_rm::BoostRule::Refuse(0x56));
        // P6-105: the dashboard at the end of the chain; `--tablou-refuz` = the RM model refuses the start.
        crate::drivers::gpu_tur::RUSD_ARMED
            .store(rest.iter().any(|a| a.starts_with("--tablou")), core::sync::atomic::Ordering::SeqCst);
        *crate::drivers::gpu_tur::SIM_RUSD_RULE.lock() =
            rest.contains(&"--tablou-refuz").then_some(gpu_sim::fake_rm::RusdRule::RefuseInit(0x56));
        crate::drivers::gpu_tur::RUSD_EARLY.store(rest.contains(&"--tablou-viteza"), core::sync::atomic::Ordering::SeqCst);
        for l in crate::drivers::gpu_tur::chain_sim(rest.contains(&"--eroare"), !rest.contains(&"--doar-citire"), variant, i9, flr_trial) {
            out!("{}\n", l);
        }
        crate::drivers::gpu_i10::SIM_STALE_READS.store(false, core::sync::atomic::Ordering::Relaxed);
        crate::drivers::gpu_tur::BOOST_IN_CYCLE.store(false, core::sync::atomic::Ordering::SeqCst);
        crate::drivers::gpu_golden::BOOST_DURATION_S.store(0, core::sync::atomic::Ordering::SeqCst);
        crate::drivers::gpu_tur::RUSD_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
        crate::drivers::gpu_tur::RUSD_EARLY.store(false, core::sync::atomic::Ordering::SeqCst);
        return;
    }
    // P6-105: `--tablou` = the dashboard at the end of this chain only (not the FLR trial's second chain).
    crate::drivers::gpu_tur::RUSD_ARMED.store(rest.contains(&"--tablou"), core::sync::atomic::Ordering::SeqCst);
    let first = crate::drivers::gpu_tur::chain(variant, i9);
    crate::drivers::gpu_tur::RUSD_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    for l in first {
        out!("{}\n", l);
    }
    // P6-101 (C-152 point 1): `--flr-proba` = the chain a second time in this power-on (it starts with the FLR).
    if rest.contains(&"--flr-proba") {
        out!("-- proba FLR: lantul a doua oara, cu resetul din interior la inceput\n");
        crate::drivers::gpu_tur::FLR_ARMED.store(true, core::sync::atomic::Ordering::SeqCst);
        for l in crate::drivers::gpu_tur::chain(variant, i9) {
            out!("{}\n", l);
        }
        crate::drivers::gpu_tur::FLR_ARMED.store(false, core::sync::atomic::Ordering::SeqCst);
    }
    // C-84 item 1: the chain's journal (/usb/raport/gpu-jurnal-NNN.txt) goes to the hub when there is a token.
    raport::send_to_hub();
}

/// P6-85 (C-116): `gpu tur --trezire [--sim]` — the read tour on the laptop's GA106 with the minimal wake-up (one
/// write in the PCI Command register, put back at the end). Asks for `DA`; refused by the automatic loop and the hub;
/// outside the test-stick build it refuses before the question.
fn tur_trezire(sim: bool) {
    if sim && !cfg!(feature = "test-gpu-sim") {
        out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
        return;
    }
    if !sim && !cfg!(feature = "gpu-scrie") {
        out!("{}\n", crate::drivers::gpu_tur::TREZIRE_REFUSED);
        crate::info!("gpu: {}", crate::drivers::gpu_tur::TREZIRE_REFUSED);
        return;
    }
    for l in crate::drivers::gpu_tur::TREZIRE_WARNING {
        out!("{}\n", l);
    }
    out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva opreste: ");
    let Some(answer) = read_da() else { return };
    if answer.trim() != "DA" {
        out!("gpu tur --trezire: oprit, nimic scris in placa\n");
        crate::info!("gpu: tur --trezire: oprit la confirmare (nimic scris)");
        return;
    }
    crate::info!("gpu: tur --trezire: confirmat cu DA{}", if sim { " (SIMULARE)" } else { "" });
    #[cfg(feature = "test-gpu-sim")]
    if sim {
        for l in crate::drivers::gpu_tur::tour_awake_sim() {
            out!("{}\n", l);
        }
        return;
    }
    for l in crate::drivers::gpu_tur::tour_awake() {
        out!("{}\n", l);
    }
    raport::send_to_hub();
}

/// P6-74 (C-103): `gpu recupereaza [--sim] [--eroare]` — Booter Unload brings WPR2 down without a restart, so the chain
/// can run again in the same power-on. Asks for `DA` before anything; refused by the automatic loop and the hub.
fn recupereaza(rest: &[&str]) {
    if let Some(bad) = rest.iter().find(|a| !matches!(**a, "--sim" | "--eroare")) {
        out!("gpu recupereaza: optiune necunoscuta: {} (folosire: gpu recupereaza)\n", bad);
        return;
    }
    let sim = rest.contains(&"--sim");
    if sim && !cfg!(feature = "test-gpu-sim") {
        out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
        return;
    }
    if !sim && !cfg!(feature = "gpu-scrie") {
        for l in crate::drivers::gpu_rec::recover() {
            out!("{}\n", l);
        }
        return;
    }
    for l in crate::drivers::gpu::RECUPEREAZA_WARNING {
        out!("{}\n", l);
    }
    out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva opreste: ");
    let Some(answer) = read_da() else { return };
    if answer.trim() != "DA" {
        out!("gpu recupereaza: oprit, nimic scris in placa\n");
        crate::info!("gpu: recupereaza: oprit la confirmare (nimic scris)");
        return;
    }
    crate::info!("gpu: recupereaza: confirmat cu DA{}", if sim { " (SIMULARE)" } else { "" });
    #[cfg(feature = "test-gpu-sim")]
    if sim {
        for l in crate::drivers::gpu_rec::recover_sim(rest.contains(&"--eroare")) {
            out!("{}\n", l);
        }
        return;
    }
    for l in crate::drivers::gpu_rec::recover() {
        out!("{}\n", l);
    }
    raport::send_to_hub();
}

/// P6-40 (C-52): `gpu i6 --scrie [--sim]` — the first writes to the card (step I6). Asks for `DA` before anything.
fn i6(rest: &[&str]) {
    if let Some(bad) = rest.iter().find(|a| !matches!(**a, "--scrie" | "--sim" | "--eroare")) {
        out!("gpu i6: optiune necunoscuta: {} (folosire: gpu i6 --scrie)\n", bad);
        return;
    }
    if !rest.contains(&"--scrie") {
        out!("gpu i6: scrie in placa video; ruleaza doar cu `gpu i6 --scrie`, in fereastra cu Adrian (vezi `gpu plan`)\n");
        return;
    }
    let sim = rest.contains(&"--sim");
    if !sim && !cfg!(feature = "gpu-scrie") {
        for l in crate::drivers::gpu_i6::i6_write() {
            out!("{}\n", l);
        }
        return;
    }
    if sim && !cfg!(feature = "test-gpu-sim") {
        out!("gpu: --sim exista doar in build-ul de test (modelul gpu-sim nu intra in sistemul pornit de pe stick)\n");
        return;
    }
    for l in crate::drivers::gpu::I6_WARNING {
        out!("{}\n", l);
    }
    out!("Scrie DA (litere mari) si Enter ca sa continui; orice altceva opreste: ");
    let Some(answer) = read_da() else { return };
    if answer.trim() != "DA" {
        out!("gpu i6: oprit, nimic scris in placa\n");
        crate::info!("gpu: i6 --scrie: oprit la confirmare (nimic scris)");
        return;
    }
    crate::info!("gpu: i6 --scrie: confirmat cu DA{}", if sim { " (SIMULARE)" } else { "" });
    #[cfg(feature = "test-gpu-sim")]
    if sim {
        for l in crate::drivers::gpu_i6::i6_write_sim(rest.contains(&"--eroare")) {
            out!("{}\n", l);
        }
        return;
    }
    for l in crate::drivers::gpu_i6::i6_write() {
        out!("{}\n", l);
    }
}

fn lsusb() {
    let devices = crate::drivers::usb::devices();
    if devices.is_empty() {
        out!("(niciun dispozitiv USB)\n");
    }
    for d in devices {
        out!("  port {}  {:04x}:{:04x}  {}\n", d.location(), d.vendor, d.product, d.kind());
    }
}

/// P6-61 step 7 (C-84): `ora [server [port]]` — the time from the network (SNTP), in UTC and in Romania's time, and how
/// far the computer's battery clock is from it. The battery clock is only read (Windows keeps it in local time).
fn ora(args: &[&str]) {
    let (server, port) = match args {
        [] => ("pool.ntp.org", 123),
        [s] => (*s, 123),
        [s, p] => match p.parse::<u16>() {
            Ok(p) if p > 0 => (*s, p),
            _ => {
                out!("ora: portul trebuie sa fie un numar 1..65535\n");
                return;
            }
        },
        _ => {
            out!("folosire: ora [server [port]]\n");
            return;
        }
    };
    if crate::net::config().is_none() {
        out!("ora: nicio placa de retea\n");
        return;
    }
    if !crate::net::wait_ready(5000) {
        out!("ora: reteaua nu are inca adresa (DHCP)\n");
        return;
    }
    let ip = match crate::net::parse_ip(server) {
        Some(ip) => ip,
        None => match crate::net::dns::resolve(server) {
            Ok((ip, _)) => ip,
            Err(e) => {
                out!("ora: {}: {}\n", server, e.message());
                return;
            }
        },
    };
    use crate::net::sntp;
    let a = match sntp::query(ip, port) {
        Ok(a) => a,
        Err(e) => {
            out!("ora: {} ({}.{}.{}.{}:{}): {}\n", server, ip[0], ip[1], ip[2], ip[3], port, e);
            return;
        }
    };
    let (y, mo, d, h, mi, se) = sntp::civil(a.unix);
    let (off, zone) = sntp::romania_offset(a.unix);
    let local = (a.unix as i64 + off) as u64;
    let (ly, lmo, ld, lh, lmi, lse) = sntp::civil(local);
    out!(
        "ora: din retea ({}.{}.{}.{}:{}, strat {}, {} ms): {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC = {:04}-{:02}-{:02} {:02}:{:02}:{:02} ora Romaniei ({})\n",
        ip[0], ip[1], ip[2], ip[3], port, a.stratum, a.rtt_ms, y, mo, d, h, mi, se, ly, lmo, ld, lh, lmi, lse, zone
    );
    match crate::drivers::rtc::now() {
        Some(t) => {
            let rtc = sntp::days_from_civil(t.year as i64, t.month as u32, t.day as u32) * 86_400
                + t.hour as i64 * 3600
                + t.minute as i64 * 60
                + t.second as i64;
            let vs_local = rtc - local as i64;
            let vs_utc = rtc - a.unix as i64;
            let (diff, what) = if vs_local.abs() <= vs_utc.abs() { (vs_local, "ora Romaniei (ca Windows)") } else { (vs_utc, "UTC") };
            out!(
                "ora: ceasul calculatorului {:04}-{:02}-{:02} {:02}:{:02}:{:02} = {} {} {} s{}\n",
                t.year, t.month, t.day, t.hour, t.minute, t.second, what,
                if diff >= 0 { "+" } else { "-" },
                diff.abs(),
                if diff.abs() <= 120 { " (bun)" } else { " (DIFERENTA MARE: bateria ceasului sau fusul orar)" }
            );
        }
        None => out!("ora: ceasul calculatorului nu raspunde\n"),
    }
    crate::info!("ora: din retea {} (UTC {}), {}", server, a.unix, zone);
}

fn net() {
    match crate::drivers::nic::NIC.lock().as_mut() {
        Some(n) => {
            let m = n.mac();
            out!("  {}  MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n", n.name(), m[0], m[1], m[2], m[3], m[4], m[5]);
            let (sent, received) = n.counters();
            out!("  pachete trimise {}, primite {}\n", sent, received);
            if let Some(info) = n.link_info() {
                for line in info.lines() {
                    out!("  {}\n", line);
                }
            }
            if let Some(c) = crate::net::config().filter(|c| c.ip != [0; 4]) {
                let ip = |a: [u8; 4]| format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]);
                out!("  IPv4 {}  masca {}  ruta {}  DNS {}\n", ip(c.ip), ip(c.mask), ip(c.gateway), ip(c.dns));
            } else {
                out!("  fara adresa (DHCP fara raspuns; reincearca la 10 s)\n");
            }
        }
        None => out!("(nicio placa de retea cunoscuta)\n"),
    }
}

/// `rtl porneste [bloc] [rxdv] [cache|faracache] [pagini] [rece|mcu|phy|cplus|ordine]`: resets and restarts the Realtek card with the given start-up choices, so
/// several variants can be tried on the laptop from one boot, one change at a time (`log rtl` shows each start).
fn rtl(args: &[&str]) {
    let Some((&"porneste", words)) = args.split_first() else {
        out!("folosire: rtl porneste [variante]\n");
        out!("  bloc   bufferele de primire intr-un singur bloc sub 4 GB\n");
        out!("  rxdv   deschide poarta RXDV (MISC bit 19), daca e inchisa\n");
        out!("  (fara variante = ca la pornire: golirea cache-ului + un bloc DMA peste 16 MiB)\n");
        out!("  cache     goleste cache-ul pentru fiecare pachet primit/trimis (implicit)\n");
        out!("  faracache fara golirea cache-ului (exact ca os-125)\n");
        out!("  pagini    inele si buffere pagina cu pagina (ca os-149), nu intr-un bloc peste 16 MiB\n");
        out!("  rece   pornirea completa la rece = mcu phy cplus ordine rxdv (pasii in `log rtl`)\n");
        out!("  mcu    preia placa de la firmware (MCU, OCP E8DE) inainte de resetare\n");
        out!("  phy    trezeste PHY-ul (PMCH bit 7, PHY 1F=0, 0E=0)\n");
        out!("  cplus  C+ Command bitii 0, 3, 7\n");
        out!("  ordine TCR/RCR (cu EarlyOff v2) scrise inainte de pornirea RX/TX\n");
        return;
    };
    let options = match crate::drivers::rtl8168::parse_options(words) {
        Ok(o) => o,
        Err(w) => {
            out!("rtl: varianta necunoscuta: {} (bloc, rxdv, cache, faracache, pagini, rece, mcu, phy, cplus, ordine)\n", w);
            return;
        }
    };
    let mut nic = crate::drivers::nic::NIC.lock();
    if nic.as_ref().is_some_and(|n| n.name() != "Realtek RTL8168/8111") {
        out!("rtl: placa de retea nu e Realtek\n");
        return;
    }
    // The old card object goes away (its memory stays reserved: the chip may still be writing there until the reset).
    *nic = None;
    out!("rtl: repornesc placa (asteapta legatura pana la 4 s)...\n");
    match crate::drivers::rtl8168::init_with(options) {
        Some(card) => {
            *nic = Some(alloc::boxed::Box::new(card));
            drop(nic);
            out!("rtl: pornita; vezi `net` peste ~30 s si `log rtl`\n");
        }
        None => out!("rtl: nicio placa Realtek pornita (vezi log rtl)\n"),
    }
}

/// The last lines of the kernel log, optionally only those containing a word (any case): `log`, `log rtl`, `log usb 50`.
fn show_log(args: &[&str]) {
    if args == ["--sumar"] {
        out!("{}", log_summary(&crate::log::recent()));
        return;
    }
    if args.first() == Some(&"mmio") {
        out!("{}\n", crate::mem::paging::mmio_summary()); // P6-12 diagnostic; the matching log lines follow
    }
    let mut count = 30usize;
    let mut word: Option<String> = None;
    let mut warnings_only = false;
    for a in args {
        match a.parse::<usize>() {
            Ok(n) => count = n.clamp(1, 500),
            Err(_) if *a == "--avertismente" => warnings_only = true,
            Err(_) => word = Some(a.to_ascii_lowercase()),
        }
    }
    let lines: Vec<String> = crate::log::recent()
        .into_iter()
        .filter(|l| !warnings_only || matches!(log_fields(l), Some(("WARN" | "ERR", _))))
        .filter(|l| word.as_ref().is_none_or(|w| l.to_ascii_lowercase().contains(w.as_str())))
        .collect();
    if lines.is_empty() {
        out!("(niciun rand)\n");
    }
    for l in &lines[lines.len().saturating_sub(count)..] {
        out!("{}\n", l);
    }
}

/// Level and module of one log line (`[  12.345] INFO  net: ...` -> `("INFO", "net")`); `None` if it has another shape.
fn log_fields(line: &str) -> Option<(&str, &str)> {
    let rest = line.split_once("] ")?.1;
    let (level, rest) = rest.trim_start().split_once(' ')?;
    if !matches!(level, "DEBUG" | "INFO" | "WARN" | "ERR") {
        return None;
    }
    let module = rest.trim_start().split_once(':').map(|(m, _)| m).filter(|m| !m.is_empty() && !m.contains(' '));
    Some((level, module.unwrap_or("(altele)")))
}

/// `log --sumar`: how many lines per level and the modules that wrote the most (F9, P6-52).
fn log_summary(lines: &[String]) -> String {
    let mut levels = [("ERR", 0usize), ("WARN", 0), ("INFO", 0), ("DEBUG", 0)];
    let mut modules: Vec<(String, usize, usize)> = Vec::new(); // name, lines, warnings + errors
    let mut other = 0usize;
    for l in lines {
        let Some((level, module)) = log_fields(l) else {
            other += 1;
            continue;
        };
        if let Some(e) = levels.iter_mut().find(|e| e.0 == level) {
            e.1 += 1;
        }
        let bad = matches!(level, "WARN" | "ERR") as usize;
        match modules.iter_mut().find(|m| m.0 == module) {
            Some(m) => {
                m.1 += 1;
                m.2 += bad;
            }
            None => modules.push((String::from(module), 1, bad)),
        }
    }
    modules.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    let mut s = format!("jurnal: {} randuri", lines.len());
    for (name, n) in levels {
        s += &format!(", {} {}", n, name);
    }
    if other > 0 {
        s += &format!(", {} fara nivel", other);
    }
    s += "\nmodule (cele cu avertismente/erori primele):\n";
    for (name, n, bad) in modules.iter().take(12) {
        s += &format!("  {:<12} {:>4} randuri, {} avertismente/erori\n", name, n, bad);
    }
    if modules.len() > 12 {
        s += &format!("  ... inca {} module\n", modules.len() - 12);
    }
    s
}

/// `timp <comanda>`: runs one command and says how long it took and how the memory changed (F9, P6-52).
fn time_command(args: &[&str]) {
    match args.first() {
        None => {
            out!("folosire: timp <comanda>   (de ex. timp run kronos --n 16 Buna ziua)\n");
            return;
        }
        Some(&c @ ("timp" | "exit")) => {
            out!("timp: `{}` nu se masoara\n", c);
            return;
        }
        _ => {}
    }
    use crate::mem::{frame, heap, map::PAGE_SIZE};
    let line = args.join(" ");
    let free_before = frame::free_frames() * PAGE_SIZE / 1024;
    let heap_before = heap::stats().0 / 1024;
    let start = crate::time::uptime_ms();
    dispatch(&line);
    let end = crate::time::uptime_ms();
    let free_after = frame::free_frames() * PAGE_SIZE / 1024;
    let heap_after = heap::stats().0 / 1024;
    match (start, end) {
        (Some(a), Some(b)) => out!("timp: `{}` a durat {} ms", line, b.saturating_sub(a)),
        _ => out!("timp: `{}` (ceasul nu merge inca)", line),
    }
    out!("; memorie libera {} -> {} KiB, heap {} -> {} KiB\n", free_before, free_after, heap_before, heap_after);
    crate::info!("timp: {} = {} ms", line, match (start, end) { (Some(a), Some(b)) => b.saturating_sub(a), _ => 0 });
}

/// One-page hardware report: processor, memory, PCI devices with the driver that handles them, USB, disks, network.
fn hw() {
    out!("== raport hardware ==\n");
    for l in crate::hw::smbios::lines() {
        out!("{}\n", l);
    }
    out!("procesor: {}\n", cpu_name());
    out!("{}\n", crate::hw::temp::line());
    out!("{}\n", crate::hw::tco::line());
    match crate::gfx::framebuffer::boot_info() {
        Some((phys, size, w, h, pitch, bpp)) => out!(
            "ecran: framebuffer la adresa fizica {:#x}, {} octeti ({} MiB), {}x{}, pitch {} B, {} bpp\n",
            phys, size, size.div_ceil(1 << 20), w, h, pitch, bpp
        ),
        None => out!("ecran: fara framebuffer de la Limine\n"),
    }
    out!("{}\n", crate::gfx::memtype::screen_row());
    mem();
    uptime();
    out!("PCI ([driver] = il folosim, [-] = fara driver):\n");
    for d in crate::pci::devices() {
        out!("  {:02x}:{:02x}.{} {:04x}:{:04x} {} [{}]\n", d.bus, d.dev, d.func, d.vendor, d.device, d.kind(), driver_of(&d));
    }
    out!("USB:\n");
    lsusb();
    for path in ["/disk", "/usb"] {
        match fs::list(path) {
            Ok(entries) => out!("{}: montat ({} intrari)\n", path, entries.len()),
            Err(_) => match fs::failure(path) {
                Some(why) => out!("{}: nemontat ({})\n", path, why),
                None => out!("{}: nemontat\n", path),
            },
        }
    }
    out!("retea:\n");
    net();
}

/// `hw lista`: the full hardware list from `crate::hw` (F4), by reads only.
fn hw_lista(detalii: bool) {
    for line in crate::hw::lista(detalii, &driver_of, &cpu_name()) {
        out!("{}\n", line);
    }
}

/// The processor's name from CPUID (leaves 0x8000_0002..4), or its vendor if the name is missing.
pub(crate) fn cpu_name() -> String {
    use core::arch::x86_64::__cpuid;
    let words = |r: core::arch::x86_64::CpuidResult| [r.eax, r.ebx, r.ecx, r.edx];
    let mut bytes = Vec::new();
    // CPUID exists on every x86_64 processor; extended leaves are read only if reported.
    if __cpuid(0x8000_0000).eax >= 0x8000_0004 {
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            for w in words(__cpuid(leaf)) {
                bytes.extend_from_slice(&w.to_le_bytes());
            }
        }
    }
    if bytes.iter().all(|&b| b == 0 || b == b' ') {
        let r = __cpuid(0);
        for w in [r.ebx, r.edx, r.ecx] {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
    }
    let text: String = bytes.iter().filter(|&&b| b != 0).map(|&b| b as char).collect();
    String::from(text.trim())
}

/// Which of our drivers handles a PCI function ("-" if none).
fn driver_of(d: &crate::pci::Device) -> &'static str {
    match (d.class, d.subclass, d.prog_if) {
        (0x01, 0x06, _) => "ahci",
        (0x01, 0x08, 0x02) => "nvme",
        (0x0C, 0x03, 0x30) => "xhci",
        (0x02, _, _) => crate::drivers::nic::driver_for(d.vendor, d.device).unwrap_or("-"),
        _ => "-",
    }
}

fn uptime() {
    match crate::time::uptime_ms() {
        Some(ms) => out!("pornit de {}.{:02} s\n", ms / 1000, (ms % 1000) / 10),
        None => out!("uptime: ceasul nu merge\n"),
    }
}

/// `cpu`: how many processors the MADT lists and how many run; `cpu porneste` starts the others (K6-02; since K6-02b threads run on all of them).
fn cpu(args: &[&str]) {
    let listed = crate::acpi::madt::get().cpu_count;
    match args.first().copied() {
        None => out!("procesor: {}; nuclee in MADT: {}; pornite: {}\n", cpu_name(), listed, crate::arch::x86_64::smp::online()),
        Some("porneste") => {
            out!("cpu: pornesc celelalte nuclee (detalii: log smp)...\n");
            let n = crate::arch::x86_64::smp::start_all();
            out!("cpu: {} nuclee pornite din {} (firele programelor ruleaza pe toate)\n", n, listed);
        }
        // P6-386 (C-183 p.4): one processor only for the thread that feeds the board; the others for everything else.
        Some("rezerva") => match args.get(1).copied() {
            None => match crate::sched::reserved_cpu() {
                Some(c) => out!("cpu: nucleul {} e rezervat (ruleaza doar firele legate de el)\n", c),
                None => out!("cpu: niciun nucleu rezervat\n"),
            },
            Some("nimic") => {
                let _ = crate::sched::reserve(None);
                out!("cpu: niciun nucleu rezervat; toate firele ruleaza pe toate nucleele\n");
            }
            Some(n) => match n.parse::<usize>() {
                Ok(c) => match crate::sched::reserve(Some(c)) {
                    Ok(()) => out!("cpu: nucleul {} rezervat: ruleaza doar firele legate de el (cpu rezerva nimic = inapoi)\n", c),
                    Err(e) => out!("cpu: rezerva {}: {}\n", c, e),
                },
                Err(_) => out!("cpu: folosire: cpu rezerva [<nucleu> | nimic]\n"),
            },
        },
        Some("proba-rezervare") => {
            let steps = match args.get(1).map(|a| a.parse::<u64>()) {
                None => 200,
                Some(Ok(n)) if (10..=100_000).contains(&n) => n,
                Some(_) => {
                    out!("cpu: folosire: cpu proba-rezervare [pasi 10-100000]\n");
                    return;
                }
            };
            out!("cpu: proba-rezervare: {} pasi pe faza, 3 faze (doar procesorul; placa nu e atinsa)...\n", steps);
            match crate::sched::reserve_probe::run(steps) {
                Ok(r) => {
                    for l in r.lines() {
                        out!("{}\n", l);
                        crate::info!("{}", l);
                    }
                }
                Err(e) => out!("cpu: proba-rezervare: {}\n", e),
            }
        }
        Some(other) => out!("cpu: necunoscut: {} (cpu, cpu porneste, cpu rezerva, cpu proba-rezervare)\n", other),
    }
}

/// `usb citire [mare|mica]` (P6-29) / `usb scriere [mare|mica]` (P6-740): the size of one stick read / write; without
/// an argument, the current one.
fn usb(args: &[&str]) {
    match args {
        ["citire"] => out!(
            "usb: citire {} pe comanda (`usb citire mare` = 64 KiB, `usb citire mica` = 4 KiB)\n",
            if crate::drivers::usb::storage::big_reads() { "64 KiB" } else { "4 KiB" }
        ),
        ["citire", "mare"] => {
            crate::drivers::usb::storage::set_big_reads(true);
            out!("usb: citire 64 KiB pe comanda (varianta noua; `usb citire mica` revine)\n");
        }
        ["citire", "mica"] => {
            crate::drivers::usb::storage::set_big_reads(false);
            out!("usb: citire 4 KiB pe comanda (ca pana acum)\n");
        }
        // P6-740 (C-221 (B)): the size of one stick write.
        ["scriere"] => out!(
            "usb: scriere {} pe comanda (`usb scriere mare` = 64 KiB, `usb scriere mica` = 4 KiB)\n",
            if crate::drivers::usb::storage::big_writes() { "64 KiB" } else { "4 KiB" }
        ),
        ["scriere", "mare"] => {
            crate::drivers::usb::storage::set_big_writes(true);
            out!("usb: scriere 64 KiB pe comanda (varianta noua; `usb scriere mica` revine)\n");
        }
        ["scriere", "mica"] => {
            crate::drivers::usb::storage::set_big_writes(false);
            out!("usb: scriere 4 KiB pe comanda (ca pana acum)\n");
        }
        // P6-83 (C-113): how long the stick's writes and syncs took since power-on.
        ["timp"] => out!("{}\n", crate::drivers::usb::storage::timing_line()),
        _ => out!("usb: folosire: usb citire [mare|mica] | usb scriere [mare|mica] | usb timp\n"),
    }
}

/// Restarts the machine: every method in turn (ACPI, 0xCF9, 8042, triple fault), or only the one named.
fn reboot(args: &[&str]) {
    let arg = args.first().copied().unwrap_or("");
    let only = if arg.is_empty() {
        None
    } else {
        match crate::power::Method::parse(arg) {
            Some(m) => Some(m),
            None => {
                out!("reboot: metoda necunoscuta: {} (acpi, cf9, 8042, triplu)\n", arg);
                return;
            }
        }
    };
    out!("{}\n", crate::fs::flush_all());
    out!("repornesc...\n");
    crate::power::reboot(only)
}

/// P6-629 (test build): the first SHA-256 `gpu deoparte513-sim <pas> suma` read of the copy put aside.
#[cfg(feature = "test-gpu-sim")]
static DEOPARTE_513_SIM_SHA: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);
