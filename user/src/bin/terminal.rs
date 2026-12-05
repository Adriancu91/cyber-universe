//! Terminal: the shell (`help`, `ls`, `cat`, `run`, `mem`...) in a window, now with tabs and a searchable history
//! (P6-TUF-21, coada #19 of the TUF lab). Each tab has its own shell; programs started from it write there.
//! Keys: Ctrl+T new tab, Ctrl+W close the tab, Ctrl+J / Ctrl+K the tab to the left / right (or a click on it),
//! Up / Down = the commands typed before, Ctrl+R = search the history (Ctrl+R again = an older match, Enter = run it,
//! Tab = put it on the line, Esc = cancel), Ctrl+U / Ctrl+D scroll back / forward, Ctrl+L clears the tab's screen.
//! The history is shared by the tabs and kept in `config/istoric-terminal.txt` on the stick (or /disk), the last 500
//! commands. `exit` closes a tab; the window ends with its last tab. Every finished line is also copied to the serial
//! port, `terminal: ` for the first tab and `terminal#N: ` for the others (tests and debugging). `terminal <command>`
//! types the command into the first shell at start (Settings opens `terminal run actualizeaza` this way, P6-08).
//! Inspiration (ideas only): the tabbed terminal windows of desktop systems and the reverse history search of shells.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, term, write};

cyber_user::entry!(main);
cyber_user::heap!(2 * 1024 * 1024);

const W: usize = 760;
const H: usize = 460;
const TABS_H: usize = 22;
const LINE_H: usize = 12;
const CHAR_W: usize = 6;
const SEARCH_H: usize = 18;
const COLS: usize = (W - 8) / CHAR_W;
const ROWS: usize = (H - TABS_H - 6 - SEARCH_H) / LINE_H;
const TAB_W: usize = 120;
const MAX_TABS: usize = 6;
const SCROLLBACK: usize = 2000;
const HISTORY: usize = 500;

const BG: u32 = 0x00_10_18_28;
const TEXT: u32 = 0x00_D8_E6_F0;
const CURSOR: u32 = 0x00_40_D0_FF;
const BAR: u32 = 0x00_1C_26_36;
const TAB_ON: u32 = 0x00_10_18_28;
const TAB_OFF: u32 = 0x00_2A_36_48;
const DIM: u32 = 0x00_80_90_A8;
const SEARCH_BG: u32 = 0x00_30_28_10;
const MATCH: u32 = 0x00_FF_D0_60;

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- history ----

fn history_path() -> String {
    let root = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
    format!("{}/config/istoric-terminal.txt", root)
}

fn load_history(path: &str) -> Vec<String> {
    let size = cyber_user::stat(path);
    if size <= 0 {
        return Vec::new();
    }
    let fd = open(path);
    if fd < 0 {
        return Vec::new();
    }
    let mut data = alloc::vec![0u8; (size as usize).min(256 * 1024)];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    let text = String::from_utf8_lossy(&data[..at]).to_string();
    let lines: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect();
    let skip = lines.len().saturating_sub(HISTORY);
    lines.into_iter().skip(skip).collect()
}

/// Rewrites the history file (a few KiB): `<file>.nou` first, then in place of the old one.
fn save_history(path: &str, lines: &[String]) {
    let dir = path.rsplit_once('/').map_or("/", |(d, _)| d);
    if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
        create(dir, true);
    }
    let mut text = String::new();
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    if create(&fresh, false) < 0 {
        return;
    }
    let fd = open(&fresh);
    if fd < 0 {
        return;
    }
    let n = write(fd as u64, text.as_bytes());
    close(fd);
    if n as usize != text.len() {
        let _ = cyber_user::remove(&fresh);
        return;
    }
    let _ = cyber_user::remove(path);
    let _ = cyber_user::rename(&fresh, path);
    let _ = cyber_user::sync(path);
}

// ---- tabs ----

struct Tab {
    id: i64,
    /// Shown on the serial port: 1 = `terminal: `, N = `terminal#N: `.
    number: usize,
    lines: VecDeque<String>,
    cur: String,
    /// What was typed on the current command line (to replace it with a command from the history).
    typed: String,
    /// Where Up / Down are in the history (None = on the line being typed).
    hist_pos: Option<usize>,
    /// Lines scrolled back.
    back: usize,
    /// The last command run here (the tab's name).
    last: String,
}

impl Tab {
    fn new_line(&mut self) {
        let line = core::mem::take(&mut self.cur);
        if self.number == 1 {
            println!("terminal: {}", line);
        } else {
            println!("terminal#{}: {}", self.number, line);
        }
        self.lines.push_back(line);
        if self.lines.len() > SCROLLBACK {
            self.lines.pop_front();
        }
    }

    fn put(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => self.new_line(),
                '\r' => {}
                '\u{8}' => {
                    self.cur.pop();
                }
                c => {
                    if self.cur.chars().count() == COLS {
                        self.new_line();
                    }
                    self.cur.push(c);
                }
            }
        }
    }

    /// Sends text to the shell, keeping track of the typed line.
    fn send(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\u{8}' => {
                    self.typed.pop();
                }
                '\n' => {}
                c => self.typed.push(c),
            }
        }
        term::write(self.id, text);
    }

    /// Replaces the typed line with `line` (Backspaces for the old text, then the new one).
    fn replace_typed(&mut self, line: &str) {
        let erase: String = core::iter::repeat_n('\u{8}', self.typed.chars().count()).collect();
        if !erase.is_empty() {
            self.send(&erase);
        }
        self.send(line);
    }
}

#[derive(Default)]
struct Search {
    on: bool,
    query: String,
    /// How many matches to skip (Ctrl+R again = an older one).
    skip: usize,
}

struct App {
    tabs: Vec<Tab>,
    cur: usize,
    next_number: usize,
    history: Vec<String>,
    history_file: String,
    search: Search,
    status: String,
}

impl App {
    fn new_tab(&mut self) {
        if self.tabs.len() >= MAX_TABS {
            self.status = format!("cel mult {} tab-uri", MAX_TABS);
            return;
        }
        let id = term::open();
        if id < 0 {
            self.status = format!("nu pot porni un shell ({})", error_text(id));
            return;
        }
        self.next_number += 1;
        let number = self.next_number;
        self.tabs.push(Tab { id, number, lines: VecDeque::new(), cur: String::new(), typed: String::new(), hist_pos: None, back: 0, last: String::new() });
        self.cur = self.tabs.len() - 1;
    }

    /// Enter on the current tab: the typed line goes to the history.
    fn enter(&mut self) {
        let t = &mut self.tabs[self.cur];
        let line = core::mem::take(&mut t.typed);
        term::write(t.id, "\n");
        t.hist_pos = None;
        let line = line.trim().to_string();
        if line.is_empty() {
            return;
        }
        t.last = line.clone();
        if self.history.last() != Some(&line) {
            self.history.push(line);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
            save_history(&self.history_file, &self.history);
        }
    }

    fn history_step(&mut self, older: bool) {
        let n = self.history.len();
        let t = &mut self.tabs[self.cur];
        let pos = match (t.hist_pos, older) {
            (None, true) if n > 0 => Some(n - 1),
            (None, _) => return,
            (Some(p), true) => Some(p.saturating_sub(1)),
            (Some(p), false) if p + 1 < n => Some(p + 1),
            (Some(_), false) => None,
        };
        t.hist_pos = pos;
        let line = pos.map(|p| self.history[p].clone()).unwrap_or_default();
        self.tabs[self.cur].replace_typed(&line);
    }

    /// The match of the history search: newest first, `skip` matches skipped.
    fn found(&self) -> Option<&String> {
        let q = self.search.query.to_lowercase();
        self.history.iter().rev().filter(|h| h.to_lowercase().contains(&q)).nth(self.search.skip)
    }

    fn search_key(&mut self, k: char) {
        match k {
            '\u{1b}' => self.search = Search::default(),
            '\n' | '\t' => {
                let line = self.found().cloned();
                self.search = Search::default();
                if let Some(line) = line {
                    self.tabs[self.cur].replace_typed(&line);
                    if k == '\n' {
                        self.enter();
                    }
                }
            }
            '\u{8}' => {
                self.search.query.pop();
                self.search.skip = 0;
            }
            c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) => {
                self.search.query.push(c);
                self.search.skip = 0;
            }
            _ => {}
        }
    }

    fn key(&mut self, k: char) {
        if self.search.on {
            self.search_key(k);
            return;
        }
        self.tabs[self.cur].back = 0;
        match k {
            KEY_UP => self.history_step(true),
            KEY_DOWN => self.history_step(false),
            '\n' => self.enter(),
            k if ('\u{F700}'..='\u{F8FF}').contains(&k) => {}
            k => {
                let mut b = [0u8; 4];
                self.tabs[self.cur].send(k.encode_utf8(&mut b));
            }
        }
    }

    fn ctrl(&mut self, k: char) {
        match k {
            't' => self.new_tab(),
            'w' => {
                // The tab's shell ends; the tab goes when its terminal reports it closed.
                term::write(self.tabs[self.cur].id, "\u{8}".repeat(self.tabs[self.cur].typed.chars().count()).as_str());
                self.tabs[self.cur].typed.clear();
                term::write(self.tabs[self.cur].id, "exit\n");
            }
            'j' => self.cur = (self.cur + self.tabs.len() - 1) % self.tabs.len(),
            'k' => self.cur = (self.cur + 1) % self.tabs.len(),
            'r' => {
                if self.search.on {
                    self.search.skip += 1;
                } else {
                    self.search = Search { on: true, ..Search::default() };
                }
            }
            'u' => {
                let t = &mut self.tabs[self.cur];
                t.back = (t.back + ROWS / 2).min(t.lines.len().saturating_sub(ROWS - 1));
            }
            'd' => {
                let t = &mut self.tabs[self.cur];
                t.back = t.back.saturating_sub(ROWS / 2);
            }
            'l' => self.tabs[self.cur].lines.clear(),
            _ => {}
        }
    }

    fn click(&mut self, x: usize, y: usize) {
        if y < TABS_H {
            if x / TAB_W < self.tabs.len() {
                self.cur = x / TAB_W;
            } else if x / TAB_W == self.tabs.len() && x % TAB_W < 28 {
                self.new_tab();
            }
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, W, TABS_H, BAR);
        for (i, t) in self.tabs.iter().enumerate() {
            let x = i * TAB_W;
            c.fill(x + 1, 2, TAB_W - 2, TABS_H - 2, if i == self.cur { TAB_ON } else { TAB_OFF });
            let name = if t.last.is_empty() { String::from("shell") } else { t.last.chars().take(14).collect() };
            c.text(x + 8, 8, &format!("{} {}", i + 1, name), if i == self.cur { TEXT } else { DIM }, 1);
        }
        if self.tabs.len() < MAX_TABS {
            let x = self.tabs.len() * TAB_W;
            c.fill(x + 2, 3, 22, TABS_H - 5, TAB_OFF);
            c.text(x + 10, 8, "+", TEXT, 1);
        }
        let t = &self.tabs[self.cur];
        // The last ROWS lines (the current one included), `back` lines further up when scrolled.
        let total = t.lines.len() + 1;
        let end = total - t.back.min(total - 1);
        let start = end.saturating_sub(ROWS);
        for (row, i) in (start..end).enumerate() {
            let text = if i < t.lines.len() { t.lines[i].as_str() } else { t.cur.as_str() };
            c.text(4, TABS_H + 4 + row * LINE_H, text, TEXT, 1);
        }
        if t.back == 0 {
            let y = TABS_H + 4 + (end - start - 1) * LINE_H;
            c.fill(4 + t.cur.chars().count() * CHAR_W, y, CHAR_W, LINE_H - 2, CURSOR);
        }
        let y = H - SEARCH_H;
        if self.search.on {
            c.fill(0, y, W, SEARCH_H, SEARCH_BG);
            let found = self.found().cloned().unwrap_or_else(|| String::from("(nimic)"));
            let s = format!("istoric: {}_   ->  {}", self.search.query, found);
            c.text(6, y + 5, &s, MATCH, 1);
            c.text(W - 6 - 50 * CHAR_W, y + 5, "Ctrl+R mai vechi  Enter ruleaza  Tab pune  Esc", DIM, 1);
        } else {
            c.fill(0, y, W, SEARCH_H, BAR);
            let s = if t.back > 0 {
                format!("derulat {} randuri inapoi (Ctrl+D inainte)", t.back)
            } else if !self.status.is_empty() {
                self.status.clone()
            } else {
                String::from("Ctrl+T tab nou  Ctrl+W inchide  Ctrl+J/K tab-uri  Sus/Jos istoric  Ctrl+R cauta  Ctrl+U/D deruleaza")
            };
            c.text(6, y + 5, &s, DIM, 1);
        }
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Terminal", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("terminal: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    let history_file = history_path();
    let history = load_history(&history_file);
    let mut app = App { tabs: Vec::new(), cur: 0, next_number: 0, history, history_file, search: Search::default(), status: String::new() };
    app.new_tab();
    if app.tabs.is_empty() {
        return 1;
    }
    if let Some(command) = cyber_user::args().nth(1) {
        app.tabs[0].send(command);
        app.enter();
    }
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut buf = [0u8; 4096];
    let mut dirty = true;
    loop {
        // Show what the shells printed (every tab, so a busy one in the background keeps going).
        let mut i = 0;
        while i < app.tabs.len() {
            let n = term::read(app.tabs[i].id, &mut buf);
            if n < 0 {
                // The shell ended (`exit` or Ctrl+W): the tab goes.
                app.tabs.remove(i);
                if app.tabs.is_empty() {
                    return 0;
                }
                if app.cur >= i && app.cur > 0 {
                    app.cur -= 1;
                }
                dirty = true;
                continue;
            }
            if n > 0 {
                app.tabs[i].put(core::str::from_utf8(&buf[..n as usize]).unwrap_or("?"));
                dirty = true;
                continue; // more may be waiting
            }
            i += 1;
        }
        if dirty {
            app.draw(&mut c, &win);
            dirty = false;
        }
        match win.wait_event_for(30) {
            Err(()) => return 0,
            Ok(Some(Event::Key(k))) => {
                app.status.clear();
                app.key(k);
                dirty = true;
            }
            Ok(Some(Event::Ctrl(k))) => {
                app.status.clear();
                app.ctrl(k);
                dirty = true;
            }
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => {
                app.click(x, y);
                dirty = true;
            }
            _ => {}
        }
    }
}
