//! P6-691 (C-215 (B), the menu's "Kronos" category): "Rezuma un document" in the menu. The summary itself is
//! `kronos --rezuma=<cale>` (P6-TUF-65: the editor's Ctrl+R and the PDF reader's `k` start it); the menu starts programs
//! without arguments, so this one first asks for the document: a small window with the folders and the documents of
//! the disk (Tab: the stick), Up / Down / a click to choose, Enter opens a folder or starts the summary of the chosen
//! document in Kronos's own window, Esc closes. Only documents Kronos can read are listed (text files and PDFs).
//! `kronos-rezuma <dosar>/` starts in that folder (the QEMU test). Tested in `kronos-fereastra`.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 640;
const H: usize = 420;
const TOP: usize = 74;
const ROW: usize = 22;
const BAR_Y: usize = H - 46;
const ROWS: usize = (BAR_Y - TOP - 6) / ROW;
const CHARS: usize = (W - 48) / 6;

// The palette of Kronos's chat window (P6-660, `centru/design/PROPUNERE-2026-12-28.md`).
const BG: u32 = 0x00_06_0B_1A;
const RULE: u32 = 0x00_1B_2B_52;
const PICK: u32 = 0x00_14_26_4D;
const CYAN: u32 = 0x00_22_D3_EE;
const GOLD: u32 = 0x00_F5_B9_42;
const TEXT: u32 = 0x00_E6_F1_FF;
const DIM: u32 = 0x00_A9_B8_D4;
const GREY: u32 = 0x00_7C_8B_A8;

/// The endings of the documents Kronos reads (`kronos.rs` `doc_text`: a PDF's pages, any other file as text).
const KINDS: [&str; 7] = [".txt", ".md", ".pdf", ".csv", ".html", ".htm", ".log"];
const PLACES: [&str; 2] = ["/disk/", "/usb/"];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// True for a file Kronos can summarize.
fn readable(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    KINDS.iter().any(|k| low.ends_with(k) && low.len() > k.len())
}

/// RO70-4 (hub `e25-revizie-os` T70): the kernel stops the list at the last whole name that fits, so a list that
/// leaves less than one longest name (255 bytes, `/`, newline) free in the buffer may be cut: it is asked again with
/// twice the room, up to LIST_MAX.
const LIST_FIRST: usize = 32 * 1024;
const LIST_MAX: usize = 1024 * 1024;
const NAME_MAX: usize = 255 + 2;

/// The names in `dir` as the kernel gives them, one per line, and whether the list is still cut at LIST_MAX.
fn names(dir: &str) -> Option<(Vec<u8>, bool)> {
    let mut size = LIST_FIRST;
    loop {
        let mut buf = alloc::vec![0u8; size];
        let n = cyber_user::list(dir, &mut buf);
        if n < 0 {
            return None;
        }
        let n = n as usize;
        let full = n + NAME_MAX > size;
        if !full || size >= LIST_MAX {
            buf.truncate(n);
            return Some((buf, full));
        }
        size *= 2;
    }
}

/// The rows of `dir` (ending in `/`): `..` below a place's top, then the folders, then the documents, by name
/// (case ignored). (name, is a folder), and whether the folder has more names than were read (RO70-4); `None` when
/// the folder cannot be read.
fn entries(dir: &str) -> Option<(Vec<(String, bool)>, bool)> {
    let (buf, cut) = names(dir.trim_end_matches('/'))?;
    let text = core::str::from_utf8(&buf).unwrap_or("");
    let mut v: Vec<(String, bool)> = Vec::new();
    for line in text.lines() {
        let (name, folder) = match line.strip_suffix('/') {
            Some(d) => (d, true),
            None => (line, false),
        };
        // `.cos` = the bin (src/cos.rs); hidden folders are not documents.
        if name.is_empty() || name.starts_with('.') || !folder && !readable(name) {
            continue;
        }
        v.push((String::from(name), folder));
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    if dir.trim_end_matches('/').matches('/').count() > 1 {
        v.insert(0, (String::from(".."), true));
    }
    Some((v, cut))
}

/// The folder above `dir` (both end in `/`).
fn up(dir: &str) -> String {
    let t = dir.trim_end_matches('/');
    match t.rfind('/') {
        Some(i) if i > 0 => format!("{}/", &t[..i]),
        _ => String::from(dir),
    }
}

/// The last `max` characters of `s`, with "..." in front when cut.
fn tail(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return String::from(s);
    }
    let rest: String = s.chars().skip(n - (max - 3)).collect();
    format!("...{}", rest)
}

struct Chooser {
    dir: String,
    rows: Vec<(String, bool)>,
    pick: usize,
    top: usize,
    status: String,
}

impl Chooser {
    /// Shows `dir`; false (and the old folder kept) when it cannot be read.
    fn go(&mut self, dir: &str) -> bool {
        let Some((rows, cut)) = entries(dir) else { return false };
        // The first document is chosen at once (a folder is one Enter away anyway).
        self.pick = rows.iter().position(|(_, f)| !f).unwrap_or(0);
        self.rows = rows;
        self.dir = String::from(dir);
        self.top = 0;
        self.keep_in_view();
        let docs = self.rows.iter().filter(|(_, f)| !f).count();
        if cut {
            // RO70-4: said, not hidden: the rest of the names did not fit in the list read.
            self.status = format!("lista e taiata: dosarul e prea mare, se vad doar primele {} documente", docs);
            println!("kronos-rezuma: {}: {} documente (lista taiata)", self.dir, docs);
        } else {
            self.status.clear();
            println!("kronos-rezuma: {}: {} documente", self.dir, docs);
        }
        true
    }

    fn keep_in_view(&mut self) {
        if self.pick < self.top {
            self.top = self.pick;
        } else if self.pick >= self.top + ROWS {
            self.top = self.pick + 1 - ROWS;
        }
    }

    fn draw(&self, win: &Window, c: &mut Canvas) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Rezuma un document", GOLD, 2);
        c.text(16, 36, "Kronos citeste documentul si scrie pe scurt ce e in el (pe procesor).", DIM, 1);
        c.text(16, 52, &tail(&self.dir, CHARS), CYAN, 1);
        c.fill(0, TOP - 6, W, 1, RULE);
        if self.rows.is_empty() || self.rows.iter().all(|(n, _)| n == "..") {
            c.text(24, TOP + 6 + self.rows.len() * ROW, "(niciun document aici: .txt, .md, .pdf, .csv, .html, .log)", GREY, 1);
        }
        for (i, (name, folder)) in self.rows.iter().enumerate().skip(self.top).take(ROWS) {
            let y = TOP + (i - self.top) * ROW;
            if i == self.pick {
                c.fill(12, y, W - 24, ROW - 2, PICK);
                c.fill(12, y, 3, ROW - 2, GOLD);
            }
            let shown = if name == ".." {
                String::from(".. (dosarul de sus)")
            } else if *folder {
                format!("{}/", name)
            } else {
                String::from(name.as_str())
            };
            c.text(24, y + 7, if *folder { "[D]" } else { "   " }, GREY, 1);
            c.text(48, y + 7, &tail(&shown, CHARS - 4), if *folder { DIM } else { TEXT }, 1);
        }
        if self.rows.len() > ROWS {
            let shown = format!("{}-{} din {}", self.top + 1, (self.top + ROWS).min(self.rows.len()), self.rows.len());
            c.text(W - 16 - shown.len() * 6, 52, &shown, GREY, 1);
        }
        c.fill(0, BAR_Y - 6, W, 1, RULE);
        c.text(16, BAR_Y + 2, "Sus/Jos alege  Enter deschide dosarul sau face rezumatul  Tab stick/disc  Esc inchide", GREY, 1);
        c.text(16, BAR_Y + 20, &tail(&self.status, CHARS), TEXT, 1);
        win.present_all(c);
    }

    /// Enter on the chosen row: a folder is opened; a document is given to Kronos (`Some(path)`).
    fn enter(&mut self) -> Option<String> {
        let (name, folder) = self.rows.get(self.pick)?.clone();
        if name == ".." {
            let to = up(&self.dir);
            self.go(&to);
            return None;
        }
        if folder {
            let to = format!("{}{}/", self.dir, name);
            if !self.go(&to) {
                self.status = format!("nu pot deschide {}", to);
            }
            return None;
        }
        Some(format!("{}{}", self.dir, name))
    }
}

fn main() -> i64 {
    let start = cyber_user::args().nth(1).filter(|a| a.starts_with('/') && a.ends_with('/')).map(String::from);
    let win = match Window::open("Kronos - rezuma un document", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("kronos-rezuma: nu pot deschide fereastra: {}", error_text(e));
            return 2;
        }
    };
    // SAFETY: one window per program; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut ch = Chooser { dir: String::new(), rows: Vec::new(), pick: 0, top: 0, status: String::new() };
    let opened = start.as_deref().is_some_and(|d| ch.go(d)) || PLACES.iter().any(|p| ch.go(p));
    if !opened {
        ch.dir = String::from(PLACES[0]);
        ch.status = String::from("nu pot citi nici discul, nici stick-ul");
    }
    ch.draw(&win, &mut c);
    while let Some(e) = win.wait_event() {
        let mut chosen = None;
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key(KEY_UP) => ch.pick = ch.pick.saturating_sub(1),
            Event::Key(KEY_DOWN) if ch.pick + 1 < ch.rows.len() => ch.pick += 1,
            Event::Key(KEY_HOME) => ch.pick = 0,
            Event::Key(KEY_END) => ch.pick = ch.rows.len().saturating_sub(1),
            Event::Key('\u{8}') => {
                let to = up(&ch.dir);
                ch.go(&to);
            }
            Event::Key('\t') => {
                let to = if ch.dir.starts_with("/usb/") { PLACES[0] } else { PLACES[1] };
                if !ch.go(to) {
                    ch.status = format!("{} nu se poate citi ({})", to, if to == "/usb/" { "stick-ul nu e pus?" } else { "discul" });
                }
            }
            Event::Key('\n') => chosen = ch.enter(),
            Event::Click { y, buttons, .. } if buttons & 1 != 0 && (TOP..TOP + ROWS * ROW).contains(&y) => {
                let row = ch.top + (y - TOP) / ROW;
                if row < ch.rows.len() {
                    // A click chooses; a click on the chosen row is Enter.
                    if row == ch.pick {
                        chosen = ch.enter();
                    } else {
                        ch.pick = row;
                    }
                }
            }
            _ => {}
        }
        if let Some(path) = chosen {
            let r = cyber_user::spawn_with("/bin/kronos", &format!("--rezuma={}", path));
            if r < 0 {
                ch.status = format!("Kronos nu porneste: {}", error_text(r));
                println!("kronos-rezuma: {}", ch.status);
            } else {
                println!("kronos-rezuma: Kronos face rezumatul lui {} (fereastra lui)", path);
                win.close();
                return 0;
            }
        }
        ch.keep_in_view();
        ch.draw(&win, &mut c);
    }
    println!("kronos-rezuma: inchis fara document");
    0
}
