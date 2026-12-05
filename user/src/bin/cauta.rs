//! Instant file search (P6-TUF-32, coada #30 of the TUF lab = idei #10): find a file by its name or by the words in it,
//! the results changing with every typed letter.
//! - **Names:** one walk of the stick and the disk builds an index of every path; it is kept in memory (/tmp) for the
//!   rest of the session, so the next search opens at once. The "Index nou" button (or `cauta index`) walks again.
//! - **Content:** the first time Tab switches to content, the text files (txt, md, rs, toml, csv, log, json, html, ...;
//!   at most 512 KiB each, 32 MiB in all) are read once into a word index; every typed word must start a word of the
//!   file. The matching line is shown under each result.
//! Diacritics and capitals do not matter ("craciun" finds "Crăciun"). Enter opens the file in its program (pictures,
//! PDF, sound, films, archives; text in the editor), Right opens its folder in Files, Esc clears / closes.
//! For the agent: `cauta nume <cuvinte>`, `cauta continut <cuvinte>`; `cauta <text>` opens the window with that text.
//! Inspiration (ideas only): the instant search of desktop systems (an index of names and of words).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(24 * 1024 * 1024);

const W: usize = 800;
const H: usize = 520;
const BOX_H: usize = 44;
const MODE_Y: usize = 50;
const LIST_Y: usize = 84;
const ROW_H: usize = 38;
const ROWS: usize = (H - LIST_Y - 22) / ROW_H;
/// The "Index nou" button (walks the stick and the disk again).
const REINDEX_X: usize = 290;

const BG: u32 = 0x00_F4_F6_F8;
const WHITE: u32 = 0x00_FF_FF_FF;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const TAB: u32 = 0x00_DD_E3_EA;
const TAB_ON: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;

const ROOTS: [&str; 2] = ["/usb", "/disk"];
const CACHE_DIR: &str = "/tmp";
const CACHE: &str = "/tmp/index-cauta.txt";
/// Entries walked at most (a huge disk stops there and the window says so).
const MAX_ENTRIES: usize = 200_000;
const MAX_DEPTH: usize = 32;
const TEXT_EXT: [&str; 16] = ["txt", "md", "rs", "toml", "csv", "log", "json", "html", "htm", "xml", "ini", "conf", "py", "sh", "c", "h"];
const MAX_TEXT_FILE: i64 = 512 * 1024;
const MAX_TEXT_TOTAL: u64 = 32 * 1024 * 1024;
const MAX_RESULTS: usize = 500;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// Lower case without diacritics, so that typed text (often without them) finds both.
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ă' | 'â' | 'Ă' | 'Â' | 'á' | 'à' | 'ä' => 'a',
            'î' | 'Î' | 'í' => 'i',
            'ș' | 'ş' | 'Ș' | 'Ş' => 's',
            'ț' | 'ţ' | 'Ț' | 'Ţ' => 't',
            'é' | 'è' | 'ë' => 'e',
            'ó' | 'ö' => 'o',
            'ú' | 'ü' => 'u',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

struct Entry {
    path: String,
    dir: bool,
    /// `fold` of the name (last part of the path).
    name: String,
}

struct Index {
    entries: Vec<Entry>,
    /// The walk stopped at MAX_ENTRIES.
    cut: bool,
    /// Word -> files (indexes into `entries`) that contain it; None until content is first asked for.
    words: Option<BTreeMap<String, Vec<u32>>>,
    text_files: usize,
}

fn walk(dir: &str, depth: usize, out: &mut Vec<Entry>, cut: &mut bool, buf: &mut [u8]) {
    let n = cyber_user::list(dir, buf);
    if n <= 0 {
        return;
    }
    let names: Vec<String> = core::str::from_utf8(&buf[..n as usize]).unwrap_or("").lines().map(String::from).collect();
    for name in names {
        if name.is_empty() {
            continue;
        }
        if out.len() >= MAX_ENTRIES {
            *cut = true;
            return;
        }
        let is_dir = name.ends_with('/');
        let clean = name.trim_end_matches('/');
        let path = format!("{}/{}", dir.trim_end_matches('/'), clean);
        out.push(Entry { name: fold(clean), path: path.clone(), dir: is_dir });
        if is_dir && depth < MAX_DEPTH {
            walk(&path, depth + 1, out, cut, buf);
        }
    }
}

/// Writes `data` to `path` (a fresh file); false on any error.
fn write_file(path: &str, data: &[u8]) -> bool {
    let _ = cyber_user::remove(path);
    if data.is_empty() || cyber_user::create(path, false) < 0 {
        return false;
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return false;
    }
    let n = cyber_user::write(fd as u64, data);
    cyber_user::close(fd);
    n == data.len() as i64
}

/// Reads a whole file (at most `max` bytes); None when it cannot be read.
fn read_file(path: &str, max: usize) -> Option<Vec<u8>> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return None;
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut data = alloc::vec![0u8; (size as usize).min(max)];
    let mut done = 0;
    while done < data.len() {
        let n = cyber_user::read(fd, &mut data[done..]);
        if n <= 0 {
            break;
        }
        done += n as usize;
    }
    cyber_user::close(fd);
    data.truncate(done);
    Some(data)
}

impl Index {
    /// The names index: from the session's cache in /tmp, else by walking the roots (and then cached).
    fn load(fresh: bool) -> Index {
        if !fresh
            && let Some(data) = read_file(CACHE, 64 * 1024 * 1024)
        {
            let text = String::from_utf8_lossy(&data);
            let mut lines = text.lines();
            if let Some(head) = lines.next().filter(|h| h.starts_with("# index cauta v1")) {
                let entries: Vec<Entry> = lines
                    .filter_map(|l| {
                        let (kind, path) = l.split_once('\t')?;
                        let name = fold(path.rsplit('/').next().unwrap_or(path));
                        Some(Entry { path: path.to_string(), dir: kind == "d", name })
                    })
                    .collect();
                println!("cauta: index de nume din {} ({} intrari)", CACHE, entries.len());
                return Index { entries, cut: head.ends_with("taiat"), words: None, text_files: 0 };
            }
        }
        let mut entries = Vec::new();
        let mut cut = false;
        let mut buf = alloc::vec![0u8; 64 * 1024];
        for root in ROOTS {
            if cyber_user::stat(root) == cyber_user::E_IS_DIR {
                walk(root, 0, &mut entries, &mut cut, &mut buf);
            }
        }
        let mut text = format!("# index cauta v1 {}{}\n", entries.len(), if cut { " taiat" } else { "" });
        for e in &entries {
            text.push_str(if e.dir { "d\t" } else { "f\t" });
            text.push_str(&e.path);
            text.push('\n');
        }
        let _ = cyber_user::create(CACHE_DIR, true);
        let saved = write_file(CACHE, text.as_bytes());
        println!("cauta: index de nume: {} intrari{}{}", entries.len(), if cut { " (oprit la limita)" } else { "" }, if saved { "" } else { " (nesalvat)" });
        Index { entries, cut, words: None, text_files: 0 }
    }

    /// Builds the word index of the text files (once).
    fn words(&mut self) -> &BTreeMap<String, Vec<u32>> {
        if self.words.is_none() {
            let mut map: BTreeMap<String, Vec<u32>> = BTreeMap::new();
            let mut total = 0u64;
            let mut files = 0;
            for (i, e) in self.entries.iter().enumerate() {
                if e.dir || !is_text(&e.name) || total >= MAX_TEXT_TOTAL {
                    continue;
                }
                let size = cyber_user::stat(&e.path);
                if !(0..=MAX_TEXT_FILE).contains(&size) {
                    continue;
                }
                let Some(data) = read_file(&e.path, MAX_TEXT_FILE as usize) else { continue };
                total += data.len() as u64;
                files += 1;
                let text = fold(&String::from_utf8_lossy(&data));
                for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 2 && w.len() <= 40) {
                    let list = map.entry(w.to_string()).or_default();
                    if list.last() != Some(&(i as u32)) {
                        list.push(i as u32);
                    }
                }
            }
            println!("cauta: index de continut: {} fisiere text, {} cuvinte", files, map.len());
            self.text_files = files;
            self.words = Some(map);
        }
        self.words.as_ref().unwrap()
    }

    /// Paths whose name holds every word; the best first (whole name, name start, inside the name).
    fn by_name(&self, query: &str) -> Vec<usize> {
        let q = fold(query);
        let words: Vec<&str> = q.split(' ').filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            let mut score = 0;
            let mut all = true;
            for w in &words {
                let s = if e.name == *w || e.name.split('.').next() == Some(w) {
                    100
                } else if e.name.starts_with(w) {
                    70
                } else if e.name.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w)) {
                    50
                } else if e.name.contains(w) {
                    30
                } else {
                    0
                };
                all &= s > 0;
                score += s;
            }
            if all {
                scored.push((score, i));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(self.entries[a.1].path.len().cmp(&self.entries[b.1].path.len())));
        scored.truncate(MAX_RESULTS);
        scored.into_iter().map(|(_, i)| i).collect()
    }

    /// Text files that have a word starting with each typed word.
    fn by_content(&mut self, query: &str) -> Vec<usize> {
        let q = fold(query);
        let words: Vec<String> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let map = self.words();
        let mut result: Option<Vec<u32>> = None;
        for w in &words {
            let mut files: Vec<u32> = Vec::new();
            for (_, list) in map.range(w.clone()..).take_while(|(k, _)| k.starts_with(w.as_str())) {
                files.extend_from_slice(list);
            }
            files.sort_unstable();
            files.dedup();
            result = Some(match result {
                None => files,
                Some(prev) => prev.into_iter().filter(|f| files.binary_search(f).is_ok()).collect(),
            });
        }
        let mut out: Vec<usize> = result.unwrap_or_default().into_iter().map(|i| i as usize).collect();
        out.truncate(MAX_RESULTS);
        out
    }
}

fn is_text(folded_name: &str) -> bool {
    folded_name.rsplit_once('.').is_some_and(|(_, ext)| TEXT_EXT.contains(&ext))
}

/// The first line of `path` that has every word of `query` (folded), trimmed; for the result's second line.
fn matching_line(path: &str, query: &str) -> String {
    let q = fold(query);
    let words: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let Some(data) = read_file(path, MAX_TEXT_FILE as usize) else { return String::new() };
    let text = String::from_utf8_lossy(&data);
    let lines: Vec<&str> = text.lines().collect();
    let line = lines
        .iter()
        .find(|l| {
            let f = fold(l);
            words.iter().all(|w| f.contains(w))
        })
        .or_else(|| lines.iter().find(|l| words.first().is_some_and(|w| fold(l).contains(w))))
        .copied()
        .unwrap_or("");
    line.trim().chars().take(110).collect()
}

struct App {
    index: Index,
    query: String,
    content: bool,
    hits: Vec<usize>,
    /// The matching line of each hit shown (content mode), by entry index.
    lines: BTreeMap<usize, String>,
    pick: usize,
    status: String,
}

impl App {
    fn search(&mut self) {
        self.hits = if self.content { self.index.by_content(&self.query) } else { self.index.by_name(&self.query) };
        self.pick = 0;
        self.lines.clear();
        if !self.query.is_empty() {
            println!(
                "cauta: \"{}\" in {}: {} rezultate{}",
                self.query,
                if self.content { "continut" } else { "nume" },
                self.hits.len(),
                self.hits.first().map(|&i| format!(", primul {}", self.index.entries[i].path)).unwrap_or_default()
            );
        }
        self.status = String::new();
    }

    fn open(&mut self, folder: bool) {
        let Some(&i) = self.hits.get(self.pick) else { return };
        let e = &self.index.entries[i];
        let (app, target) = if e.dir || folder {
            let dir = if e.dir { e.path.clone() } else { e.path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default() };
            ("/bin/files", dir)
        } else {
            (cyber_user::opener::app_for(&e.path), e.path.clone())
        };
        let r = cyber_user::spawn_with(app, &target);
        self.status = if r < 0 { format!("{}: {}", app, error_text(r)) } else { format!("deschis cu {}: {}", app, target) };
        println!("cauta: {}", self.status);
    }

    fn first_row(&self) -> usize {
        self.pick.saturating_sub(ROWS - 1)
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(8, 6, W - 16, BOX_H - 12, WHITE);
        c.text(16, 13, &format!("Cauta: {}_", self.query), TEXT, 2);
        for (i, label) in ["Nume", "Continut"].iter().enumerate() {
            let x = 12 + i * 130;
            let on = (i == 1) == self.content;
            c.fill(x, MODE_Y, 120, 26, if on { TAB_ON } else { TAB });
            c.text(x + 10, MODE_Y + 5, label, if on { WHITE } else { TEXT }, 2);
        }
        c.fill(REINDEX_X, MODE_Y, 120, 26, TAB);
        c.text(REINDEX_X + 10, MODE_Y + 5, "Index nou", TEXT, 2);
        let info = if self.content {
            format!("{} fisiere text in index", self.index.text_files)
        } else {
            format!("{} fisiere si dosare in index{}", self.index.entries.len(), if self.index.cut { " (oprit la limita)" } else { "" })
        };
        c.text(W - 12 - info.len() * 6, MODE_Y + 9, &info, DIM, 1);
        let first = self.first_row();
        let shown: Vec<usize> = self.hits.iter().skip(first).take(ROWS).copied().collect();
        if self.content {
            for &i in &shown {
                if !self.lines.contains_key(&i) {
                    let line = matching_line(&self.index.entries[i].path, &self.query);
                    self.lines.insert(i, line);
                }
            }
        }
        for (row, &i) in shown.iter().enumerate() {
            let y = LIST_Y + row * ROW_H;
            if first + row == self.pick {
                c.fill(4, y - 3, W - 8, ROW_H - 2, PICK);
            }
            let e = &self.index.entries[i];
            let name = e.path.rsplit('/').next().unwrap_or(&e.path);
            let title = if e.dir { format!("{}/", name) } else { name.to_string() };
            c.text(14, y, &title, TEXT, 2);
            let second = match self.lines.get(&i) {
                Some(l) if self.content && !l.is_empty() => format!("{}  -  \"{}\"", e.path, l),
                _ => e.path.clone(),
            };
            let second: String = second.chars().take((W - 30) / 6).collect();
            c.text(14, y + 20, &second, DIM, 1);
        }
        if self.hits.is_empty() && !self.query.is_empty() {
            c.text(14, LIST_Y, "nimic gasit", DIM, 2);
        }
        let help = "Tab: nume/continut   Enter: deschide   Dreapta: dosarul in Fisiere   Esc";
        c.text(12, H - 16, if self.status.is_empty() { help } else { &self.status }, DIM, 1);
        win.present_all(c);
    }
}

/// `cauta nume|continut <words>`: the results as text (for the terminal and the agent).
fn print(index: &mut Index, content: bool, query: &str) -> i64 {
    let hits = if content { index.by_content(query) } else { index.by_name(query) };
    if hits.is_empty() {
        println!("cauta: \"{}\": nimic", query);
        return 1;
    }
    println!("cauta: \"{}\" in {}: {} rezultate", query, if content { "continut" } else { "nume" }, hits.len());
    for &i in hits.iter().take(50) {
        let e = &index.entries[i];
        if e.dir {
            println!("cauta:   {}/ (dosar)", e.path);
        } else if content {
            println!("cauta:   {} ({}): \"{}\"", e.path, cyber_user::opener::app_for(&e.path).trim_start_matches("/bin/"), matching_line(&e.path, query));
        } else {
            println!("cauta:   {} ({})", e.path, cyber_user::opener::app_for(&e.path).trim_start_matches("/bin/"));
        }
    }
    0
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(|s| s.to_string()).collect();
    match args.first().map(|s| s.as_str()) {
        Some(mode @ ("nume" | "continut")) => {
            let query = args[1..].join(" ");
            if query.trim().is_empty() {
                println!("folosire: cauta nume <cuvinte> | cauta continut <cuvinte> | cauta [text]");
                return 2;
            }
            let mut index = Index::load(false);
            return print(&mut index, mode == "continut", &query);
        }
        Some("index") => {
            Index::load(true);
            return 0;
        }
        _ => {}
    }
    let win = match Window::open("Cauta in fisiere", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("cauta: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    c.fill(0, 0, W, H, BG);
    c.text(16, 13, "Fac indexul de nume...", TEXT, 2);
    win.present_all(&c);
    let mut app =
        App { index: Index::load(false), query: args.join(" "), content: false, hits: Vec::new(), lines: BTreeMap::new(), pick: 0, status: String::new() };
    app.search();
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') if app.query.is_empty() => break,
            Event::Key('\u{1b}') => {
                app.query.clear();
                app.search();
            }
            Event::Key('\t') => {
                app.content = !app.content;
                if app.content && app.index.words.is_none() {
                    c.text(12, H - 16, "Citesc fisierele text o data (indexul de continut)...", TEXT, 1);
                    win.present_all(&c);
                }
                app.search();
            }
            Event::Key('\n') => app.open(false),
            Event::Key(KEY_RIGHT) => app.open(true),
            Event::Key(KEY_UP) => app.pick = app.pick.saturating_sub(1),
            Event::Key(KEY_DOWN) => app.pick = (app.pick + 1).min(app.hits.len().saturating_sub(1)),
            Event::Key('\u{8}') => {
                app.query.pop();
                app.search();
            }
            Event::Key(k) if !k.is_control() && (k as u32) < 0xF700 && app.query.chars().count() < 50 => {
                app.query.push(k);
                app.search();
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 && (MODE_Y..MODE_Y + 26).contains(&y) => {
                if (12..132).contains(&x) || (142..262).contains(&x) {
                    app.content = x >= 142;
                    app.search();
                } else if (REINDEX_X..REINDEX_X + 120).contains(&x) {
                    app.index = Index::load(true);
                    app.search();
                }
            }
            Event::Click { y, buttons, .. } if buttons & 1 != 0 && y >= LIST_Y => {
                let row = app.first_row() + (y - LIST_Y) / ROW_H;
                if row < app.hits.len() {
                    app.pick = row;
                }
            }
            _ => {}
        }
        app.draw(&mut c, &win);
    }
    0
}
