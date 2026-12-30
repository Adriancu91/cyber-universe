//! P6-695 (C-215 (B), the menu's "Kronos" category): "Antrenare Kronos" in the menu, only to read. Starting a long
//! training needs Adrian's separate "da" (REGULI §7 in the hub) and is done only from the night's list, never from here.
//! The window asks the own shell for `antrenare punct-513` (P6-444: reads the head of the last #513 checkpoint on the
//! own disk and its SHA-256; nothing is written), then shows it in plain words: the step, whether the run is at its
//! end, the last loss, the size, the probe's checkpoint, and below the rows as the shell gave them. `r` reads again,
//! Esc closes. Tested in `kronos-fereastra`.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 720;
const H: usize = 460;
const CHARS: usize = (W - 32) / 6;
const TOP: usize = 206;
const LINE: usize = 13;
const BAR_Y: usize = H - 30;
const LINES: usize = (BAR_Y - TOP - 8) / LINE;
/// How long the shell may read: the workstation's 1.1 GB checkpoint is read once for its SHA-256 (~15 s), a
/// checkpoint from before K5 twice with its copy aside (~30 s).
const WAIT_MS: u64 = 180_000;
const Q: &str = "antrenare punct-513";

// The palette of Kronos's chat window (P6-660, `centru/design/PROPUNERE-2026-12-28.md`).
const BG: u32 = 0x00_06_0B_1A;
const RULE: u32 = 0x00_1B_2B_52;
const CYAN: u32 = 0x00_22_D3_EE;
const GOLD: u32 = 0x00_F5_B9_42;
const TEXT: u32 = 0x00_E6_F1_FF;
const DIM: u32 = 0x00_A9_B8_D4;
const GREY: u32 = 0x00_7C_8B_A8;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// RO71-1 (hub e25-revizie-os T71): the window's one shell, opened at the first read and used again by each `r`
/// (each `term::open` used to start a new shell that waited until the window closed). `pending` = a command written
/// whose answer has not come yet (the wait was cut): `r` waits for that answer instead of writing it a second time,
/// so two SHA-256 reads of the 1.1 GB checkpoint never run side by side.
struct Shell {
    id: i64,
    pending: bool,
    /// RO71-2: Esc (or the window closed) while waiting for the answer: the program ends.
    quit: bool,
}

/// Runs `command` in the window's shell and returns what it printed (without the echoed command), or why not.
fn run(sh: &mut Shell, win: &Window, c: &mut Canvas, command: &str) -> Result<String, String> {
    const PROMPT: &str = "cyber> ";
    let mut buf = [0u8; 2048];
    if sh.id <= 0 {
        let id = cyber_user::term::open();
        if id < 0 {
            return Err(format!("nu pot porni un shell: {}", error_text(id)));
        }
        sh.id = id;
        sh.pending = false;
        println!("kronos-antrenare: shell {} deschis", id);
        let mut seen = String::new();
        // The greeting, up to the first prompt.
        for _ in 0..500 {
            let n = cyber_user::term::read(id, &mut buf);
            if n > 0 {
                seen.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
            }
            if n < 0 || seen.ends_with(PROMPT) {
                break;
            }
            cyber_user::sleep_ms(10);
        }
    }
    let id = sh.id;
    if !sh.pending {
        cyber_user::term::write(id, &format!("{}\n", command));
        sh.pending = true;
    }
    let mut out = String::new();
    // RO72-2 (hub e25-revizie-os T72): the wait is measured on the clock; `wait_event_for` returns early on any event,
    // so counting 20 ms per return ended the 180 s wait sooner when the mouse moved over the window.
    let now = || cyber_user::mem_info().map_or(0, |m| m.uptime_ms);
    let since = now();
    loop {
        let n = cyber_user::term::read(id, &mut buf);
        if n < 0 {
            // The shell has ended: the next read opens a new one.
            sh.id = 0;
            sh.pending = false;
            break;
        }
        if n > 0 {
            out.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
        }
        if out.ends_with(PROMPT) {
            out.truncate(out.len() - PROMPT.len());
            sh.pending = false;
            break;
        }
        if now().saturating_sub(since) >= WAIT_MS {
            return Err(format!("comanda inca citeste dupa {} s; nu mai astept (r = astept din nou acelasi raspuns)", WAIT_MS / 1000));
        }
        // RO71-2 (hub e25-revizie-os T71): wait on the window instead of sleeping, so Esc (or closing the window)
        // works while a big checkpoint is read; other keys are dropped until the answer comes.
        match win.wait_event_for(20) {
            Err(()) | Ok(Some(Event::Key('\u{1b}'))) => {
                sh.quit = true;
                return Err(String::from("inchis cu Esc cat citeam"));
            }
            // RO72-2: a resize while reading is not dropped: the picture of now is shown again at once.
            Ok(Some(Event::Resize { .. })) => {
                let _ = win.present_all(c);
            }
            _ => {}
        }
    }
    Ok(out.lines().filter(|l| l.trim_end() != command).map(|l| l.trim_end()).collect::<Vec<_>>().join("\n"))
}

/// The text between `key` and the next `;` in `row` (trimmed).
fn field<'a>(row: &'a str, key: &str) -> Option<&'a str> {
    let at = row.find(key)? + key.len();
    Some(row[at..].split(';').next().unwrap_or("").trim())
}

/// The plain-words summary of the shell's rows: (text, colour) lines.
fn summary(rows: &[&str]) -> Vec<(String, u32)> {
    let mut v = Vec::new();
    let main = rows.iter().find(|r| r.contains(": pasul ") && !r.contains(": proba: "));
    let none = rows.iter().find(|r| r.contains("niciun punct de citit"));
    match (main, none) {
        (Some(r), _) => {
            let step = field(r, ": pasul ").unwrap_or("?");
            v.push((format!("Punctul de pe disc: pasul {}", step.replace(" din ", " din cei ")), TEXT));
            let end = field(r, "capatul rularii: ").unwrap_or("necunoscut");
            let said = if end.starts_with("DA") {
                format!("Rularea e la capat: {}", end)
            } else if end.starts_with("NU") {
                String::from("Rularea NU e la capat: o pornire a aceluiasi rand o reia de aici")
            } else {
                format!("Capatul rularii: {}", end)
            };
            v.push((said, if end.starts_with("DA") { CYAN } else { GOLD }));
            v.push((format!("Pierderea la ultimul pas: {}", field(r, "pierderea la pas ").unwrap_or("-")), TEXT));
            let size = r.rsplit_once(" (citit in ").and_then(|(_, t)| t.split_once("); ")).map_or("-", |(_, t)| t.split(';').next().unwrap_or("-"));
            v.push((format!("Marimea: {}; {}", size.trim(), field(r, "ceasul rularii ").map_or(String::from("ceasul rularii -"), |c| format!("ceasul rularii {}", c))), DIM));
        }
        (None, Some(_)) => v.push((String::from("Pe disc nu e niciun punct de antrenare #513 (nicio antrenare scrisa inca)."), GOLD)),
        _ => v.push((String::from("Shell-ul nu a dat randul punctului (vezi randurile de mai jos)."), GOLD)),
    }
    match rows.iter().find(|r| r.contains(": proba: ")) {
        Some(r) if r.contains("niciun ") => v.push((String::from("Proba (punct-proba.ck): niciuna pe disc"), DIM)),
        Some(r) => v.push((format!("Proba (punct-proba.ck, nu se numara): pasul {}", field(r, ": pasul ").unwrap_or("?")), DIM)),
        None => {}
    }
    v
}

/// `text` cut into lines of at most `max` characters, at spaces where it can.
fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in raw.split(' ') {
            let mut word = String::from(word);
            while word.chars().count() > max {
                if !line.is_empty() {
                    out.push(core::mem::take(&mut line));
                }
                let head: String = word.chars().take(max).collect();
                word = word.chars().skip(max).collect();
                out.push(head);
            }
            if line.chars().count() + 1 + word.chars().count() > max && !line.is_empty() {
                out.push(core::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        out.push(line);
    }
    out
}

struct View {
    plain: Vec<(String, u32)>,
    rows: Vec<String>,
    top: usize,
    status: String,
    shell: Shell,
}

impl View {
    fn read(&mut self, win: &Window, c: &mut Canvas) {
        self.plain = alloc::vec![(String::from("Citesc punctul de pe disc (un punct mare: pana la ~1 minut)..."), DIM)];
        self.rows.clear();
        self.top = 0;
        self.draw(win, c);
        match run(&mut self.shell, win, c, Q) {
            Ok(out) => {
                let rows: Vec<&str> = out.lines().filter(|l| l.starts_with(Q)).collect();
                self.plain = summary(&rows);
                for r in &rows {
                    let r = r.strip_prefix(Q).and_then(|r| r.strip_prefix(": ")).unwrap_or(r);
                    self.rows.extend(wrap(r, CHARS));
                }
                if rows.is_empty() {
                    self.rows.extend(wrap(&out, CHARS));
                }
                self.status = format!("citit: {} randuri (nimic scris)", rows.len());
                for (t, _) in &self.plain {
                    println!("kronos-antrenare: {}", t);
                }
            }
            Err(_) if self.shell.quit => return,
            Err(e) => {
                self.plain = alloc::vec![(format!("Nu am putut citi: {}", e), GOLD)];
                self.status = String::from("r = citeste din nou");
                println!("kronos-antrenare: nu am putut citi: {}", e);
            }
        }
        self.draw(win, c);
    }

    fn draw(&self, win: &Window, c: &mut Canvas) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Antrenare Kronos", GOLD, 2);
        c.text(16, 36, "Doar de citit: ce punct de antrenare e pe discul propriu. De aici nu porneste nimic.", DIM, 1);
        c.text(16, 50, "Pornirea unei antrenari cere \"da\"-ul lui Adrian si se face doar din lista noptii.", DIM, 1);
        c.fill(0, 66, W, 1, RULE);
        for (i, (t, col)) in self.plain.iter().take(8).enumerate() {
            c.text(16, 76 + i * 18, &t.chars().take(CHARS).collect::<String>(), *col, 1);
        }
        c.fill(0, TOP - 14, W, 1, RULE);
        c.text(16, TOP - 10, "Randurile din shell (antrenare punct-513):", GREY, 1);
        for (i, line) in self.rows.iter().skip(self.top).take(LINES).enumerate() {
            c.text(16, TOP + 4 + i * LINE, line, DIM, 1);
        }
        if self.rows.len() > LINES {
            let shown = format!("{}-{} din {}", self.top + 1, (self.top + LINES).min(self.rows.len()), self.rows.len());
            c.text(W - 16 - shown.len() * 6, TOP - 10, &shown, GREY, 1);
        }
        c.fill(0, BAR_Y - 4, W, 1, RULE);
        let bar = format!("r citeste din nou  Sus/Jos randurile  Esc inchide    {}", self.status);
        c.text(16, BAR_Y + 6, &bar.chars().take(CHARS).collect::<String>(), GREY, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Kronos - antrenare (doar de citit)", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("kronos-antrenare: nu pot deschide fereastra: {}", error_text(e));
            return 2;
        }
    };
    // SAFETY: one window per program; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut v = View { plain: Vec::new(), rows: Vec::new(), top: 0, status: String::new(), shell: Shell { id: 0, pending: false, quit: false } };
    v.read(&win, &mut c);
    while !v.shell.quit {
        let Some(e) = win.wait_event() else { break };
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key('r') | Event::Key('R') => {
                v.read(&win, &mut c);
                continue;
            }
            Event::Key(KEY_UP) => v.top = v.top.saturating_sub(1),
            Event::Key(KEY_DOWN) if v.top + LINES < v.rows.len() => v.top += 1,
            _ => {}
        }
        v.draw(&win, &mut c);
    }
    println!("kronos-antrenare: fereastra inchisa");
    0
}
