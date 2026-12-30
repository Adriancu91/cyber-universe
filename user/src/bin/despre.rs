//! "Despre sistem" (about this computer, P6-TUF-06): the OS version and the exact hardware in one window: computer
//! model, processor, memory, screen, graphics and network cards, disks, time since boot, temperature (from the kernel,
//! `cyber_user::about`; no serial numbers or network addresses, so a screenshot can be shared).
//! Buttons / keys: "Salveaza" (s) writes the same text to `raport/despre-sistem.txt` on the stick (or on the disk
//! when there is no stick), so `trimite` can send it; "Reia" (f) reads again; q = quit.
//! P6-TUF-08: "Versiunea anterioara" (v, twice) runs `porneste vechi` in a shell of its own (a terminal): the running
//! version and the one kept in `boot/vechi/` swap places; the shell refuses it while the board may be busy.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{close, create, error_text, open, println, remove, write};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 720;
const H: usize = 400;
const BAR_H: usize = 28;
const KEY_X: usize = 12;
const VALUE_X: usize = 190;
const ROW_H: usize = 13;
/// Characters of a value that fit on one row at scale 1.
const VALUE_COLS: usize = (W - VALUE_X - 10) / 6;
const SAVE_TO: [(&str, &str); 2] = [("/usb/raport", "/usb/raport/despre-sistem.txt"), ("/disk/raport", "/disk/raport/despre-sistem.txt")];

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const TITLE: u32 = 0x00_20_50_90;
const WHITE: u32 = 0x00_FF_FF_FF;

const BUTTONS: [(&str, char); 3] = [("Salveaza", 's'), ("Reia", 'f'), ("Versiunea anterioara", 'v')];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct About {
    text: String,
    status: String,
    /// `v` waits for a second press.
    confirm_swap: bool,
}

impl About {
    fn load(&mut self) {
        let mut buf = alloc::vec![0u8; 8 * 1024];
        let n = cyber_user::about(&mut buf);
        if n < 0 {
            self.text.clear();
            self.status = format!("nu pot citi datele: {}", error_text(n));
            return;
        }
        self.text = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
        println!("despre: {} randuri", self.text.lines().count());
        for l in self.text.lines() {
            println!("despre: {}", l);
        }
    }

    /// Writes the text to the first place that takes it.
    fn save(&mut self) {
        let mut last = cyber_user::E_NOT_FOUND;
        for (dir, path) in SAVE_TO {
            let _ = create(dir, true); // may exist; fails when nothing is mounted there
            let r = remove(path);
            let r = if r < 0 && r != cyber_user::E_NOT_FOUND { r } else { create(path, false) };
            let fd = if r < 0 { r } else { open(path) };
            if fd < 0 {
                last = fd;
                continue;
            }
            let n = write(fd as u64, self.text.as_bytes());
            close(fd);
            if n == self.text.len() as i64 {
                let _ = cyber_user::sync(path);
                println!("despre: salvat {} ({} octeti)", path, n);
                let hint = if path.starts_with("/usb/") { " (comanda trimite il duce in hub)" } else { "" };
                self.status = format!("salvat in {}{}", path, hint);
                return;
            }
            last = if n < 0 { n } else { -10 };
        }
        self.status = format!("nu pot salva: {}", error_text(last));
    }

    /// Runs `porneste vechi` in a terminal shell and keeps its answer line.
    fn swap(&mut self) {
        let id = cyber_user::term::open();
        if id < 0 {
            self.status = format!("nu pot deschide un shell: {}", error_text(id));
            return;
        }
        cyber_user::term::write(id, "porneste vechi\nexit\n");
        let mut out = String::new();
        let mut buf = [0u8; 2048];
        for _ in 0..2400 {
            // up to 2 minutes: the kernel and initrd (tens of MiB) are written and read back on the stick
            let n = cyber_user::term::read(id, &mut buf);
            if n < 0 {
                break; // the shell ended
            }
            if n == 0 {
                cyber_user::sleep_ms(50);
                continue;
            }
            out.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
        }
        let answer = out.lines().find(|l| l.starts_with("porneste vechi:")).unwrap_or("porneste vechi: fara raspuns de la shell");
        println!("despre: {}", answer);
        self.status = answer.to_string();
        self.load();
    }

    fn key(&mut self, k: char) -> bool {
        if k != 'v' {
            self.confirm_swap = false;
        }
        match k {
            'v' if !self.confirm_swap => {
                self.confirm_swap = true;
                self.status = "schimb versiunea de acum cu cea de rezerva (boot/vechi/)? apasa v inca o data".to_string();
            }
            'v' => {
                self.confirm_swap = false;
                self.swap();
            }
            'q' | '\u{1b}' => return false,
            's' => self.save(),
            'f' => {
                self.load();
                self.status = "citit din nou".to_string();
            }
            _ => {}
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y < BAR_H {
            let mut bx = 4;
            for (label, k) in BUTTONS {
                let w = label.len() * 12 + 12;
                if (bx..bx + w).contains(&x) {
                    return self.key(k);
                }
                bx += w + 4;
            }
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let mut bx = 4;
        for (label, _) in BUTTONS {
            let w = label.len() * 12 + 12;
            c.fill(bx, 4, w, BAR_H - 6, BUTTON);
            c.text(bx + 6, 6, label, WHITE, 2);
            bx += w + 4;
        }
        let mut y = BAR_H + 8;
        let mut rows: Vec<(&str, &str)> = self.text.lines().filter_map(|l| l.split_once(": ")).collect();
        // The first line ("sistem: Cyber Universe OS x.y.z") is the title.
        if let Some(&(_, name)) = rows.first() {
            c.text(KEY_X, y, name, TITLE, 2);
            y += 26;
            rows.remove(0);
        }
        for (k, v) in rows {
            if y + ROW_H > H - 18 {
                break;
            }
            c.text(KEY_X, y, k, DIM, 1);
            let chars: Vec<char> = v.chars().collect();
            for part in chars.chunks(VALUE_COLS.max(1)) {
                if y + ROW_H > H - 18 {
                    break;
                }
                let s: String = part.iter().collect();
                c.text(VALUE_X, y, &s, TEXT, 1);
                y += ROW_H;
            }
        }
        c.text(6, H - 14, &self.status, DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Despre sistem", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("despre: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut a = About {
        text: String::new(),
        status: "s = salveaza in raport/, f = citeste din nou, v = versiunea anterioara, q = iesire".to_string(),
        confirm_swap: false,
    };
    a.load();
    a.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => a.key(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => a.click(x, y),
            Event::Click { .. } | Event::Ctrl(_) | Event::Resize { .. } | Event::Wheel { .. } => true,
        };
        if !go_on {
            break;
        }
        a.draw(&mut c, &win);
    }
    0
}
