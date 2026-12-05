//! Backups (P6-TUF-41 step 4, coada #39 of the TUF lab): the window over the kernel's `copii` command. It lists the
//! copies on the stick (`/usb/copii`, else `/disk/copii`) with their date and size; the buttons open a terminal that
//! runs `copii acum`, `copii verifica <copie>` or `copii pune-la-loc <copie>` (so every line the kernel writes is
//! visible). Putting a copy back asks "Sigur?" first: a second press within the same choice does it. Up / Down or a
//! click chooses a copy, Esc closes. One file only: `copii pune-la-loc <copie> <fisier>` in the terminal.
//! Inspiration (ideas only): the backup windows of desktop systems (a list, "back up now", "restore").
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window, KEY_DOWN, KEY_UP};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 640;
const H: usize = 420;
const LIST_Y: usize = 70;
const ROW: usize = 22;
const ROWS: usize = 12;
const BTN_Y: usize = H - 70;
const BTN_H: usize = 34;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const PICK: u32 = 0x00_CF_E3_F7;
const BUTTON: u32 = 0x00_20_70_C0;
const ASK: u32 = 0x00_B8_74_10;
const OFF: u32 = 0x00_A8_B4_C0;
const WHITE: u32 = 0x00_FF_FF_FF;

/// (x, width, label) of the three buttons.
const BUTTONS: [(usize, usize, &str); 3] = [(16, 190, "Fa o copie acum"), (222, 160, "Verifica"), (398, 226, "Pune la loc tot")];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// The folder of the copies: the stick's, else the disk's.
fn dir() -> &'static str {
    if cyber_user::stat("/usb/copii") != cyber_user::E_NOT_FOUND {
        "/usb/copii"
    } else {
        "/disk/copii"
    }
}

/// The copies, newest first: (name, size in bytes).
fn copies() -> Vec<(String, i64)> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::list(dir(), &mut buf);
    if n < 0 {
        return Vec::new();
    }
    let text = core::str::from_utf8(&buf[..n as usize]).unwrap_or("");
    let mut v: Vec<(String, i64)> = text
        .lines()
        .filter(|l| l.starts_with("copie-") && l.ends_with(".cc"))
        .map(|l| (String::from(l), cyber_user::stat(&format!("{}/{}", dir(), l))))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

/// "copie-20261205-153000.cc" -> "05.12.2026 15:30".
fn when(name: &str) -> String {
    let d = name.trim_start_matches("copie-");
    match (d.get(0..4), d.get(4..6), d.get(6..8), d.get(9..11), d.get(11..13)) {
        (Some(y), Some(m), Some(dd), Some(h), Some(mi)) => format!("{}.{}.{} {}:{}", dd, m, y, h, mi),
        _ => String::from(name),
    }
}

fn size_text(n: i64) -> String {
    if n < 0 {
        String::from("?")
    } else if n < 1024 * 1024 {
        format!("{} KiB", (n + 1023) / 1024)
    } else {
        format!("{}.{} MiB", n / (1024 * 1024), (n % (1024 * 1024)) * 10 / (1024 * 1024))
    }
}

struct App {
    list: Vec<(String, i64)>,
    pick: usize,
    asking: bool,
    status: String,
}

impl App {
    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Copii de rezerva", TEXT, 2);
        c.text(16, 42, &format!("{}: criptate, verificate dupa scriere; 7 pastrate + una pe saptamana", dir()), DIM, 1);
        if self.list.is_empty() {
            c.text(16, LIST_Y + 6, "Nicio copie inca. \"Fa o copie acum\" face prima (cere cheia: copii cheie).", DIM, 1);
        }
        for (i, (name, size)) in self.list.iter().take(ROWS).enumerate() {
            let y = LIST_Y + i * ROW;
            if i == self.pick {
                c.fill(12, y - 2, W - 24, ROW, PICK);
            }
            c.text(20, y + 2, &when(name), TEXT, 2);
            c.text(250, y + 6, name, DIM, 1);
            c.text(W - 110, y + 6, &size_text(*size), DIM, 1);
        }
        if self.list.len() > ROWS {
            c.text(16, LIST_Y + ROWS * ROW + 2, &format!("... si inca {} (copii in terminal)", self.list.len() - ROWS), DIM, 1);
        }
        for (i, (x, w, label)) in BUTTONS.iter().enumerate() {
            let needs_copy = i > 0;
            let colour = if needs_copy && self.list.is_empty() {
                OFF
            } else if i == 2 && self.asking {
                ASK
            } else {
                BUTTON
            };
            let label = if i == 2 && self.asking { "Sigur? Apasa iar" } else { label };
            c.fill(*x, BTN_Y, *w, BTN_H, colour);
            c.text(x + (w.saturating_sub(label.len() * 12)) / 2, BTN_Y + 9, label, WHITE, 2);
        }
        c.text(16, H - 22, &self.status, DIM, 1);
        win.present_all(c);
    }

    /// Opens a terminal that runs `command`.
    fn run(&mut self, command: &str) {
        let r = cyber_user::spawn_with("/bin/terminal", command);
        self.status = if r < 0 { format!("nu pot porni terminalul: {}", error_text(r)) } else { format!("in terminal: {}", command) };
        println!("copii: {}", self.status);
    }

    fn button(&mut self, i: usize) {
        let chosen = self.list.get(self.pick).map(|c| c.0.clone());
        match (i, chosen) {
            (0, _) => {
                self.asking = false;
                self.run("copii acum");
            }
            (1, Some(name)) => {
                self.asking = false;
                self.run(&format!("copii verifica {}", name));
            }
            (2, Some(name)) if self.asking => {
                self.asking = false;
                self.run(&format!("copii pune-la-loc {}", name));
            }
            (2, Some(name)) => {
                self.asking = true;
                self.status = format!("Sigur? Fisierele din {} iau locul celor de acum (cele vechi merg in cos).", when(&name));
            }
            _ => self.status = String::from("nicio copie aleasa"),
        }
    }
}

fn main() -> i64 {
    if cyber_user::args().nth(1) == Some("lista") {
        let l = copies();
        println!("copii: {} copii in {}", l.len(), dir());
        for (n, s) in l {
            println!("copii:   {}  {}  {}", when(&n), n, size_text(s));
        }
        return 0;
    }
    let win = match Window::open("Copii de rezerva", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("copii: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { list: copies(), pick: 0, asking: false, status: String::from("Sus / Jos sau clic: alege   Esc: inchide") };
    println!("copii: fereastra deschisa ({} copii)", app.list.len());
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key('r') => {
                app.list = copies();
                app.pick = app.pick.min(app.list.len().saturating_sub(1));
                app.status = String::from("lista citita din nou");
            }
            Event::Key(KEY_UP) => {
                app.pick = app.pick.saturating_sub(1);
                app.asking = false;
            }
            Event::Key(KEY_DOWN) => {
                app.pick = (app.pick + 1).min(app.list.len().saturating_sub(1).min(ROWS - 1));
                app.asking = false;
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if (BTN_Y..BTN_Y + BTN_H).contains(&y) {
                    if let Some(i) = BUTTONS.iter().position(|(bx, w, _)| (*bx..bx + w).contains(&x)) {
                        app.button(i);
                    }
                } else if y >= LIST_Y && (y - LIST_Y) / ROW < app.list.len().min(ROWS) {
                    let i = (y - LIST_Y) / ROW;
                    if i != app.pick {
                        app.asking = false;
                    }
                    app.pick = i;
                }
            }
            _ => {}
        }
        app.draw(&mut c, &win);
    }
    0
}
