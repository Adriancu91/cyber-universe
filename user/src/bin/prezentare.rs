//! The slideshow (P6-TUF-57, coada #55 of the TUF lab): the pictures of a folder, one after another, over the whole
//! screen. `prezentare [folder | picture] [--secunde N]`: a picture starts the show at it, in its folder; without an
//! argument, the first folder with pictures among /usb/poze, /usb, /disk/poze, /disk. Each picture fits the screen
//! (aspect kept, centred on black) and stays N seconds (5 at first). Keys: Space = pause / go on, Right or n = next,
//! Left or p = previous, + / - = longer / shorter, Home / End = first / last, Esc or q = end. A click = next.
//! The name and number show at the bottom for 3 s after each change (and while paused).
//! Inspiration (ideas only): the slideshow of desktop photo viewers; no code from them.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
mod png;
#[path = "../jpeg.rs"]
mod jpeg;
#[path = "../bmp.rs"]
mod bmp;
#[path = "../poze.rs"]
mod poze;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, Window};
use cyber_user::{error_text, println};
use png::Picture;

cyber_user::entry!(main);

// Pictures (decoded: 4 bytes a pixel) and the screen-sized canvas live in kernel regions of their own (`heap_mare`).
cyber_user::heap_mare!(8 * 1024 * 1024);

const BLACK: u32 = 0x00_00_00_00;
const CAPTION_BG: u32 = 0x00_18_1C_22;
const WHITE: u32 = 0x00_FF_FF_FF;
const DIM: u32 = 0x00_A0_A8_B0;
const STEPS: [u64; 7] = [2, 3, 5, 8, 10, 15, 30];
/// How long the caption stays after a change (ms).
const CAPTION_MS: u64 = 3000;

struct Show {
    dir: String,
    names: Vec<String>,
    index: usize,
    picture: Option<Picture>,
    error: String,
    seconds: u64,
    paused: bool,
    /// Uptime (ms) when the current picture was shown and when the caption goes away.
    shown_at: u64,
    caption_until: u64,
}

fn now_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

impl Show {
    fn path(&self) -> String {
        format!("{}/{}", self.dir.trim_end_matches('/'), self.names[self.index])
    }

    fn load(&mut self) {
        let path = self.path();
        match poze::read_file(&path).and_then(|d| poze::decode(&d)) {
            Ok(p) => {
                println!("prezentare: {}/{} {} ({}x{})", self.index + 1, self.names.len(), self.names[self.index], p.width, p.height);
                self.picture = Some(p);
                self.error.clear();
            }
            Err(e) => {
                println!("prezentare: {}/{} {}: {}", self.index + 1, self.names.len(), self.names[self.index], e);
                self.picture = None;
                self.error = e;
            }
        }
        self.shown_at = now_ms();
        self.caption_until = self.shown_at + CAPTION_MS;
    }

    fn go(&mut self, to: usize) {
        if self.names.is_empty() {
            return;
        }
        self.index = to % self.names.len();
        self.load();
    }

    fn step(&mut self, forward: bool) {
        let n = self.names.len().max(1);
        self.go(if forward { self.index + 1 } else { self.index + n - 1 });
    }

    fn set_seconds(&mut self, longer: bool) {
        let at = STEPS.iter().position(|&s| s >= self.seconds).unwrap_or(STEPS.len() - 1);
        let at = if longer { (at + 1).min(STEPS.len() - 1) } else { at.saturating_sub(1) };
        self.seconds = STEPS[at];
        self.caption_until = now_ms() + CAPTION_MS;
        println!("prezentare: {} s pe poza", self.seconds);
    }

    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' | 'q' => return false,
            ' ' => {
                self.paused = !self.paused;
                self.shown_at = now_ms();
                self.caption_until = now_ms() + CAPTION_MS;
                println!("prezentare: {}", if self.paused { "pauza" } else { "merge mai departe" });
            }
            KEY_RIGHT | 'n' | '\n' => self.step(true),
            KEY_LEFT | 'p' | '\u{8}' => self.step(false),
            KEY_HOME => self.go(0),
            KEY_END => self.go(self.names.len().saturating_sub(1)),
            '+' | '=' => self.set_seconds(true),
            '-' => self.set_seconds(false),
            _ => {}
        }
        true
    }

    /// The next picture when its time is up; true when something changed on screen.
    fn tick(&mut self) -> bool {
        let now = now_ms();
        if !self.paused && self.names.len() > 1 && now >= self.shown_at + self.seconds * 1000 {
            self.step(true);
            return true;
        }
        // The caption just went away.
        now >= self.caption_until && now < self.caption_until + 250
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        let (w, h) = (c.width, c.height);
        c.fill(0, 0, w, h, BLACK);
        match &self.picture {
            Some(p) if p.width > 0 && p.height > 0 => {
                // Fit: the larger of the two ratios decides; nearest pixel, in 1/1024 steps.
                let scale = ((w as u64 * 1024) / p.width as u64).min((h as u64 * 1024) / p.height as u64).max(1);
                let (sw, sh) = (((p.width as u64 * scale) / 1024).max(1) as usize, ((p.height as u64 * scale) / 1024).max(1) as usize);
                let (left, top) = ((w - sw.min(w)) / 2, (h - sh.min(h)) / 2);
                for y in 0..sh.min(h) {
                    let py = ((y as u64 * 1024) / scale).min(p.height as u64 - 1) as usize;
                    let src = &p.pixels[py * p.width..(py + 1) * p.width];
                    let row = &mut c.pixels[(top + y) * w + left..(top + y) * w + left + sw.min(w)];
                    for (x, out) in row.iter_mut().enumerate() {
                        *out = src[((x as u64 * 1024) / scale).min(p.width as u64 - 1) as usize];
                    }
                }
            }
            _ => {
                let msg = if self.names.is_empty() { "nicio poza in dosar".to_string() } else { self.error.clone() };
                c.text(40, h / 2, &msg, WHITE, 2);
            }
        }
        if self.paused || now_ms() < self.caption_until || self.picture.is_none() {
            let name = self.names.get(self.index).map(String::as_str).unwrap_or("");
            let state = if self.paused { "pauza (Spatiu = mai departe)".to_string() } else { format!("{} s pe poza", self.seconds) };
            let caption = format!("{} / {}   {}   {}", self.index + 1, self.names.len(), name, state);
            let help = "Spatiu = pauza   sageti = alta poza   + / - = mai mult / mai putin   Esc = iesire";
            c.fill(0, h - 44, w, 44, CAPTION_BG);
            c.text(16, h - 38, &caption, WHITE, 2);
            c.text(16, h - 14, help, DIM, 1);
        }
        win.present_all(c);
    }
}

fn main() -> i64 {
    let mut args = cyber_user::args().skip(1);
    let mut target: Option<String> = None;
    let mut seconds = 5u64;
    while let Some(a) = args.next() {
        if a == "--secunde" {
            seconds = args.next().and_then(|s| s.parse().ok()).filter(|s| (1..=3600).contains(s)).unwrap_or(5);
        } else {
            target = Some(a.to_string());
        }
    }
    // A folder, a picture in its folder, or the first folder that has pictures.
    let (dir, first) = match target {
        Some(t) if cyber_user::stat(&t) == cyber_user::E_IS_DIR => (t, String::new()),
        Some(t) => match t.rsplit_once('/') {
            Some((d, f)) => (if d.is_empty() { "/".to_string() } else { d.to_string() }, f.to_string()),
            None => ("/".to_string(), t),
        },
        None => {
            let dir = ["/usb/poze", "/usb", "/disk/poze", "/disk"].into_iter().find(|d| !poze::pictures_in(d).is_empty()).unwrap_or("/usb");
            (dir.to_string(), String::new())
        }
    };
    let names = poze::pictures_in(&dir);
    let index = names.iter().position(|n| *n == first).unwrap_or(0);
    println!("prezentare: {} poze in {}, {} s pe poza", names.len(), dir, seconds);
    let win = match Window::open_full("Prezentare") {
        Ok(w) => w,
        Err(e) => {
            println!("prezentare: nu pot deschide ecranul ({})", error_text(e));
            return 1;
        }
    };
    let mut pixels = alloc::vec![0u32; win.width * win.height];
    let mut c = Canvas::new(win.width, win.height, &mut pixels);
    let mut s = Show { dir, names, index, picture: None, error: String::new(), seconds, paused: false, shown_at: now_ms(), caption_until: 0 };
    if !s.names.is_empty() {
        s.load();
    }
    s.draw(&mut c, &win);
    loop {
        match win.wait_event_for(200) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) => {
                if !s.key(k) {
                    break;
                }
            }
            Ok(Some(Event::Click { buttons, .. })) if buttons & 1 != 0 => s.step(true),
            Ok(_) => {
                if !s.tick() {
                    continue;
                }
            }
        }
        s.draw(&mut c, &win);
    }
    println!("prezentare: inchisa");
    0
}
