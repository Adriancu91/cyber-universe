//! `test-unelte` (P6-TUF-69, coada #68 of the TUF lab): which tools start on this computer. Meant for one row of the
//! automatic list (`auto/teste.txt`), after the board rows, so the centre learns at an ordinary board test which tools
//! work on real hardware. Reads only: every tool of a fixed list is started (a sample file for those that need one), its window is waited
//! for (at most 5 s), photographed in memory only and checked not to be empty (at least 4 colours), then closed (Esc;
//! after 2 s, `kill`). Then the hardware the tools rely on, read only (the sound card is never turned on).
//! `test-unelte --capturi` also writes the window pictures (PNG, through `captura`) to `auto/unelte-<data>/` of the list's folder (the stick, nothing else).
//! Report rows: `unelte: <nume>: OK ...` / `unelte: <nume>: PICA ...`, `unelte: hw <ce>: ...`, and the summary
//! `unelte: N din M pornesc; pica: ...`. The panel (P6-TUF-70) reads the `unelte:` rows.
//! Inspiration: the usual "smoke test" of testing practice. Our own code.

use alloc::collections::BTreeSet;
use alloc::{format, string::String, vec::Vec};

/// The tools started, with the argument of those that need a file (a small sample in the initrd, `/probe`, read only;
/// `foto` gets a picture of the help pages). None writes anything when it starts. `web` is left out: it is the text
/// browser of the terminal (no window) and needs the network; `navigator` is the window one.
pub const TOOLS: &[(&str, &str)] = &[
    ("files", ""), ("editor", ""), ("terminal", ""), ("settings", ""), ("lansator", ""), ("cauta", ""), ("monitor", ""),
    ("jurnale", ""), ("despre", ""), ("harta", ""), ("discuri", ""), ("dispozitive", ""), ("imagini", ""),
    ("foto", "/ajutor/capturi/fisiere.png"), ("prezentare", ""), ("pdf", "/probe/proba.pdf"), ("player", "/probe/proba.wav"),
    ("video", "/probe/proba.avi"), ("arhive", "/probe/proba.zip"), ("calculator", ""), ("captura", ""), ("notite", ""),
    ("ceas", ""), ("agenda", ""), ("documente", ""), ("tabele", "/probe/proba.csv"), ("diferente", ""), ("planificate", ""),
    ("ajutor", ""), ("confidentialitate", ""), ("putere", ""), ("magazin", ""), ("modules", ""), ("copii", ""),
    ("navigator", ""), ("network", ""), ("inregistrare", ""), ("profil", ""),
    // P6-TUF-77: the games (windows and mouse).
    ("joc-2048", ""), ("mine", ""), ("sah", ""),
];

/// Test builds: two that must fail without stopping the row (a program without a window, one missing from /bin).
#[cfg(feature = "test-auto")]
const TEST_EXTRA: &[(&str, &str)] = &[("hello", ""), ("lipsa-test", "")];
#[cfg(not(feature = "test-auto"))]
const TEST_EXTRA: &[(&str, &str)] = &[];

const WINDOW_MS: u64 = 5000;
const CLOSE_MS: u64 = 2000;
const MIN_COLOURS: usize = 4;

fn now() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

/// How the start of one tool went.
pub struct Outcome {
    pub ok: bool,
    pub text: String,
}

/// Different colours in a picture (counting stops at 256: enough to tell "empty" from "drawn").
fn colours(pixels: &[u32]) -> usize {
    let mut seen = BTreeSet::new();
    for &p in pixels.iter().step_by(3) {
        seen.insert(p & 0x00FF_FFFF);
        if seen.len() >= 256 {
            break;
        }
    }
    seen.len()
}

/// Starts `/bin/<name>`, waits for its window, checks it, closes it. `save` = the folder for the picture, if any.
pub fn try_tool(name: &str, arg: &str, save: Option<&str>) -> Outcome {
    let path = format!("/bin/{}", name);
    if crate::fs::kind(&path).is_err() {
        return Outcome { ok: false, text: String::from("PICA programul lipseste din /bin") };
    }
    let t0 = now();
    let args: &[&str] = if arg.is_empty() { &[name] } else { &[name, arg] };
    let id = match crate::proc::spawn_path(&path, args) {
        Ok(id) => id,
        Err(e) => return Outcome { ok: false, text: format!("PICA nu porneste ({:?})", e) },
    };
    // The window: the topmost one belongs to the program (or the program ended first).
    let mut shown = None;
    while now() - t0 < WINDOW_MS {
        if crate::ui::top_owner() == Some(id) {
            shown = Some(now() - t0);
            break;
        }
        if !crate::proc::running(id) {
            break;
        }
        crate::sched::sleep_ms(20);
    }
    let Some(ms) = shown else {
        if crate::proc::running(id) {
            crate::proc::kill(id);
            let code = crate::proc::wait(id);
            return Outcome { ok: false, text: format!("PICA nu apare fereastra in {} s (oprita, cod {})", WINDOW_MS / 1000, code) };
        }
        let code = crate::proc::wait(id);
        let why = if code == -1 { String::from("cazut") } else { format!("cod {}", code) };
        return Outcome { ok: false, text: format!("PICA iese fara fereastra ({})", why) };
    };
    // Let it draw its first frame, then the picture (in memory) of its window.
    crate::sched::sleep_ms(400);
    let picture = crate::ui::capture(u64::MAX, true).ok();
    let mut text = match &picture {
        Some((w, h, px)) => {
            let n = colours(px);
            if n < MIN_COLOURS {
                format!("PICA fereastra goala ({}x{}, {} culori)", w, h, n)
            } else {
                format!("OK fereastra in {} ms, {}x{}, {} culori", ms, w, h, n)
            }
        }
        None => String::from("PICA fereastra nu se poate fotografia"),
    };
    // `--capturi`: the window as PNG through the screenshot program (`captura fereastra <file>`, our PNG writer).
    if let (Some(dir), Some(_)) = (save, &picture) {
        let file = format!("{}/{}.png", dir, name);
        let saved = crate::proc::spawn_path("/bin/captura", &["captura", "fereastra", &file]).map(crate::proc::wait);
        if !matches!(saved, Ok(0)) {
            text.push_str("; captura nu s-a salvat");
        }
    }
    // Close: Esc to the window in front; then kill.
    crate::drivers::keyboard::push_key(crate::drivers::keyboard::Key::Escape);
    let t1 = now();
    while crate::proc::running(id) && now() - t1 < CLOSE_MS {
        crate::sched::sleep_ms(20);
    }
    let how = if crate::proc::running(id) {
        crate::proc::kill(id);
        "oprita cu kill"
    } else {
        "inchisa cu Esc"
    };
    let code = crate::proc::wait(id);
    if code == -1 {
        return Outcome { ok: false, text: format!("PICA cazut la inchidere ({})", text) };
    }
    Outcome { ok: text.starts_with("OK"), text: format!("{}; {}", text, how) }
}

/// The hardware rows, read only.
fn hardware() -> Vec<String> {
    let mut rows = Vec::new();
    {
        use crate::mem::{frame, map::PAGE_SIZE};
        let total = (frame::free_frames() + frame::used_frames()) * PAGE_SIZE / (1024 * 1024);
        rows.push(format!("procesor: {}; memorie {} MiB", super::cpu_name(), total));
    }
    let devices = crate::pci::devices();
    rows.push(format!("pci: {} dispozitive", devices.len()));
    let disks = crate::block::inventory();
    rows.push(format!("discuri: {}", if disks.is_empty() { String::from("niciunul") } else { disks.join(" | ") }));
    rows.push(format!("sunet: {}", crate::drivers::hda::state()));
    rows.push(match crate::drivers::rtc::now() {
        Some(t) => format!("ceas: {:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute),
        None => String::from("ceas: nu raspunde"),
    });
    rows.push(match crate::net::config() {
        Some(c) if c.ip != [0, 0, 0, 0] => format!("retea: adresa {}.{}.{}.{}", c.ip[0], c.ip[1], c.ip[2], c.ip[3]),
        Some(_) => String::from("retea: placa exista, fara adresa"),
        None => String::from("retea: nicio placa cu driver"),
    });
    let (used, mapped) = crate::mem::heap::stats();
    rows.push(format!("monitor: {} programe; heap {} / {} KiB; caderi {}", crate::proc::list().len(), used / 1024, mapped / 1024, crate::cadere::count()));
    rows
}

/// The `test-unelte [--capturi]` command; every row through `out`.
pub fn command(args: &[&str], out: &mut dyn FnMut(&str)) {
    let save = match args {
        [] => None,
        ["--capturi"] => {
            let base = format!("{}/unelte-{}", super::auto::DIR, super::auto::date_stamp());
            let dir: String = super::auto::free_name(&base).trim_end_matches(".txt").into();
            match crate::fs::create(&dir, crate::fs::Kind::Dir) {
                Ok(_) => Some(dir),
                Err(e) => {
                    out(&format!("unelte: capturile nu se pot salva in {}: {}\n", dir, e.message()));
                    None
                }
            }
        }
        _ => {
            out("folosire: test-unelte [--capturi]   (porneste fiecare unealta, ii verifica fereastra, o inchide; doar citire)\n");
            return;
        }
    };
    if crate::ui::top_owner().is_some() {
        out("unelte: atentie: alte ferestre sunt deschise; rezultatul poate fi gresit\n");
    }
    let (mut good, mut bad) = (0usize, Vec::new());
    for &(name, arg) in TOOLS.iter().chain(TEST_EXTRA) {
        let r = try_tool(name, arg, save.as_deref());
        out(&format!("unelte: {}: {}\n", name, r.text));
        if r.ok {
            good += 1;
        } else {
            bad.push(name);
        }
    }
    for row in hardware() {
        out(&format!("unelte: hw {}\n", row));
    }
    if let Some(d) = &save {
        out(&format!("unelte: capturile in {}\n", d));
    }
    let failed = if bad.is_empty() { String::from("-") } else { bad.join(" ") };
    out(&format!("unelte: {} din {} pornesc; pica: {}\n", good, TOOLS.len() + TEST_EXTRA.len(), failed));
}
