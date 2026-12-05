//! The PDF viewer (P6-TUF-23, v1: the text of each page at its place; drawings, pictures and the fonts' own shapes come
//! in the next steps, see the plan). `pdf <file>` opens the window: n / p (or space / Backspace) = the next / previous
//! page, + / - / 0 = zoom / fit the width, the arrows move, g + number + Enter = go to a page, Esc closes.
//! From the terminal or the agent: `pdf info <file>`, `pdf text <file> [page] [--in <file.txt>]`.
//! Inspiration (ideas only): the simple document viewers of desktop systems (one page, next / previous, zoom).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../pdf.rs"]
#[allow(dead_code)]
mod pdf;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, GLYPH_W, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};
use pdf::{Doc, Glyph};

cyber_user::entry!(main);
// Small blocks from an 8 MiB heap; the file and big streams (1 MiB and more) in kernel regions of their own.
cyber_user::heap_mare!(8 * 1024 * 1024);

const W: usize = 820;
const H: usize = 620;
const BAR_H: usize = 26;
const VIEW_H: usize = H - BAR_H;
const MAX_FILE: usize = 64 * 1024 * 1024;

const BG: u32 = 0x00_52_58_60;
const PAPER: u32 = 0x00_FF_FF_FF;
const SHADOW: u32 = 0x00_38_3C_42;
const INK: u32 = 0x00_10_10_10;
const BAR: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;

static mut PIXELS: [u32; W * H] = [0; W * H];

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: fisier prea mare ({} octeti)", path, size));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut data = alloc::vec![0u8; size as usize];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    data.truncate(at);
    Ok(data)
}

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    let r = create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let n = if data.is_empty() { 0 } else { write(fd as u64, data) };
    close(fd);
    if n < 0 || n as usize != data.len() {
        return Err(format!("{}: scrierea nu a mers", path));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

fn load(path: &str) -> Result<Doc, String> {
    let data = read_file(path)?;
    Doc::open(data).map_err(|e| format!("{}: {}", path, e))
}

struct Viewer {
    doc: Doc,
    name: String,
    /// P6-TUF-65: the whole path, for Kronos' summary (`k`).
    path: String,
    page: usize,
    glyphs: Vec<Glyph>,
    /// Pixels per point; None = fit the page's width.
    zoom: Option<f64>,
    scroll: (i64, i64),
    goto: Option<String>,
}

impl Viewer {
    fn show(&mut self, i: usize) {
        self.page = i.min(self.doc.pages.len() - 1);
        self.glyphs = pdf::page_glyphs(&self.doc, self.page);
        self.scroll = (0, 0);
        println!("pdf: pagina {} din {}: {} litere", self.page + 1, self.doc.pages.len(), self.glyphs.len());
    }

    fn page_size(&self) -> (f64, f64) {
        let m = self.doc.pages[self.page].media;
        let (w, h) = (m[2] - m[0], m[3] - m[1]);
        if self.doc.pages[self.page].rotate.rem_euclid(180) == 90 { (h, w) } else { (w, h) }
    }

    fn scale(&self) -> f64 {
        self.zoom.unwrap_or_else(|| (W as f64 - 40.0) / self.page_size().0.max(1.0))
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        if let Some(g) = &mut self.goto {
            match k {
                '0'..='9' if g.len() < 6 => g.push(k),
                '\u{8}' => {
                    g.pop();
                }
                '\n' => {
                    let n = g.parse::<usize>().unwrap_or(0);
                    self.goto = None;
                    if n >= 1 {
                        self.show(n - 1);
                    }
                }
                _ => self.goto = None,
            }
            return true;
        }
        let s = self.scale();
        match k {
            '\u{1b}' | 'q' => return false,
            'n' | ' ' if self.page + 1 < self.doc.pages.len() => self.show(self.page + 1),
            'p' | '\u{8}' if self.page > 0 => self.show(self.page - 1),
            '+' | '=' => self.zoom = Some((s * 1.25).min(8.0)),
            '-' => self.zoom = Some((s / 1.25).max(0.2)),
            '0' => {
                self.zoom = None;
                self.scroll = (0, 0);
            }
            'g' => self.goto = Some(String::new()),
            // P6-TUF-65 (coada #63): Kronos summarises the document in its own window.
            'k' => {
                let r = cyber_user::spawn_with("/bin/kronos", &format!("--rezuma={}", self.path));
                println!("pdf: k: rezumatul cu Kronos{}", if r < 0 { format!(" nu porneste: {}", error_text(r)) } else { String::new() });
            }
            KEY_DOWN => self.scroll.1 += 80,
            KEY_UP => self.scroll.1 -= 80,
            KEY_RIGHT => self.scroll.0 += 80,
            KEY_LEFT => self.scroll.0 -= 80,
            _ => {}
        }
        true
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, VIEW_H, BG);
        let s = self.scale();
        let (pw, ph) = self.page_size();
        let (sw, sh) = ((pw * s) as i64, (ph * s) as i64);
        let max_y = (sh + 40 - VIEW_H as i64).max(0);
        let max_x = (sw + 40 - W as i64).max(0);
        self.scroll = (self.scroll.0.clamp(0, max_x), self.scroll.1.clamp(0, max_y));
        let left = if sw + 40 <= W as i64 { (W as i64 - sw) / 2 } else { 20 - self.scroll.0 };
        let top = 20 - self.scroll.1;
        let clip = |v: i64, hi: usize| v.clamp(0, hi as i64) as usize;
        let (x0, y0, x1, y1) = (clip(left, W), clip(top, VIEW_H), clip(left + sw, W), clip(top + sh, VIEW_H));
        if x1 > x0 && y1 > y0 {
            c.fill(clip(left + 4, W), clip(top + 4, VIEW_H), x1.saturating_sub(clip(left + 4, W)) + 4, y1.saturating_sub(clip(top + 4, VIEW_H)) + 4, SHADOW);
            c.fill(x0, y0, x1 - x0, y1 - y0, PAPER);
        }
        let page = &self.doc.pages[self.page];
        let m = page.media;
        let rot = page.rotate.rem_euclid(360);
        for g in &self.glyphs {
            // PDF space (y up, from the media box) -> the page turned by /Rotate -> pixels.
            let (px, py) = (g.x - m[0], g.y - m[1]);
            let (rx, ry) = match rot {
                90 => (py, px),
                180 => (pw - px, py),
                270 => (pw - py, ph - px),
                _ => (px, ph - py),
            };
            let (rx, ry) = if rot == 90 || rot == 180 { (rx, ph - ry) } else { (rx, ry) };
            let px_size = g.size * s;
            // Our font: 5 x 7 pixels for the capitals, so the scale is chosen by the glyph's width on the page.
            let k = ((g.w.max(g.size * 0.45) * s) / (GLYPH_W as f64 + 1.0)).max(1.0) as usize;
            let k = k.min((px_size / 7.0).max(1.0) as usize).max(1);
            let x = left + (rx * s) as i64;
            let y = top + (ry * s) as i64 - 7 * k as i64 - 1;
            if x < 0 || y < 0 || x >= W as i64 || y + 10 * k as i64 >= VIEW_H as i64 {
                continue;
            }
            c.text(x as usize, y as usize, &g.text, INK, k);
        }
        c.fill(0, VIEW_H, W, BAR_H, BAR);
        let info = match &self.goto {
            Some(g) => format!("mergi la pagina: {}_  (Enter)", g),
            None => format!(
                "{}   pagina {} / {}   {}%   n/p pagina  +/-/0 marire  g salt  k rezumat  Esc{}",
                self.name,
                self.page + 1,
                self.doc.pages.len(),
                (s * 100.0 * 72.0 / 96.0) as u32,
                if self.doc.repaired { "   (fisier reparat la citire)" } else { "" }
            ),
        };
        c.text(8, VIEW_H + 9, &info, TEXT, 1);
        win.present_all(c);
    }
}

fn info(path: &str) -> Result<String, String> {
    let doc = load(path)?;
    let m = doc.pages[0].media;
    let mut s = format!("pdf: {}: PDF {}, {} pagini, prima {}x{} pt", path, doc.version, doc.pages.len(), (m[2] - m[0]) as i64, (m[3] - m[1]) as i64);
    for (key, label) in [("Title", "titlu"), ("Author", "autor"), ("Producer", "facut cu")] {
        if let Some(v) = doc.info(key).filter(|v| !v.trim().is_empty()) {
            s.push_str(&format!(", {} \"{}\"", label, v.trim()));
        }
    }
    if doc.repaired {
        s.push_str(", tabela xref stricata: obiectele gasite prin cautare");
    }
    Ok(s)
}

fn text(path: &str, page: Option<usize>) -> Result<String, String> {
    let doc = load(path)?;
    let pages: Vec<usize> = match page {
        Some(p) if p >= 1 && p <= doc.pages.len() => alloc::vec![p - 1],
        Some(p) => return Err(format!("{}: nu exista pagina {} (sunt {})", path, p, doc.pages.len())),
        None => (0..doc.pages.len()).collect(),
    };
    let mut out = String::new();
    for i in pages {
        out.push_str(&format!("--- pagina {} ---\n", i + 1));
        for line in pdf::page_lines(&pdf::page_glyphs(&doc, i)) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    Ok(out)
}

fn cli(args: &[&str]) -> i64 {
    let r = match args {
        ["info", path] => info(path),
        ["text", path, rest @ ..] => {
            let mut page = None;
            let mut to = None;
            let mut i = 0;
            while i < rest.len() {
                if rest[i] == "--in" {
                    to = rest.get(i + 1).copied();
                    i += 2;
                } else {
                    page = rest[i].parse::<usize>().ok().or(Some(0));
                    i += 1;
                }
            }
            text(path, page).and_then(|t| match to {
                Some(f) => write_new(f, t.as_bytes()).map(|_| format!("pdf: textul din {} scris in {} ({} octeti)", path, f, t.len())),
                None => Ok(t.trim_end().to_string()),
            })
        }
        _ => Err(String::from("folosire: pdf <fisier> | pdf info <fisier> | pdf text <fisier> [pagina] [--in <fisier.txt>]")),
    };
    match r {
        Ok(s) => {
            println!("{}", s);
            0
        }
        Err(e) => {
            println!("pdf: {}", e);
            1
        }
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.len() != 1 {
        return cli(&args);
    }
    let path = args[0];
    let doc = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("pdf: {}", e);
            return 1;
        }
    };
    let win = match Window::open("PDF", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("pdf: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    let mut v = Viewer { doc, name, path: path.to_string(), page: 0, glyphs: Vec::new(), zoom: None, scroll: (0, 0), goto: None };
    v.show(0);
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => v.key(k),
            _ => true,
        };
        if !go_on {
            break;
        }
        v.draw(&mut c, &win);
    }
    0
}
