//! Presentations (P6-TUF-96, row 7 of the TUF lab queue, plan step 5.3 ".pptx (vedere)"): PowerPoint files shown
//! slide by slide over the whole screen, read and drawn by `pptx.rs` (written from the public ECMA-376 format).
//!   diapozitive <fisier.pptx>                      the show, from the first visible slide
//!   diapozitive info <fisier.pptx>                 the size and the title of each slide
//!   diapozitive text <fisier.pptx> [n]             the text of all slides (or of slide n), with the notes
//!   diapozitive poza <fisier.pptx> <n> <iesire.png> [latime]   slide n drawn into a new PNG (1280 wide by default;
//!                                                  never over an existing file)
//!   diapozitive forme <fisier.pptx> <n>            slide n's own shapes: number, kind, name, place (cm), text
//!   diapozitive editeaza <fisier.pptx> <iesire.pptx> <schimbare>...   (P6-TUF-126) the changes in order, saved into a
//!                                                  new file (never over one); everything not changed stays byte for byte:
//!       text <n> <forma> <text>    the text of a shape (a '|' starts a new paragraph)
//!       muta <n> <forma> <x> <y>   a shape to x, y (cm from the top left corner)
//!       copie <n>                  a copy of slide n, put after it
//!       sterge <n>                 slide n taken away (with its speaker notes)
//!   diapozitive compara <a.pptx> <b.pptx>         the parts that differ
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
#[path = "../pptx_edit.rs"]
mod pptx_edit;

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

/// EMU (914 400 an inch) as centimetres, one decimal.
fn cm(emu: i64) -> String {
    let t = (emu * 10 + if emu >= 0 { 180_000 } else { -180_000 }) / 360_000;
    format!("{}{},{}", if t < 0 { "-" } else { "" }, t.abs() / 10, t.abs() % 10)
}

fn shapes(path: &str, n: usize) -> i64 {
    let r = poze::read_file(path).and_then(|d| pptx_edit::Pptx::open(&d)).and_then(|p| p.shapes(n));
    match r {
        Ok(list) => {
            println!("diapozitive: diapozitiva {}: {} forme", n, list.len());
            for (k, s) in list.iter().enumerate() {
                let at = s.at.map_or(String::from("locul din aspect"), |(x, y)| format!("{} x {} cm", cm(x), cm(y)));
                let text = s.text.as_deref().map_or(String::new(), |t| format!(" „{}”", t.replace('\n', " | ")));
                println!("diapozitive:   {}. {} „{}”, {}{}", k + 1, s.kind, s.name, at, text);
            }
            0
        }
        Err(e) => {
            println!("diapozitive: {}: {}", path, e);
            1
        }
    }
}

fn number(w: &str) -> Result<usize, String> {
    w.parse().map_err(|_| format!("„{}” nu e un numar", w))
}

/// Centimetres ("2,5" or "2.5") as EMU.
fn emu(w: &str) -> Result<i64, String> {
    let w = w.replace(',', ".");
    let (i, f) = w.split_once('.').unwrap_or((&w, ""));
    let neg = i.starts_with('-');
    let i: i64 = i.trim_start_matches('-').parse().map_err(|_| format!("„{}” nu e o lungime in cm", w))?;
    let mut frac = 0i64;
    let mut scale = 360_000i64;
    for c in f.chars().take(5) {
        let d = c.to_digit(10).ok_or_else(|| format!("„{}” nu e o lungime in cm", w))? as i64;
        scale /= 10;
        frac += d * scale;
    }
    let v = i * 360_000 + frac;
    Ok(if neg { -v } else { v })
}

fn edit(input: &str, out: &str, ops: &[&str]) -> i64 {
    let run = || -> Result<usize, String> {
        let data = poze::read_file(input)?;
        let mut p = pptx_edit::Pptx::open(&data)?;
        let mut i = 0;
        let mut done = 0;
        while i < ops.len() {
            let need = match ops[i] {
                "text" => 3,
                "muta" => 4,
                "copie" | "sterge" => 1,
                o => return Err(format!("schimbare necunoscuta: {}", o)),
            };
            let w = ops.get(i + 1..i + 1 + need).ok_or_else(|| format!("{}: lipsesc argumente", ops[i]))?;
            match ops[i] {
                "text" => {
                    p.set_text(number(w[0])?, number(w[1])?, &w[2].replace('|', "\n"))?;
                    println!("diapozitive: diapozitiva {}, forma {}: text nou", w[0], w[1]);
                }
                "muta" => {
                    p.move_to(number(w[0])?, number(w[1])?, emu(w[2])?, emu(w[3])?)?;
                    println!("diapozitive: diapozitiva {}, forma {}: mutata la {} x {} cm", w[0], w[1], w[2], w[3]);
                }
                "copie" => {
                    let k = p.duplicate(number(w[0])?)?;
                    println!("diapozitive: copia diapozitivei {} e diapozitiva {}", w[0], k);
                }
                _ => {
                    p.delete(number(w[0])?)?;
                    println!("diapozitive: diapozitiva {} stearsa", w[0]);
                }
            }
            i += 1 + need;
            done += 1;
        }
        let bytes = p.save()?;
        // What was saved must read back, as a package and as a presentation.
        pptx_edit::Pptx::open(&bytes)?;
        pptx::read(&bytes).map_err(|e| format!("fisierul facut nu se reciteste: {}", e))?;
        write_new(out, &bytes)?;
        Ok(done)
    };
    match run() {
        Ok(n) => {
            println!("diapozitive: {} schimbari salvate in {}", n, out);
            0
        }
        Err(e) => {
            println!("diapozitive: {} (nimic scris)", e);
            1
        }
    }
}

fn compare(a: &str, b: &str) -> i64 {
    match poze::read_file(a).and_then(|x| poze::read_file(b).and_then(|y| pptx_edit::differences(&x, &y))) {
        Ok(d) if d.is_empty() => {
            println!("diapozitive: la fel (toate partile)");
            0
        }
        Ok(d) => {
            for l in &d {
                println!("diapozitive: {}", l);
            }
            println!("diapozitive: {} parti diferite", d.len());
            0
        }
        Err(e) => {
            println!("diapozitive: {}", e);
            1
        }
    }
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
        ["forme", f, n] => shapes(f, n.parse().unwrap_or(0)),
        ["editeaza", f, out, ops @ ..] if !ops.is_empty() => edit(f, out, ops),
        ["compara", x, y] => compare(x, y),
        [f] if !matches!(*f, "info" | "text" | "poza" | "forme" | "editeaza" | "compara") => show(f),
        _ => {
            println!("folosire: diapozitive <fisier.pptx> | info <fisier> | text <fisier> [n] | poza <fisier> <n> <iesire.png> [latime] | forme <fisier> <n> | editeaza <fisier> <iesire.pptx> (text n forma text | muta n forma x y | copie n | sterge n)... | compara <a> <b>");
            1
        }
    }
}
