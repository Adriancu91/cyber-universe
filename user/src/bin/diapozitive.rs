//! Presentations (P6-TUF-96, row 7 of the TUF lab queue, plan step 5.3 ".pptx (vedere)"): PowerPoint files shown
//! slide by slide over the whole screen, read and drawn by `pptx.rs` (written from the public ECMA-376 format).
//!   diapozitive <fisier.pptx>                      the show, from the first visible slide
//!   diapozitive info <fisier.pptx>                 the size and the title of each slide
//!   diapozitive text <fisier.pptx> [n]             the text of all slides (or of slide n), with the notes
//!   diapozitive poza <fisier.pptx> <n> <iesire.png> [latime]   slide n drawn into a new PNG (1280 wide by default;
//!                                                  never over an existing file)
//! Keys in the show: Right, n, Space, Enter or a click = next; Left, p, Backspace = previous;
//! Home / End = first / last; o = the speaker notes on / off; Esc or q = end. Hidden slides are skipped in the show
//! (as presentation programs do) and marked in `info` / `text`. The number and title show at the bottom for 3 s.
//! Inspiration (ideas only): the slide show mode of presentation programs; no code from them.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../jpeg.rs"]
mod jpeg;
#[path = "../bmp.rs"]
mod bmp;
#[path = "../poze.rs"]
#[allow(dead_code)]
mod poze;
#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../png_fa.rs"]
mod png_fa;
#[path = "../../../kernel/src/gfx/font.rs"]
#[allow(dead_code)]
mod font;
#[path = "../pptx.rs"]
#[allow(dead_code)]
mod pptx;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, Window};
use cyber_user::{close, create, error_text, open, println, write};

cyber_user::entry!(main);

// The decoded pictures and the screen-sized pictures live in kernel regions of their own (`heap_mare`).
cyber_user::heap_mare!(8 * 1024 * 1024);

const CAPTION_BG: u32 = 0x00_18_1C_22;
const WHITE: u32 = 0x00_FF_FF_FF;
const DIM: u32 = 0x00_A0_A8_B0;
const CAPTION_MS: u64 = 3000;

fn now_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

fn load(path: &str) -> Result<pptx::Deck, String> {
    let data = poze::read_file(path)?;
    pptx::read(&data).map_err(|e| format!("{}: {}", path, e))
}

/// Writes a new file (refused when the name exists).
fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja (nu scriu peste el)", path));
    }
    let r = create(path, false);
    let fd = if r < 0 { r } else { open(path) };
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let n = write(fd as u64, data);
    close(fd);
    if n != data.len() as i64 {
        return Err(format!("{}: scrierea nu a mers", path));
    }
    Ok(())
}

fn info(path: &str) -> i64 {
    let deck = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("diapozitive: {}", e);
            return 1;
        }
    };
    let hidden = deck.slides.iter().filter(|s| s.hidden).count();
    println!("diapozitive: {}{}", pptx::describe(&deck), if hidden > 0 { format!(", {} ascunse", hidden) } else { String::new() });
    if !deck.theme_fonts.0.is_empty() {
        println!("diapozitive: fonturile temei: {} / {} (aratate cu fontul sistemului)", deck.theme_fonts.0, deck.theme_fonts.1);
    }
    for (i, s) in deck.slides.iter().enumerate() {
        let pics = s.shapes.iter().filter(|x| matches!(x.fill, Some(pptx::Fill::Picture(_)))).count();
        let tables = s.shapes.iter().filter(|x| x.table.is_some()).count();
        println!(
            "diapozitive: {}. {}{} ({} forme, {} poze, {} tabele{})",
            i + 1,
            s.title(),
            if s.hidden { " (ascunsa)" } else { "" },
            s.shapes.len(),
            pics,
            tables,
            if s.notes.is_empty() { "" } else { ", cu notite" }
        );
    }
    0
}

fn text(path: &str, which: Option<usize>) -> i64 {
    let deck = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("diapozitive: {}", e);
            return 1;
        }
    };
    for (i, s) in deck.slides.iter().enumerate() {
        if which.is_some_and(|w| w != i + 1) {
            continue;
        }
        println!("--- diapozitiva {}{}", i + 1, if s.hidden { " (ascunsa)" } else { "" });
        for line in s.text().lines() {
            println!("{}", line);
        }
        if !s.notes.is_empty() {
            println!("notite: {}", s.notes.replace('\n', " / "));
        }
    }
    if which.is_some_and(|w| w == 0 || w > deck.slides.len()) {
        println!("diapozitive: nu exista diapozitiva {} (sunt {})", which.unwrap(), deck.slides.len());
        return 1;
    }
    0
}

fn picture(path: &str, n: usize, out: &str, width: usize) -> i64 {
    let deck = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("diapozitive: {}", e);
            return 1;
        }
    };
    if n == 0 || n > deck.slides.len() {
        println!("diapozitive: nu exista diapozitiva {} (sunt {})", n, deck.slides.len());
        return 1;
    }
    let width = width.clamp(64, 3840);
    let height = ((width as i64 * deck.cy / deck.cx.max(1)) as usize).clamp(16, 2160);
    let mut px = alloc::vec![0u32; width * height];
    let mut cache = pptx::Pictures::new();
    pptx::render(&deck, n - 1, &mut pptx::Surface { w: width, h: height, px: &mut px }, &mut cache);
    match write_new(out, &png_fa::encode(width, height, &px)) {
        Ok(()) => {
            println!("diapozitive: diapozitiva {} -> {} ({}x{})", n, out, width, height);
            0
        }
        Err(e) => {
            println!("diapozitive: {}", e);
            1
        }
    }
}

struct Show {
    deck: pptx::Deck,
    name: String,
    /// The slides shown (hidden ones left out), as indexes into `deck.slides`.
    order: Vec<usize>,
    at: usize,
    notes: bool,
    caption_until: u64,
    cache: pptx::Pictures,
}

impl Show {
    fn go(&mut self, to: usize) {
        if self.order.is_empty() {
            return;
        }
        self.at = to.min(self.order.len() - 1);
        let s = &self.deck.slides[self.order[self.at]];
        println!("diapozitive: {}/{} {}", self.at + 1, self.order.len(), s.title());
        self.caption_until = now_ms() + CAPTION_MS;
        // Only the pictures of the slide on screen stay decoded.
        let keep: Vec<String> = s.shapes.iter().filter_map(|x| if let Some(pptx::Fill::Picture(p)) = &x.fill { Some(p.clone()) } else { None }).collect();
        self.cache.retain(|k, _| keep.contains(k));
    }

    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' | 'q' => return false,
            KEY_RIGHT | 'n' | ' ' | '\n' => self.go(self.at + 1),
            KEY_LEFT | 'p' | '\u{8}' => self.go(self.at.saturating_sub(1)),
            KEY_HOME => self.go(0),
            KEY_END => self.go(self.order.len().saturating_sub(1)),
            'o' => {
                self.notes = !self.notes;
                println!("diapozitive: notitele {}", if self.notes { "aratate" } else { "ascunse" });
            }
            _ => {}
        }
        true
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        let (w, h) = (c.width, c.height);
        match self.order.get(self.at) {
            Some(&i) => pptx::render(&self.deck, i, &mut pptx::Surface { w, h, px: c.pixels }, &mut self.cache),
            None => {
                c.fill(0, 0, w, h, 0);
                c.text(40, h / 2, "toate diapozitivele sunt ascunse", WHITE, 2);
            }
        }
        let slide = self.order.get(self.at).map(|&i| &self.deck.slides[i]);
        if self.notes {
            let notes = slide.map_or("", |s| s.notes.as_str());
            let lines: Vec<&str> = if notes.is_empty() { alloc::vec!["(fara notite)"] } else { notes.lines().take(6).collect() };
            let top = h.saturating_sub(60 + lines.len() * 24);
            c.fill(0, top, w, h - top, CAPTION_BG);
            for (k, l) in lines.iter().enumerate() {
                c.text(16, top + 8 + k * 24, l, WHITE, 2);
            }
        }
        if now_ms() < self.caption_until {
            let title = slide.map(|s| s.title()).unwrap_or_default();
            let caption = format!("{} / {}   {}   ({})", self.at + 1, self.order.len(), title, self.name);
            let help = "sageti / Spatiu = alta diapozitiva   Home / End = prima / ultima   o = notitele   Esc = iesire";
            c.fill(0, h - 44, w, 44, CAPTION_BG);
            c.text(16, h - 38, &caption, WHITE, 2);
            c.text(16, h - 14, help, DIM, 1);
        }
        win.present_all(c);
    }
}

fn show(path: &str) -> i64 {
    let deck = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("diapozitive: {}", e);
            return 1;
        }
    };
    let order: Vec<usize> = (0..deck.slides.len()).filter(|&i| !deck.slides[i].hidden).collect();
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    println!("diapozitive: {} ({}, {} de aratat)", name, pptx::describe(&deck), order.len());
    let win = match Window::open_full("Diapozitive") {
        Ok(w) => w,
        Err(e) => {
            println!("diapozitive: nu pot deschide ecranul ({})", error_text(e));
            return 1;
        }
    };
    let mut pixels = alloc::vec![0u32; win.width * win.height];
    let mut c = Canvas::new(win.width, win.height, &mut pixels);
    let mut s = Show { deck, name, order, at: 0, notes: false, caption_until: 0, cache: pptx::Pictures::new() };
    s.go(0);
    s.draw(&mut c, &win);
    let mut caption_shown = true;
    loop {
        match win.wait_event_for(250) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) => {
                if !s.key(k) {
                    break;
                }
            }
            Ok(Some(Event::Click { buttons, .. })) if buttons & 1 != 0 => s.go(s.at + 1),
            Ok(_) => {
                // Redraw only when the caption has just gone away.
                if !(caption_shown && now_ms() >= s.caption_until) {
                    continue;
                }
            }
        }
        caption_shown = now_ms() < s.caption_until;
        s.draw(&mut c, &win);
    }
    println!("diapozitive: inchisa");
    0
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(|a| a.to_string()).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["info", f] => info(f),
        ["text", f] => text(f, None),
        ["text", f, n] => text(f, Some(n.parse().unwrap_or(0))),
        ["poza", f, n, out] => picture(f, n.parse().unwrap_or(0), out, 1280),
        ["poza", f, n, out, w] => picture(f, n.parse().unwrap_or(0), out, w.parse().unwrap_or(1280)),
        [f] if !matches!(*f, "info" | "text" | "poza") => show(f),
        _ => {
            println!("folosire: diapozitive <fisier.pptx> | info <fisier> | text <fisier> [n] | poza <fisier> <n> <iesire.png> [latime]");
            1
        }
    }
}
