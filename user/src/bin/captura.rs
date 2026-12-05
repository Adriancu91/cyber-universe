//! Screenshots (P6-TUF-18, coada #16 of the TUF lab = O2): the whole screen or the topmost window, saved as a PNG file.
//! The picture leaves out the mouse cursor and this program's own window, so the small window can stay open.
//! `captura` = the window (buttons "Tot ecranul", "Fereastra", a 3-second delay); `captura ecran|fereastra [fisier]
//! [--dupa N]` from the terminal or the agent. Without a file name: `capturi/captura-NNN.png` on the stick (/usb,
//! else /disk), the first free number; a file that exists is never written over.
//! Inspiration (ideas only): the screenshot tools of desktop systems (whole screen / one window / a delay).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../png_fa.rs"]
mod png_fa;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{close, create, error_text, open, println, write};

cyber_user::entry!(main);
// The screen (4 MiB at 1280 x 800) and the PNG work buffers are blocks of 1 MiB and more: kernel regions of their own.
cyber_user::heap_mare!(4 * 1024 * 1024);

const W: usize = 380;
const H: usize = 150;
const BG: u32 = 0x00_F0_F2_F5;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const OFF: u32 = 0x00_90_A0_B0;
const WHITE: u32 = 0x00_FF_FF_FF;

/// Buttons: (x, y, w, h, label, key).
const BUTTONS: [(usize, usize, usize, usize, &str, char); 3] =
    [(12, 14, 170, 40, "Tot ecranul", 'e'), (198, 14, 170, 40, "Fereastra", 'f'), (12, 66, 170, 30, "Peste 3 s", '3')];

static mut PIXELS: [u32; W * H] = [0; W * H];

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja", path));
    }
    let r = create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut at = 0;
    while at < data.len() {
        let n = write(fd as u64, &data[at..(at + 1024 * 1024).min(data.len())]);
        if n <= 0 {
            close(fd);
            return Err(format!("{}: scrierea s-a oprit la {} octeti ({})", path, at, error_text(n)));
        }
        at += n as usize;
    }
    close(fd);
    let _ = cyber_user::sync(path);
    Ok(())
}

/// `capturi/captura-NNN.png` on the stick (or the disk), the first number not taken.
fn next_name() -> Result<String, String> {
    let root = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
    let dir = format!("{}/capturi", root);
    if cyber_user::stat(&dir) == cyber_user::E_NOT_FOUND {
        let r = create(&dir, true);
        if r < 0 {
            return Err(format!("{}: {}", dir, error_text(r)));
        }
    }
    (1..1000).map(|n| format!("{}/captura-{:03}.png", dir, n)).find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND).ok_or(format!("{}: plin (999 capturi)", dir))
}

/// Takes the picture and saves it; the line to show.
fn take(window: bool, path: Option<&str>) -> Result<String, String> {
    let (sw, sh) = cyber_user::screen_size().ok_or("fara ecran")?;
    let mut buf = alloc::vec![0u32; sw * sh];
    let (w, h) = cyber_user::screen_capture(window, &mut buf).map_err(|e| match (window, e) {
        (true, cyber_user::E_NOT_FOUND) => String::from("nicio fereastra de luat (in afara de aceasta)"),
        (_, cyber_user::E_NOT_FOUND) => String::from("ecranul grafic nu e pornit"),
        _ => String::from(error_text(e)),
    })?;
    let png = png_fa::encode(w, h, &buf[..w * h]);
    let path = match path {
        Some(p) => p.to_string(),
        None => next_name()?,
    };
    write_new(&path, &png)?;
    Ok(format!("{}: {}x{}, {} octeti", path, w, h, png.len()))
}

struct App {
    delay: bool,
    status: String,
}

impl App {
    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        for (x, y, w, h, label, key) in BUTTONS {
            let colour = if key == '3' && !self.delay { OFF } else { BUTTON };
            c.fill(x, y, w, h, colour);
            let shown = if key == '3' { if self.delay { "Peste 3 s: da" } else { "Peste 3 s: nu" } } else { label };
            let scale = if shown.len() * 12 + 8 <= w && h >= 40 { 2 } else { 1 };
            c.text(x + (w - shown.len() * 6 * scale) / 2, y + (h - 7 * scale) / 2, shown, WHITE, scale);
        }
        c.text(198, 70, "e / f / 3, Esc inchide", DIM, 1);
        c.text(198, 84, "fara cursor si fara", DIM, 1);
        c.text(198, 96, "aceasta fereastra", DIM, 1);
        let status: String = self.status.chars().take(58).collect();
        c.text(12, 120, &status, TEXT, 1);
        win.present_all(c);
    }

    /// False when the window should close.
    fn key(&mut self, k: char, c: &mut Canvas, win: &Window) -> bool {
        match k {
            '\u{1b}' | 'q' => return false,
            '3' => self.delay = !self.delay,
            'e' | 'f' => {
                if self.delay {
                    self.status = String::from("in 3 secunde...");
                    self.draw(c, win);
                    cyber_user::sleep_ms(3000);
                }
                let r = take(k == 'f', None);
                self.status = match r {
                    Ok(line) => {
                        println!("captura: {}", line);
                        format!("Salvat: {}", line)
                    }
                    Err(e) => {
                        println!("captura: {}", e);
                        e
                    }
                };
            }
            _ => {}
        }
        true
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if let Some(&what) = args.first() {
        let window = match what {
            "ecran" => false,
            "fereastra" => true,
            _ => {
                println!("captura: folosire: captura [ecran|fereastra] [fisier.png] [--dupa N]");
                return 2;
            }
        };
        let mut path = None;
        let mut wait = 0u64;
        let mut i = 1;
        while i < args.len() {
            if args[i] == "--dupa" {
                wait = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0).min(60);
                i += 2;
            } else {
                path = Some(args[i]);
                i += 1;
            }
        }
        if wait > 0 {
            cyber_user::sleep_ms(wait * 1000);
        }
        return match take(window, path) {
            Ok(line) => {
                println!("captura: {}", line);
                0
            }
            Err(e) => {
                println!("captura: {}", e);
                1
            }
        };
    }
    let win = match Window::open("Captura de ecran", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("captura: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { delay: false, status: String::from("Alege ce sa iau.") };
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => app.key(k, &mut c, &win),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                match BUTTONS.iter().find(|b| (b.0..b.0 + b.2).contains(&x) && (b.1..b.1 + b.3).contains(&y)) {
                    Some(b) => app.key(b.5, &mut c, &win),
                    None => true,
                }
            }
            _ => true,
        };
        if !go_on {
            break;
        }
        app.draw(&mut c, &win);
    }
    0
}
