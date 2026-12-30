//! The launcher with search (P6-TUF-12, coada #9 of the TUF lab = idei #11): type a few letters, the programs in /bin
//! that match come first (by name, by their Romanian title or by what they are for: "proces" finds the monitor,
//! "setari" the settings, "stick" the file manager). Enter starts the chosen one; Up/Down choose; a click starts the
//! one under it; Esc closes. `lansator <text>` starts with that text typed (the desktop passes the first letter).
//! P6-TUF-75 (coada #74): one search for everything. Under the programs come the settings (the entries of the
//! Settings window: Enter opens it at that entry), the manual's pages (`/ajutor`: Enter opens Help at that page) and
//! the files whose name matches (from the names index that Search keeps in /tmp for the session; Enter opens the file
//! with its program, a folder in Files). The last row looks for the text in the files' content too (Search; Tab).
//! Inspiration (ideas only): the search-to-launch boxes of desktop systems (type, see, press Enter) and their one
//! search box over programs, settings, help and files.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println, spawn, spawn_with};

#[path = "../programe.rs"]
#[allow(dead_code)] // the categories and the signs are the Start menu's
mod programe;
#[path = "../setari_lista.rs"]
mod setari_lista;
use setari_lista::{ENTRIES, PANELS};

cyber_user::entry!(main);
// P6-TUF-75: the names index of the files can be a few MiB (one region of its own from the kernel).
cyber_user::heap_mare!(512 * 1024);

const W: usize = 560;
const H: usize = 420;
/// P6-TUF-48: the colours come from the theme (`cyber_user::tema`), the sizes from the text size; the launcher's dark
/// background stays a little lighter than the bar, as before.
const DARK_BG: u32 = 0x00_14_1C_26;

/// Sizes for normal or big text: (letter scale, search box height, row height).
fn sizes(big: bool) -> (usize, usize, usize) {
    if big { (3, 48, 36) } else { (2, 40, 28) }
}

static mut PIXELS: [u32; W * H] = [0; W * H];

/// The manual's pages and Search's names index (P6-TUF-75).
const PAGES_DIR: &str = "/ajutor";
const FILES_INDEX: &str = "/tmp/index-cauta.txt";
const FILES_INDEX_MAX: usize = 16 * 1024 * 1024;
/// At most this many hits of each group under the programs.
const MAX_SETTINGS: usize = 5;
const MAX_PAGES: usize = 5;
const MAX_FILES: usize = 8;

struct App {
    name: String,
    title: String,
    words: String,
}

/// A page of the manual: its file name without `.txt`, title and search words (lower case, no diacritics).
struct Page {
    stem: String,
    title: String,
    words: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    App,
    Setting,
    Page,
    File,
    /// The last row: the text in Search (names and content).
    Search,
}

#[derive(Clone, Copy)]
struct Hit {
    group: Group,
    /// Into `apps`, `ENTRIES`, `pages` or `files` (by group).
    i: usize,
}

struct Launcher {
    apps: Vec<App>,
    pages: Vec<Page>,
    /// Search's names index ("d\t<path>" / "f\t<path>" per line), when Search made it in this session.
    index: Option<String>,
    /// The files of the last search: (path, folder).
    files: Vec<(String, bool)>,
    query: String,
    hits: Vec<Hit>,
    pick: usize,
    status: String,
    /// P6-TUF-48: the colours and the sizes (letter scale, search box height, row height).
    pal: cyber_user::tema::Palette,
    bg: u32,
    size: (usize, usize, usize),
}

fn fold(s: &str) -> String {
    s.chars().map(cyber_user::text::fold_char).collect()
}

/// How well `word` (lower case) matches the program; 0 = not at all.
fn word_score(app: &App, word: &str) -> u32 {
    let s = name_score(app, word);
    // Telecomanda (30 dec): a program that only writes text comes after the windows that match as well ("kronos" + Enter
    // = "Vorbeste cu Kronos", not the console tool); it still matches.
    if s > 0 && programe::in_terminal(&app.name) { s.saturating_sub(40).max(1) } else { s }
}

fn name_score(app: &App, word: &str) -> u32 {
    let name = app.name.as_str();
    let title = fold(&app.title);
    if name == word {
        100
    } else if name.starts_with(word) {
        80
    } else if title.split(' ').any(|t| t.starts_with(word)) {
        70
    } else if title.contains(word) {
        50
    } else if app.words.split(' ').any(|t| t.starts_with(word)) {
        40
    } else if name.contains(word) || app.words.contains(word) {
        20
    } else {
        0
    }
}

/// How well `word` matches a title and its search words (settings and pages); 0 = not at all.
fn text_score(title: &str, words: &str, word: &str) -> u32 {
    if title.split(' ').any(|t| t.starts_with(word)) {
        80
    } else if words.split(' ').any(|t| t.starts_with(word)) {
        60
    } else if title.contains(word) || words.contains(word) {
        30
    } else {
        0
    }
}

/// The sum of the scores when every word matches, else 0.
fn all_words(words: &[&str], score: impl Fn(&str) -> u32) -> u32 {
    let mut total = 0;
    for w in words {
        let s = score(w);
        if s == 0 {
            return 0;
        }
        total += s;
    }
    total
}

fn read_file(path: &str, max: usize) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 64 * 1024];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 || out.len() + n as usize > max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    Some(out)
}

/// The manual's pages: `# Title` and `cuvinte: ...` at the top of each `/ajutor/<stem>.txt`.
fn read_pages() -> Vec<Page> {
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 8192];
    let n = cyber_user::list(PAGES_DIR, &mut buf);
    if n <= 0 {
        return out;
    }
    for name in String::from_utf8_lossy(&buf[..n as usize]).lines() {
        let Some(stem) = name.strip_suffix(".txt") else { continue };
        let Some(data) = read_file(&format!("{}/{}", PAGES_DIR, name), 64 * 1024) else { continue };
        let text = String::from_utf8_lossy(&data);
        let mut page = Page { stem: stem.to_string(), title: stem.to_string(), words: String::new() };
        for l in text.lines().take(4) {
            if let Some(t) = l.strip_prefix("# ") {
                page.title = t.trim().to_string();
            } else if let Some(w) = l.strip_prefix("cuvinte:") {
                page.words = fold(w.trim());
            }
        }
        out.push(page);
    }
    out.sort_by(|a, b| a.stem.cmp(&b.stem));
    out
}

impl Launcher {
    fn read() -> Launcher {
        let mut buf = alloc::vec![0u8; 4096];
        let n = cyber_user::list("/bin", &mut buf);
        let mut apps = Vec::new();
        if n > 0 {
            for name in String::from_utf8_lossy(&buf[..n as usize]).lines() {
                if name.is_empty() || name.ends_with('/') || programe::HIDDEN.contains(&name) {
                    continue;
                }
                let (title, words) = programe::find(name).map_or((name, ""), |p| (p.title, p.words));
                apps.push(App { name: name.to_string(), title: title.to_string(), words: words.to_string() });
            }
        }
        // Known programs in the catalog's order (the useful ones first), the rest after them by name.
        apps.sort_by(|a, b| programe::rank(&a.name).cmp(&programe::rank(&b.name)).then(a.name.cmp(&b.name)));
        let pages = read_pages();
        let index = read_file(FILES_INDEX, FILES_INDEX_MAX)
            .map(|d| String::from_utf8_lossy(&d).into_owned())
            .filter(|t| t.starts_with("# index cauta v1"));
        println!(
            "lansator: cautare globala: {} programe, {} setari, {} pagini de manual, {}",
            apps.len(),
            ENTRIES.len(),
            pages.len(),
            match &index {
                Some(t) => format!("{} fisiere in index", t.lines().count() - 1),
                None => String::from("fara index de fisiere (il face Cauta)"),
            }
        );
        let (light, big) = cyber_user::tema::current();
        let pal = cyber_user::tema::palette(light);
        let bg = if light { pal.bar } else { DARK_BG };
        let mut l = Launcher { apps, pages, index, files: Vec::new(), query: String::new(), hits: Vec::new(), pick: 0, status: String::new(), pal, bg, size: sizes(big) };
        l.search();
        l
    }

    /// The best `max` of `scored` (score, index), best first.
    fn best(mut scored: Vec<(u32, usize)>, max: usize) -> Vec<(u32, usize)> {
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.truncate(max);
        scored
    }

    /// The files whose name has every word (a name starting with the word first), the best `MAX_FILES`.
    fn find_files(&self, words: &[&str]) -> Vec<(String, bool)> {
        let Some(index) = &self.index else { return Vec::new() };
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(u32, &str, bool)> = Vec::new();
        for line in index.lines().skip(1) {
            let Some((kind, path)) = line.split_once('\t') else { continue };
            let name = fold(path.trim_end_matches('/').rsplit('/').next().unwrap_or(path));
            let s = all_words(words, |w| if name.starts_with(w) { 60 } else if name.contains(w) { 30 } else { 0 });
            if s > 0 {
                found.push((s, path, kind == "d"));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())).then(a.1.cmp(b.1)));
        found.into_iter().take(MAX_FILES).map(|(_, p, d)| (p.to_string(), d)).collect()
    }

    /// Recomputes the hits: every typed word must match; the programs first (best total first), then the settings,
    /// the pages and the files, then the row that looks in the files' content.
    fn search(&mut self) {
        let query = fold(&self.query);
        let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        let apps: Vec<(u32, usize)> = self.apps.iter().enumerate().filter_map(|(i, a)| {
            let s = all_words(&words, |w| word_score(a, w));
            (words.is_empty() || s > 0).then_some((s, i))
        }).collect();
        let apps = Launcher::best(apps, usize::MAX);
        self.hits = apps.iter().map(|&(_, i)| Hit { group: Group::App, i }).collect();
        let (mut settings, mut pages) = (Vec::new(), Vec::new());
        if !words.is_empty() {
            for (i, e) in ENTRIES.iter().enumerate() {
                let title = fold(e.label);
                let more = format!("{} {}", e.words, fold(PANELS[e.panel]));
                let s = all_words(&words, |w| text_score(&title, &more, w));
                if s > 0 {
                    settings.push((s, i));
                }
            }
            for (i, p) in self.pages.iter().enumerate() {
                let title = fold(&p.title);
                let s = all_words(&words, |w| text_score(&title, &p.words, w).max(if p.stem.starts_with(w) { 60 } else { 0 }) + if p.stem == w { 20 } else { 0 });
                if s > 0 {
                    pages.push((s, i));
                }
            }
        }
        let settings = Launcher::best(settings, MAX_SETTINGS);
        let pages = Launcher::best(pages, MAX_PAGES);
        self.files = self.find_files(&words);
        self.hits.extend(settings.iter().map(|&(_, i)| Hit { group: Group::Setting, i }));
        self.hits.extend(pages.iter().map(|&(_, i)| Hit { group: Group::Page, i }));
        self.hits.extend((0..self.files.len()).map(|i| Hit { group: Group::File, i }));
        if !words.is_empty() {
            self.hits.push(Hit { group: Group::Search, i: 0 });
        }
        self.pick = 0;
        if words.is_empty() {
            self.status = format!("{} programe; scrie ca sa cauti programe, setari, manual si fisiere", apps.len());
            return;
        }
        // The programs' line stays as before (P6-TUF-12); the other groups get a line of their own.
        match apps.first() {
            Some(&(_, i)) => println!("lansator: \"{}\": {} rezultate, primul {}", self.query, apps.len(), self.apps[i].name),
            None if self.hits.len() == 1 => println!("lansator: \"{}\": nimic", self.query),
            None => println!("lansator: \"{}\": niciun program", self.query),
        }
        println!(
            "lansator: \"{}\": setari {}{}; manual {}{}; fisiere {}{}",
            self.query,
            settings.len(),
            settings.first().map(|&(_, i)| format!(" (prima {})", ENTRIES[i].label)).unwrap_or_default(),
            pages.len(),
            pages.first().map(|&(_, i)| format!(" (prima {})", self.pages[i].stem)).unwrap_or_default(),
            self.files.len(),
            match (self.files.first(), &self.index) {
                (Some((p, _)), _) => format!(" (primul {})", p),
                (None, None) => String::from(" (fara index)"),
                (None, Some(_)) => String::new(),
            }
        );
        self.status = if self.hits.len() == 1 {
            format!("nimic pentru \"{}\"; Enter sau Tab = cauta si in continutul fisierelor", self.query)
        } else {
            String::from("Enter = deschide, sus/jos = alege, Tab = cauta in fisiere, Esc = iesire")
        };
    }

    /// The title and the small tag at the right of a row.
    fn row_text(&self, h: Hit) -> (String, String) {
        match h.group {
            Group::App => (self.apps[h.i].title.clone(), self.apps[h.i].name.clone()),
            Group::Setting => (ENTRIES[h.i].label.to_string(), format!("setare - {}", PANELS[ENTRIES[h.i].panel])),
            Group::Page => (self.pages[h.i].title.clone(), String::from("manual")),
            Group::File => {
                let (path, dir) = &self.files[h.i];
                let p = path.trim_end_matches('/');
                let (parent, name) = p.rsplit_once('/').unwrap_or(("", p));
                (String::from(name), format!("{} in {}", if *dir { "dosar" } else { "fisier" }, if parent.is_empty() { "/" } else { parent }))
            }
            Group::Search => (format!("Cauta \"{}\" si in continut", self.query), String::from("cauta")),
        }
    }

    /// Opens the hit at `row`; true when it started (the launcher then closes).
    fn launch(&mut self, row: usize) -> bool {
        let Some(&h) = self.hits.get(row) else { return false };
        let (path, arg): (String, String) = match h.group {
            // Like the Start menu: a program that only writes text opens in a terminal, else nobody sees what it says.
            Group::App if programe::in_terminal(&self.apps[h.i].name) => (String::from("/bin/terminal"), format!("run {}", self.apps[h.i].name)),
            Group::App => (format!("/bin/{}", self.apps[h.i].name), String::new()),
            // Settings types the label into its search: the entry comes first, with its panel.
            Group::Setting => (String::from("/bin/settings"), ENTRIES[h.i].label.to_string()),
            Group::Page => (String::from("/bin/ajutor"), format!("pagina {}", self.pages[h.i].stem)),
            Group::File => {
                let (p, dir) = &self.files[h.i];
                (String::from(if *dir { "/bin/files" } else { cyber_user::opener::app_for(p) }), p.trim_end_matches('/').to_string())
            }
            Group::Search => (String::from("/bin/cauta"), self.query.clone()),
        };
        let r = if arg.is_empty() { spawn(&path) } else { spawn_with(&path, &arg) };
        if r < 0 {
            self.status = format!("{}: {}", path, error_text(r));
            println!("lansator: {}: {}", path, error_text(r));
            return false;
        }
        if arg.is_empty() {
            println!("lansator: pornesc {}", path);
        } else {
            println!("lansator: pornesc {} \"{}\"", path, arg);
        }
        true
    }

    /// False when the launcher should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' => return false,
            '\n' => return !self.launch(self.pick),
            // P6-TUF-32: Tab looks for the typed text in the files (names and content) instead of the programs.
            '\t' if !self.query.is_empty() => {
                // Said before the spawn: `cauta` may print its first lines before this program runs again (CI 624, teste-9).
                println!("lansator: caut \"{}\" in fisiere", self.query);
                let r = cyber_user::spawn_with("/bin/cauta", &self.query);
                if r < 0 {
                    println!("lansator: cauta nu porneste");
                }
                return r < 0;
            }
            '\u{8}' => {
                self.query.pop();
                self.search();
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(self.hits.len().saturating_sub(1)),
            c if cyber_user::text::typed(c) && self.query.len() < 40 => {
                self.query.push(c);
                self.search();
            }
            _ => {}
        }
        true
    }

    /// How many hits fit in the list.
    fn rows(&self) -> usize {
        (H - self.size.1 - 24) / self.size.2
    }

    fn click(&mut self, y: usize) -> bool {
        let (_, box_h, row_h) = self.size;
        if y >= box_h + 4 {
            let row = (y - box_h - 4) / row_h;
            if row < self.rows().min(self.hits.len()) {
                return !self.launch(self.first_row() + row);
            }
        }
        true
    }

    /// The first hit shown (the list scrolls so that the chosen one is visible).
    fn first_row(&self) -> usize {
        self.pick.saturating_sub(self.rows() - 1)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        let (p, (scale, box_h, row_h)) = (self.pal, self.size);
        c.fill(0, 0, W, H, self.bg);
        c.fill(8, 6, W - 16, box_h - 10, p.surface);
        let typed = format!("Cauta: {}_", self.query);
        c.text(16, 12, &typed, p.text, scale);
        let first = self.first_row();
        let glyph = (cyber_user::gfx::GLYPH_W + 1) * scale;
        for (row, &h) in self.hits.iter().skip(first).take(self.rows()).enumerate() {
            let y = box_h + 4 + row * row_h;
            let picked = first + row == self.pick;
            // A thin line where a new group starts.
            if row > 0 && self.hits[first + row - 1].group != h.group {
                c.fill(10, y - 1, W - 20, 1, p.dim);
            }
            if picked {
                c.fill(4, y, W - 8, row_h - 2, p.accent);
            }
            let (mut title, mut tag) = self.row_text(h);
            // The tag (small letters) keeps at most half of the row; the title gets the rest.
            let tag_max = (W / 2) / 6;
            if tag.chars().count() > tag_max {
                let keep: String = tag.chars().rev().take(tag_max - 3).collect::<Vec<_>>().into_iter().rev().collect();
                tag = format!("...{}", keep);
            }
            let tag_x = W - 10 - tag.chars().count() * 6;
            let title_max = (tag_x.saturating_sub(24)) / glyph;
            if title.chars().count() > title_max {
                title = title.chars().take(title_max.saturating_sub(2)).collect::<String>() + "..";
            }
            c.text(14, y + 6, &title, if picked { p.on_accent } else { p.text }, scale);
            c.text(tag_x, y + row_h / 2 - 4, &tag, if picked { p.on_accent } else { p.highlight }, 1);
        }
        c.text(8, H - 16, &self.status, p.dim, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Lansator", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("lansator: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut l = Launcher::read();
    println!("lansator: {} programe", l.apps.len());
    if let Some(start) = cyber_user::args().nth(1) {
        for ch in start.chars() {
            l.key(ch);
        }
    }
    l.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => l.key(k),
            Event::Click { y, buttons, .. } if buttons & 1 != 0 => l.click(y),
            Event::Click { .. } | Event::Ctrl(_) | Event::Resize { .. } | Event::Wheel { .. } => true,
        };
        if !go_on {
            break;
        }
        l.draw(&mut c, &win);
    }
    0
}
