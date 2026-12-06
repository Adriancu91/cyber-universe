//! Help (P6-TUF-33, coada #31 of the TUF lab = O2): short pages in Romanian for every tool, in `/ajutor/<subiect>.txt`
//! (from boot/initrd/ajutor). A page: `# Title`, `cuvinte: ...` (search words), `program: <path> [argument]` (what
//! Enter starts in the window; empty = nothing), an empty line, then the text.
//!   ajutor                       the window: the subjects on the left, the page on the right; typing searches (titles,
//!                                words and text, every word must match), Up/Down choose, Enter starts the page's
//!                                program, Esc clears the search or closes
//!   ajutor lista                 the subjects
//!   ajutor <subiect>             one page (the subject can be shortened: `ajutor fis` = fisiere)
//!   ajutor cauta <cuvinte>       the pages that have every word
//!   ajutor pentru <program>      the window opened at that program's page (P6-TUF-50: what F1 starts)
//!   ajutor pagina <subiect>      the window opened at that page (P6-TUF-75: what the launcher's global search starts;
//!                                one argument with a space, as `spawn_with` passes it, is split the same way)
//! Inspiration (ideas only): `man` / `help` pages and the searchable help windows of desktop systems.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
mod png;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
// 2 MiB: a page picture (400 x 250) and its decoding need about 1 MiB.
cyber_user::heap!(2 * 1024 * 1024);

const DIR: &str = "/ajutor";
const W: usize = 960;
const H: usize = 600;
const BOX_H: usize = 40;
const LEFT_W: usize = 232;
const ROW_H: usize = 15;
const LINE_H: usize = 16;
const TEXT_X: usize = LEFT_W + 14;
const COLS: usize = (W - TEXT_X - 12) / 6;

const BG: u32 = 0x00_F4_F6_F8;
const SIDE: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BLUE: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Page {
    stem: String,
    title: String,
    words: String,
    program: String,
    body: String,
}

fn read_all(path: &str) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    Some(out)
}

fn parse(stem: &str, text: &str) -> Page {
    let mut p = Page { stem: stem.into(), title: stem.into(), words: String::new(), program: String::new(), body: String::new() };
    let mut lines = text.lines();
    let mut in_body = false;
    for l in lines.by_ref() {
        if let Some(t) = l.strip_prefix("# ") {
            p.title = t.trim().into();
        } else if let Some(w) = l.strip_prefix("cuvinte:") {
            p.words = w.trim().into();
        } else if let Some(w) = l.strip_prefix("program:") {
            p.program = w.trim().into();
        } else if l.trim().is_empty() {
            in_body = true;
            break;
        } else {
            p.body.push_str(l);
            p.body.push('\n');
            in_body = true;
            break;
        }
    }
    if in_body {
        for l in lines {
            p.body.push_str(l);
            p.body.push('\n');
        }
    }
    p
}

/// Every page, by title.
fn pages() -> Vec<Page> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let n = cyber_user::list(DIR, &mut buf);
    if n <= 0 {
        return out;
    }
    for name in core::str::from_utf8(&buf[..n as usize]).unwrap_or("").lines() {
        let Some(stem) = name.strip_suffix(".txt") else { continue };
        if let Some(data) = read_all(&format!("{}/{}", DIR, name)) {
            out.push(parse(stem, &String::from_utf8_lossy(&data)));
        }
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

/// P6-TUF-49: lower case without diacritics ("tastatură" finds "tastatura" and back).
fn fold(s: &str) -> String {
    s.chars().map(cyber_user::text::fold_char).collect::<String>()
}

/// How well the words of `query` (every one must match) fit page `p`; 0 = not at all.
fn score(p: &Page, query: &str) -> u32 {
    let (title, words, body) = (fold(&p.title), fold(&p.words), fold(&p.body));
    let mut total = 0;
    let query = fold(query);
    for w in query.split_whitespace() {
        let s = if p.stem.starts_with(w) || title.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(w)) {
            100
        } else if words.split(' ').any(|t| t.starts_with(w)) {
            60
        } else if body.contains(w) {
            10
        } else {
            return 0;
        };
        total += s;
    }
    total
}

/// The pages matching `query`, best first (all of them, by title, when it is empty).
fn search<'a>(all: &'a [Page], query: &str) -> Vec<&'a Page> {
    if query.trim().is_empty() {
        return all.iter().collect();
    }
    let mut hits: Vec<(u32, &Page)> = all.iter().map(|p| (score(p, query), p)).filter(|(s, _)| *s > 0).collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    hits.into_iter().map(|(_, p)| p).collect()
}

/// The page asked for by `name`: the exact subject, the only one it starts, else the best search hit.
fn find<'a>(all: &'a [Page], name: &str) -> Option<&'a Page> {
    let n = fold(name);
    if let Some(p) = all.iter().find(|p| p.stem == n) {
        return Some(p);
    }
    let starts: Vec<&Page> = all.iter().filter(|p| p.stem.starts_with(&n)).collect();
    if starts.len() == 1 {
        return Some(starts[0]);
    }
    search(all, &n).into_iter().next()
}

/// P6-TUF-50: the page of `program` (its name in /bin): the subject with that name, else the page whose `program:` line
/// starts it (with no argument), else none. The settings have several pages; theirs is `setari`.
fn for_program(all: &[Page], program: &str) -> Option<usize> {
    let program = if program == "settings" { "setari" } else { program };
    all.iter().position(|p| p.stem == program).or_else(|| all.iter().position(|p| p.program == program))
}

/// `text` cut into lines of at most `cols` characters, at spaces when possible.
fn wrap(text: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        for word in line.split(' ') {
            if !cur.is_empty() && cur.len() + 1 + word.len() > cols {
                out.push(core::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    out
}

/// Starts the page's program (`/bin/<name> [argument]`).
fn start(p: &Page) -> String {
    let Some((prog, arg)) = (!p.program.is_empty()).then(|| p.program.split_once(' ').unwrap_or((p.program.as_str(), ""))) else {
        return String::from("pagina asta nu are un program de pornit");
    };
    let path = format!("/bin/{}", prog);
    let r = if arg.is_empty() { cyber_user::spawn(&path) } else { cyber_user::spawn_with(&path, arg) };
    let msg = if r < 0 { format!("{}: {}", path, error_text(r)) } else { format!("pornit {}", p.program) };
    println!("ajutor: {}", msg);
    msg
}

struct View {
    query: String,
    pick: usize,
    status: String,
    /// P6-TUF-71: the picture of the page shown (`/ajutor/capturi/<stem>.png`), loaded once per page.
    shot: core::cell::RefCell<(String, Option<png::Picture>)>,
}

/// The picture of page `stem`, if the help has one.
fn load_shot(stem: &str) -> Option<png::Picture> {
    let data = read_all(&format!("{}/capturi/{}.png", DIR, stem))?;
    png::decode(&data).ok()
}

/// Draws `pic` in the box (x, y, w, h), scaled down (never up) to fit, with a thin frame; the height used.
fn draw_shot(c: &mut Canvas, pic: &png::Picture, x: usize, y: usize, w: usize, h: usize) -> usize {
    if pic.width == 0 || pic.height == 0 || w < 40 || h < 40 {
        return 0;
    }
    // Scale in 1/1024 steps: the smaller of the two fits, at most 1.
    let s = (w * 1024 / pic.width).min(h * 1024 / pic.height).min(1024);
    let (dw, dh) = (pic.width * s / 1024, pic.height * s / 1024);
    if dw < 40 || dh < 25 {
        return 0;
    }
    c.fill(x, y, dw + 2, dh + 2, DIM);
    for row in 0..dh {
        let sy = row * pic.height / dh;
        let line = &pic.pixels[sy * pic.width..(sy + 1) * pic.width];
        let at = (y + 1 + row) * c.width + x + 1;
        for col in 0..dw {
            c.pixels[at + col] = line[col * pic.width / dw];
        }
    }
    dh + 2
}

impl View {
    fn draw(&self, all: &[Page], c: &mut Canvas, win: &Window) {
        let hits = search(all, &self.query);
        c.fill(0, 0, W, H, BG);
        c.fill(8, 6, W - 16, BOX_H - 12, WHITE);
        c.text(16, 12, &format!("Cauta in ajutor: {}_", self.query), TEXT, 2);
        c.fill(0, BOX_H, LEFT_W, H - BOX_H, SIDE);
        let rows = (H - BOX_H - 8) / ROW_H;
        let first = self.pick.saturating_sub(rows - 1);
        for (i, p) in hits.iter().enumerate().skip(first).take(rows) {
            let y = BOX_H + 4 + (i - first) * ROW_H;
            if i == self.pick {
                c.fill(4, y, LEFT_W - 8, ROW_H, PICK);
            }
            c.text(10, y + 3, &p.title, TEXT, 1);
        }
        if hits.is_empty() {
            c.text(10, BOX_H + 7, "nimic gasit", DIM, 1);
        }
        if let Some(p) = hits.get(self.pick) {
            c.text(TEXT_X, BOX_H + 8, &p.title, BLUE, 2);
            let mut y = BOX_H + 40;
            for l in wrap(&p.body, COLS) {
                if y + LINE_H > H - 30 {
                    break;
                }
                c.text(TEXT_X, y, &l, TEXT, 1);
                y += LINE_H;
            }
            let mut shot = self.shot.borrow_mut();
            if shot.0 != p.stem {
                *shot = (p.stem.clone(), load_shot(&p.stem));
            }
            if let Some(pic) = &shot.1 {
                draw_shot(c, pic, TEXT_X, y + 4, W - TEXT_X - 12, (H - 44).saturating_sub(y + 4));
            }
            let hint = if p.program.is_empty() { String::from("Sus / Jos: alt subiect   Esc: inchide") } else { format!("Enter: porneste {}   Sus / Jos: alt subiect   Esc: inchide", p.program) };
            c.text(TEXT_X, H - 36, &hint, DIM, 1);
        }
        c.text(TEXT_X, H - 18, &self.status, DIM, 1);
        win.present_all(c);
    }

    /// False when the window should close.
    fn key(&mut self, all: &[Page], k: char) -> bool {
        let count = search(all, &self.query).len();
        match k {
            '\u{1b}' if self.query.is_empty() => return false,
            '\u{1b}' => {
                self.query.clear();
                self.pick = 0;
            }
            '\u{8}' => {
                self.query.pop();
                self.pick = 0;
            }
            '\n' => {
                if let Some(p) = search(all, &self.query).get(self.pick) {
                    self.status = start(p);
                }
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(count.saturating_sub(1)),
            c if cyber_user::text::typed(c) && self.query.len() < 40 => {
                self.query.push(c);
                self.pick = 0;
                let hits = search(all, &self.query);
                println!("ajutor: cautare \"{}\": {} pagini{}", self.query, hits.len(), hits.first().map_or(String::new(), |p| format!(", prima {}", p.stem)));
            }
            _ => {}
        }
        true
    }
}

fn window(all: &[Page], start: Option<(usize, String)>) -> i64 {
    let win = match Window::open("Ajutor", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("ajutor: nu pot deschide fereastra ({}); din terminal: ajutor lista | ajutor <subiect>", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut v = View { query: String::new(), pick: 0, status: String::from("scrie ca sa cauti"), shot: core::cell::RefCell::new((String::new(), None)) };
    if let Some((pick, status)) = start {
        v.pick = pick;
        v.status = status;
    }
    println!("ajutor: fereastra, {} pagini", all.len());
    v.draw(all, &mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key(k) => {
                if !v.key(all, k) {
                    break;
                }
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 && x < LEFT_W && y >= BOX_H + 4 => {
                let rows = (H - BOX_H - 8) / ROW_H;
                let i = v.pick.saturating_sub(rows - 1) + (y - BOX_H - 4) / ROW_H;
                if i < search(all, &v.query).len() {
                    v.pick = i;
                }
            }
            _ => {}
        }
        v.draw(all, &mut c, &win);
    }
    0
}

fn main() -> i64 {
    let all = pages();
    if all.is_empty() {
        println!("ajutor: nu gasesc paginile ({})", DIR);
        return 1;
    }
    let mut args: Vec<&str> = cyber_user::args().skip(1).collect();
    // P6-TUF-75: `spawn_with` passes one argument; "pagina fisiere" arrives whole.
    if args.len() == 1 && args[0].contains(' ') {
        args = args[0].split(' ').filter(|w| !w.is_empty()).collect();
    }
    match args.as_slice() {
        [] => window(&all, None),
        ["pagina", stem] => {
            let (i, status) = match all.iter().position(|p| p.stem == *stem) {
                Some(i) => (i, format!("pagina {} (din cautare); scrie ca sa cauti altceva", stem)),
                None => (0, format!("nu exista pagina {}; scrie ca sa cauti", stem)),
            };
            println!("ajutor: pagina {}", all[i].stem);
            window(&all, Some((i, status)))
        }
        ["pentru", program] => {
            let (i, status) = match for_program(&all, program) {
                Some(i) => (i, format!("ajutor pentru {} (F1); scrie ca sa cauti altceva", program)),
                None => (all.iter().position(|p| p.stem == "ajutor").unwrap_or(0), format!("nu exista o pagina pentru {}; scrie ca sa cauti", program)),
            };
            println!("ajutor: pentru {}: pagina {}", program, all[i].stem);
            window(&all, Some((i, status)))
        }
        ["lista"] => {
            for p in &all {
                println!("ajutor: {:<18} {}", p.stem, p.title);
            }
            println!("ajutor: {} subiecte; ajutor <subiect> arata unul", all.len());
            0
        }
        ["cauta", words @ ..] if !words.is_empty() => {
            let q = words.join(" ");
            let hits = search(&all, &q);
            for p in &hits {
                println!("ajutor: {:<18} {}", p.stem, p.title);
            }
            println!("ajutor: \"{}\": {} pagini", q, hits.len());
            if hits.is_empty() { 1 } else { 0 }
        }
        [name, ..] => match find(&all, &args.join(" ")).or_else(|| find(&all, name)) {
            Some(p) => {
                println!("{}", p.title);
                println!("{}", "=".repeat(p.title.len()));
                for l in p.body.lines() {
                    println!("{}", l);
                }
                0
            }
            None => {
                println!("ajutor: nu stiu \"{}\"; incearca: ajutor lista sau ajutor cauta <cuvinte>", name);
                1
            }
        },
    }
}
