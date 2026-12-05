//! First start (P6-TUF-34, coada #32 of the TUF lab = O2): one window with five steps, shown by the desktop when the OS
//! starts with no settings file yet (a new stick). Can also be started from the menu at any time (it starts from the
//! settings already saved).
//!   1. Limba si tastatura: the language (only Romanian for now) and the keyboard layout (1 = romana, 2 = engleza);
//!   2. Fusul orar: Left / Right (or the buttons), with the clock shown as it will be;
//!   3. Numele: typed (letters, digits, space, - and .), only for greeting; may stay empty;
//!   4. Reteaua: what the cable network has now (r = look again); Wi-Fi does not exist yet. No password is asked or
//!      saved here: tokens and keys go into the vault (`ajutor seif`);
//!   5. Gata: what will be saved; Termina writes it into the settings (every other line kept).
//! Enter = next (Termina on the last step), Backspace = back (on step 3 it deletes a letter; the Inapoi button always
//! goes back), Esc = later (nothing saved; the desktop asks again at the next start).
//! Inspiration (ideas only): the first-start assistants of phones and desktop systems (a few steps, back / next).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use cyber_user::gfx::{Canvas, Event, KEY_LEFT, KEY_RIGHT, Window};
use cyber_user::net;
use cyber_user::{error_text, println, settings};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 640;
const H: usize = 420;
const STEPS: [&str; 5] = ["Limba si tastatura", "Fusul orar", "Numele tau", "Reteaua", "Gata"];
const MAX_NAME: usize = 32;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BLUE: u32 = 0x00_20_70_C0;
const OFF: u32 = 0x00_DD_E3_EA;
const WHITE: u32 = 0x00_FF_FF_FF;
const GOOD: u32 = 0x00_2E_9E_4F;
const BAD: u32 = 0x00_C0_30_30;

/// Buttons (x, y, w, h).
const BACK: (usize, usize, usize, usize) = (16, H - 52, 120, 36);
const LATER: (usize, usize, usize, usize) = (W - 16 - 150 - 12 - 150, H - 52, 150, 36);
const NEXT: (usize, usize, usize, usize) = (W - 16 - 150, H - 52, 150, 36);
const PICK_RO: (usize, usize, usize, usize) = (32, 150, 260, 44);
const PICK_US: (usize, usize, usize, usize) = (320, 150, 260, 44);
const MINUS: (usize, usize, usize, usize) = (32, 140, 60, 44);
const PLUS: (usize, usize, usize, usize) = (260, 140, 60, 44);
const AGAIN: (usize, usize, usize, usize) = (32, 250, 200, 32);

static mut PIXELS: [u32; W * H] = [0; W * H];

fn inside(r: (usize, usize, usize, usize), x: usize, y: usize) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

struct Setup {
    step: usize,
    ro: bool,
    zone: i32,
    name: String,
}

fn zone_text(z: i32) -> String {
    format!("UTC{}{}", if z < 0 { "-" } else { "+" }, z.unsigned_abs())
}

fn ip_text(ip: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
}

/// What the cable network has now, and whether it works.
fn network() -> (String, bool) {
    match net::info() {
        None => (String::from("Nicio placa de retea cunoscuta (Wi-Fi nu exista inca)."), false),
        Some(i) if i.ip == [0; 4] => (String::from("Placa de retea e gasita, dar nu are adresa: cablul e pus?"), false),
        Some(i) => (format!("Conectat prin cablu: adresa {}, poarta {}, DNS {}.", ip_text(i.ip), ip_text(i.gateway), ip_text(i.dns)), true),
    }
}

fn button(c: &mut Canvas, r: (usize, usize, usize, usize), label: &str, on: bool) {
    c.fill(r.0, r.1, r.2, r.3, if on { BLUE } else { OFF });
    let scale = if label.len() * 12 + 8 <= r.2 { 2 } else { 1 };
    let w = label.len() * 6 * scale;
    c.text(r.0 + (r.2.saturating_sub(w)) / 2, r.1 + (r.3 - 8 * scale) / 2, label, if on { WHITE } else { TEXT }, scale);
}

impl Setup {
    fn draw(&self, c: &mut Canvas, win: &Window, status: &str) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Bun venit in Cyber Universe", TEXT, 2);
        for i in 0..STEPS.len() {
            c.fill(16 + i * 24, 44, 16, 6, if i <= self.step { BLUE } else { OFF });
        }
        c.text(16 + STEPS.len() * 24 + 8, 42, &format!("Pasul {} din {}: {}", self.step + 1, STEPS.len(), STEPS[self.step]), DIM, 1);
        c.text(16, 74, STEPS[self.step], BLUE, 2);
        match self.step {
            0 => {
                c.text(32, 110, "Limba: romana (singura deocamdata).", TEXT, 1);
                c.text(32, 128, "Tastatura (1 sau 2, ori clic):", TEXT, 1);
                button(c, PICK_RO, "1 Romana", self.ro);
                button(c, PICK_US, "2 Engleza (US)", !self.ro);
                c.text(32, 210, "Aranjamentul se aplica de la urmatoarea pornire; se poate schimba din Setari.", DIM, 1);
            }
            1 => {
                c.text(32, 110, "Stanga / Dreapta sau butoanele. Romania: +2 iarna, +3 vara.", TEXT, 1);
                button(c, MINUS, "-", true);
                button(c, PLUS, "+", true);
                c.text(110, 154, &zone_text(self.zone), TEXT, 2);
                let now = cyber_user::time().map_or(String::from("--:--"), |t| format!("{:02}:{:02}", (t.hour as i32 + self.zone).rem_euclid(24), t.minute));
                c.text(32, 210, &format!("Ora va fi: {}", now), TEXT, 2);
            }
            2 => {
                c.text(32, 110, "Cum sa-ti spun? Doar pentru salut; poate ramane gol.", TEXT, 1);
                c.fill(32, 136, W - 64, 40, BLUE);
                c.fill(34, 138, W - 68, 36, WHITE);
                c.text(44, 148, &format!("{}_", self.name), TEXT, 2);
                c.text(32, 190, "Litere, cifre, spatiu, - si . (cel mult 32). Backspace sterge.", DIM, 1);
            }
            3 => {
                let (text, ok) = network();
                c.text(32, 110, &text, if ok { GOOD } else { BAD }, 1);
                c.text(32, 140, "Wi-Fi nu exista inca: merge cablul.", TEXT, 1);
                c.text(32, 158, "Aici nu se cere si nu se salveaza nicio parola. Tokenurile si cheile", TEXT, 1);
                c.text(32, 174, "merg in seif (in terminal: seif creeaza, apoi seif importa; ajutor seif).", TEXT, 1);
                button(c, AGAIN, "r Verifica din nou", false);
            }
            _ => {
                c.text(32, 110, "Se salveaza in setari:", TEXT, 1);
                c.text(48, 132, &format!("tastatura: {}", if self.ro { "romana" } else { "engleza (US)" }), TEXT, 2);
                c.text(48, 160, &format!("fusul orar: {}", zone_text(self.zone)), TEXT, 2);
                c.text(48, 188, &format!("numele: {}", if self.name.is_empty() { "(gol)" } else { &self.name }), TEXT, 2);
                c.text(32, 226, "Totul se poate schimba din Setari. Ajutorul: Start > ajutor.", DIM, 1);
            }
        }
        c.text(16, H - 72, status, DIM, 1);
        button(c, BACK, "Inapoi", false);
        button(c, LATER, "Mai tarziu", false);
        button(c, NEXT, if self.step + 1 == STEPS.len() { "Termina" } else { "Inainte" }, true);
        win.present_all(c);
    }

    fn save(&self) -> Result<&'static str, i64> {
        let mut old = [0u8; 2048];
        let current = settings::read(&mut old);
        let mut text = String::from(if current.is_empty() { "# Setarile Cyber Universe (prima pornire)\n" } else { current });
        let zone = format!("{}{}", if self.zone < 0 { "-" } else { "+" }, self.zone.unsigned_abs());
        let mut out = [0u8; 2200];
        for (key, value) in [("tastatura", if self.ro { "ro" } else { "us" }), ("fus_orar", zone.as_str()), ("nume", self.name.trim())] {
            let n = settings::with(&text, key, value, &mut out).ok_or(-1i64)?;
            text = String::from(core::str::from_utf8(&out[..n]).unwrap_or(""));
        }
        settings::save(text.as_bytes())
    }
}

fn main() -> i64 {
    let mut buf = [0u8; 2048];
    let text = settings::read(&mut buf);
    let fresh = text.is_empty();
    let mut s = Setup {
        step: 0,
        ro: if fresh { true } else { settings::value(text, "tastatura") == Some("ro") },
        zone: if fresh { 2 } else { settings::time_zone(text) },
        name: String::from(settings::value(text, "nume").unwrap_or("")),
    };
    let win = match Window::open("Prima pornire", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("prima-pornire: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    println!("prima-pornire: deschisa ({})", if fresh { "fara setari" } else { "din setarile salvate" });
    let mut status = String::from("Enter: inainte   Backspace: inapoi   Esc: mai tarziu");
    s.draw(&mut c, &win, &status);
    let mut code = 1;
    while let Some(e) = win.wait_event() {
        let (mut next, mut back) = (false, false);
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key('\n') => next = true,
            Event::Key('\u{8}') if s.step == 2 && !s.name.is_empty() => {
                s.name.pop();
            }
            Event::Key('\u{8}') => back = true,
            Event::Key('1') if s.step == 0 => s.ro = true,
            Event::Key('2') if s.step == 0 => s.ro = false,
            Event::Key(KEY_LEFT) if s.step == 1 => s.zone = (s.zone - 1).max(-12),
            Event::Key(KEY_RIGHT) if s.step == 1 => s.zone = (s.zone + 1).min(14),
            Event::Key('r') if s.step == 3 => {}
            Event::Key(k) if s.step == 2 && (k.is_alphanumeric() || " -.".contains(k)) && s.name.len() + k.len_utf8() <= MAX_NAME => s.name.push(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if inside(LATER, x, y) {
                    break;
                }
                next = inside(NEXT, x, y);
                back = inside(BACK, x, y);
                match s.step {
                    0 if inside(PICK_RO, x, y) => s.ro = true,
                    0 if inside(PICK_US, x, y) => s.ro = false,
                    1 if inside(MINUS, x, y) => s.zone = (s.zone - 1).max(-12),
                    1 if inside(PLUS, x, y) => s.zone = (s.zone + 1).min(14),
                    _ => {}
                }
            }
            _ => {}
        }
        if back {
            s.step = s.step.saturating_sub(1);
        }
        if next {
            if s.step + 1 < STEPS.len() {
                s.step += 1;
                println!("prima-pornire: pasul {} ({})", s.step + 1, STEPS[s.step]);
            } else {
                match s.save() {
                    Ok(path) => {
                        println!(
                            "prima-pornire: salvat tastatura {}, fus_orar {}, nume \"{}\" in {}",
                            if s.ro { "ro" } else { "us" },
                            zone_text(s.zone),
                            s.name.trim(),
                            path
                        );
                        code = 0;
                        break;
                    }
                    Err(e) => status = format!("nu pot salva: {}", error_text(e)),
                }
            }
        }
        s.draw(&mut c, &win, &status);
    }
    if code != 0 {
        println!("prima-pornire: mai tarziu (nimic salvat)");
    }
    code
}
