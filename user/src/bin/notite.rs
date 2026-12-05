//! Quick notes (P6-TUF-19, coada #17 of the TUF lab = O2): text and check lists, kept as small Markdown files in
//! `notite/` on the stick (/usb, else /disk): `nota-NNN.md`, the first line `# Title`, check list lines `- [ ] ...` /
//! `- [x] ...` (the same form GitHub shows as boxes). The window: the notes on the left, the open note on the right;
//! everything is saved by itself (after Enter, after 2 s without typing, when another note is opened, on Esc).
//! Keys: Ctrl+N new note, Ctrl+T box on / ticked / not ticked, Ctrl+S save, Ctrl+D twice = move the note to
//! `notite/sterse/` (nothing is deleted), Tab = the list (Up / Down, Enter back), Esc = save and close.
//! From the terminal or the agent: `notite lista | arata N | noua <titlu> | adauga N <text> | sarcina N <text> |
//! bifeaza N <al catelea>`.
//! Inspiration (ideas only): the sticky-note and check-list apps of phones and desktops, and Markdown task lists.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 780;
const H: usize = 520;
const LIST_W: usize = 220;
const ROW_H: usize = 26;
const LIST_TOP: usize = 48;
const ED_X: usize = 232;
const ED_Y: usize = 12;
const LINE_H: usize = 22;
const CHAR_W: usize = 12;
const BAR_Y: usize = H - 24;
const ROWS: usize = (BAR_Y - ED_Y) / LINE_H;
const COLS: usize = (W - ED_X - 8) / CHAR_W;
/// The largest note read (bytes).
const MAX_NOTE: usize = 64 * 1024;

const BG: u32 = 0x00_FF_FD_F0;
const LIST_BG: u32 = 0x00_2A_30_38;
const LIST_SEL: u32 = 0x00_20_70_C0;
const LIST_TEXT: u32 = 0x00_E8_EC_F0;
const TEXT: u32 = 0x00_20_20_20;
const DONE: u32 = 0x00_98_98_98;
const BOX: u32 = 0x00_20_70_C0;
const CURSOR: u32 = 0x00_C0_30_30;
const BAR: u32 = 0x00_E2_E7_EC;
const BUTTON: u32 = 0x00_2E_8B_57;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- files ----

fn notes_dir() -> String {
    let root = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
    format!("{}/notite", root)
}

fn ensure_dir(dir: &str) -> Result<(), String> {
    if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
        let r = create(dir, true);
        if r < 0 {
            return Err(format!("{}: {}", dir, error_text(r)));
        }
    }
    Ok(())
}

/// The notes (`nota-*.md`) of `dir`, by name.
fn note_names(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut names: Vec<String> =
        String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| l.starts_with("nota-") && l.ends_with(".md")).map(|l| l.to_string()).collect();
    names.sort();
    names
}

fn read_text(path: &str) -> Result<String, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut data = alloc::vec![0u8; (size as usize).min(MAX_NOTE)];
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
    Ok(String::from_utf8_lossy(&data).to_string())
}

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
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
        return Err(format!("{}: scrierea nu a mers ({})", path, error_text(n.min(-1))));
    }
    Ok(())
}

/// Replaces the file: the new text goes to `<path>.nou` first, so a failed write never loses the old note.
fn save_text(path: &str, text: &str) -> Result<(), String> {
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    write_new(&fresh, text.as_bytes())?;
    if cyber_user::stat(path) >= 0 {
        let r = cyber_user::remove(path);
        if r < 0 {
            return Err(format!("{}: {}", path, error_text(r)));
        }
    }
    let r = cyber_user::rename(&fresh, path);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

/// The first free `nota-NNN.md` of `dir`.
fn new_name(dir: &str) -> String {
    let taken = note_names(dir);
    (1..10000).map(|n| format!("nota-{:03}.md", n)).find(|n| !taken.contains(n)).unwrap_or_else(|| String::from("nota-9999.md"))
}

// ---- the text of a note ----

/// Whether a line is a check list item: Some(ticked).
fn item(line: &[char]) -> Option<bool> {
    if line.len() >= 6 && line[0] == '-' && line[1] == ' ' && line[2] == '[' && line[4] == ']' && line[5] == ' ' {
        match line[3] {
            ' ' => Some(false),
            'x' | 'X' => Some(true),
            _ => None,
        }
    } else {
        None
    }
}

fn title_of(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    let t = first.trim_start_matches('#').trim();
    if t.is_empty() { String::from("(fara titlu)") } else { t.to_string() }
}

/// (ticked, items) of a note.
fn progress(text: &str) -> (usize, usize) {
    let items: Vec<bool> = text.lines().filter_map(|l| item(&l.chars().collect::<Vec<_>>())).collect();
    (items.iter().filter(|t| **t).count(), items.len())
}

struct Note {
    lines: Vec<Vec<char>>,
}

impl Note {
    fn parse(text: &str) -> Note {
        let mut lines: Vec<Vec<char>> = text.split('\n').map(|l| l.trim_end_matches('\r').chars().collect()).collect();
        if lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop(); // the file's final newline
        }
        if lines.is_empty() {
            lines.push(Vec::new());
        }
        Note { lines }
    }

    fn text(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.extend(l.iter());
            s.push('\n');
        }
        s
    }

    /// Box on / ticked / not ticked; returns the change of the cursor column.
    fn toggle(&mut self, row: usize) -> isize {
        let line = &mut self.lines[row];
        match item(line) {
            Some(t) => {
                line[3] = if t { ' ' } else { 'x' };
                0
            }
            None => {
                for (i, c) in "- [ ] ".chars().enumerate() {
                    line.insert(i, c);
                }
                6
            }
        }
    }
}

// ---- the window ----

struct App {
    dir: String,
    names: Vec<String>,
    titles: Vec<(String, (usize, usize))>,
    sel: usize,
    note: Note,
    row: usize,
    col: usize,
    top: usize,
    dirty: bool,
    in_list: bool,
    status: String,
    delete_asked: bool,
}

impl App {
    fn path(&self) -> String {
        format!("{}/{}", self.dir, self.names[self.sel])
    }

    fn refresh_titles(&mut self) {
        self.titles = self
            .names
            .iter()
            .map(|n| {
                let t = read_text(&format!("{}/{}", self.dir, n)).unwrap_or_default();
                (title_of(&t), progress(&t))
            })
            .collect();
    }

    fn open_note(&mut self, i: usize) {
        self.sel = i;
        let text = read_text(&self.path()).unwrap_or_default();
        self.note = Note::parse(&text);
        self.row = 0;
        self.col = self.note.lines[0].len();
        self.top = 0;
        self.dirty = false;
    }

    fn save(&mut self, loud: bool) {
        if !self.dirty && !loud {
            return;
        }
        let text = self.note.text();
        match save_text(&self.path(), &text) {
            Ok(()) => {
                self.dirty = false;
                let (done, all) = progress(&text);
                if let Some(t) = self.titles.get_mut(self.sel) {
                    *t = (title_of(&text), (done, all));
                }
                if loud {
                    println!("notite: salvat {} ({} randuri, {}/{} bifate)", self.path(), self.note.lines.len(), done, all);
                }
                self.status = format!("Salvat: {}", self.names[self.sel]);
            }
            Err(e) => {
                println!("notite: {}", e);
                self.status = e;
            }
        }
    }

    fn new_note(&mut self) {
        self.save(false);
        let name = new_name(&self.dir);
        if let Err(e) = save_text(&format!("{}/{}", self.dir, name), "# \n") {
            self.status = e;
            return;
        }
        self.names = note_names(&self.dir);
        self.refresh_titles();
        let i = self.names.iter().position(|n| *n == name).unwrap_or(0);
        self.open_note(i);
        self.in_list = false;
        self.status = format!("Nota noua: {} (scrie titlul)", name);
    }

    fn delete(&mut self) {
        if !self.delete_asked {
            self.delete_asked = true;
            self.status = String::from("Ctrl+D inca o data = muta nota in notite/sterse");
            return;
        }
        self.delete_asked = false;
        self.save(false);
        let bin = format!("{}/sterse", self.dir);
        let moved = ensure_dir(&bin).and_then(|_| {
            let to = format!("{}/{}", bin, self.names[self.sel]);
            let _ = cyber_user::remove(&to);
            let r = cyber_user::rename(&self.path(), &to);
            if r < 0 { Err(format!("{}: {}", to, error_text(r))) } else { Ok(to) }
        });
        match moved {
            Ok(to) => {
                println!("notite: mutata in {}", to);
                self.status = format!("Mutata in {}", to);
                self.names = note_names(&self.dir);
                if self.names.is_empty() {
                    self.new_note();
                } else {
                    self.refresh_titles();
                    self.open_note(self.sel.min(self.names.len() - 1));
                }
            }
            Err(e) => self.status = e,
        }
    }

    fn line(&mut self) -> &mut Vec<char> {
        &mut self.note.lines[self.row]
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.delete_asked = false;
    }

    fn enter(&mut self) {
        let col = self.col;
        let current = self.note.lines[self.row].clone();
        match item(&current) {
            Some(_) if current.len() == 6 && col == 6 => {
                // Enter on an empty item ends the list: the line becomes plain and empty.
                self.line().clear();
                self.col = 0;
            }
            Some(_) if col >= 6 => {
                let mut rest: Vec<char> = "- [ ] ".chars().collect();
                rest.extend_from_slice(&current[col..]);
                self.line().truncate(col);
                self.note.lines.insert(self.row + 1, rest);
                self.row += 1;
                self.col = 6;
            }
            _ => {
                let rest = current[col..].to_vec();
                self.line().truncate(col);
                self.note.lines.insert(self.row + 1, rest);
                self.row += 1;
                self.col = 0;
            }
        }
        self.changed();
        self.save(false);
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        if k == '\u{1b}' {
            self.save(false);
            return false;
        }
        if self.in_list {
            match k {
                KEY_UP if self.sel > 0 => {
                    self.save(false);
                    self.open_note(self.sel - 1);
                }
                KEY_DOWN if self.sel + 1 < self.names.len() => {
                    self.save(false);
                    self.open_note(self.sel + 1);
                }
                '\n' | '\t' | KEY_RIGHT => self.in_list = false,
                _ => {}
            }
            return true;
        }
        let len = self.note.lines[self.row].len();
        match k {
            '\t' => {
                self.save(false);
                self.in_list = true;
            }
            '\n' => self.enter(),
            '\u{8}' => {
                if self.col > 0 {
                    self.col -= 1;
                    let c = self.col;
                    self.line().remove(c);
                    self.changed();
                } else if self.row > 0 {
                    let cur = self.note.lines.remove(self.row);
                    self.row -= 1;
                    self.col = self.note.lines[self.row].len();
                    self.line().extend(cur);
                    self.changed();
                }
            }
            KEY_DELETE => {
                if self.col < len {
                    let c = self.col;
                    self.line().remove(c);
                    self.changed();
                } else if self.row + 1 < self.note.lines.len() {
                    let next = self.note.lines.remove(self.row + 1);
                    self.line().extend(next);
                    self.changed();
                }
            }
            KEY_LEFT => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.note.lines[self.row].len();
                }
            }
            KEY_RIGHT => {
                if self.col < len {
                    self.col += 1;
                } else if self.row + 1 < self.note.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
            }
            KEY_UP if self.row > 0 => {
                self.row -= 1;
                self.col = self.col.min(self.note.lines[self.row].len());
            }
            KEY_DOWN if self.row + 1 < self.note.lines.len() => {
                self.row += 1;
                self.col = self.col.min(self.note.lines[self.row].len());
            }
            KEY_HOME => self.col = 0,
            KEY_END => self.col = len,
            c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && len < 400 => {
                let col = self.col;
                self.line().insert(col, c);
                self.col += 1;
                self.changed();
            }
            _ => {}
        }
        true
    }

    fn ctrl(&mut self, c: char) {
        match c {
            'n' => self.new_note(),
            't' if !self.in_list => {
                let d = self.note.toggle(self.row);
                self.col = (self.col as isize + d) as usize;
                self.changed();
                self.save(false);
            }
            's' => self.save(true),
            'd' => self.delete(),
            _ => {}
        }
        if c != 'd' {
            self.delete_asked = false;
        }
    }

    fn click(&mut self, x: usize, y: usize) {
        if x < LIST_W {
            if y < LIST_TOP - 8 && y >= 8 && x >= LIST_W - 98 {
                self.new_note();
            } else if y >= LIST_TOP {
                let i = (y - LIST_TOP) / ROW_H;
                if i < self.names.len() && i != self.sel {
                    self.save(false);
                    self.open_note(i);
                }
                self.in_list = false;
            }
            return;
        }
        if x >= ED_X && (ED_Y..BAR_Y).contains(&y) {
            self.in_list = false;
            let row = self.top + (y - ED_Y) / LINE_H;
            if row >= self.note.lines.len() {
                return;
            }
            let col = (x - ED_X) / CHAR_W;
            self.row = row;
            if col < 3 && item(&self.note.lines[row]).is_some() {
                self.note.toggle(row);
                self.changed();
                self.save(false);
            }
            self.col = col.min(self.note.lines[row].len());
        }
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        if self.row < self.top {
            self.top = self.row;
        }
        if self.row >= self.top + ROWS {
            self.top = self.row + 1 - ROWS;
        }
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, LIST_W, H, LIST_BG);
        c.text(10, 18, "Notite", LIST_TEXT, 2);
        c.fill(LIST_W - 98, 10, 88, 26, BUTTON);
        c.text(LIST_W - 90, 16, "+ Noua", WHITE, 2);
        for (i, (t, (done, all))) in self.titles.iter().enumerate() {
            let y = LIST_TOP + i * ROW_H;
            if y + ROW_H > BAR_Y {
                break;
            }
            if i == self.sel {
                c.fill(0, y, LIST_W, ROW_H - 2, if self.in_list { LIST_SEL } else { 0x00_3C_46_52 });
            }
            let shown: String = t.chars().take(24).collect();
            c.text(10, y + 9, &shown, LIST_TEXT, 1);
            if *all > 0 {
                let p = format!("{}/{}", done, all);
                c.text(LIST_W - 10 - p.len() * 6, y + 9, &p, if done == all { 0x00_7C_D9_8C } else { 0x00_A0_A8_B0 }, 1);
            }
        }
        let left = self.col.saturating_sub(COLS - 1);
        for (i, line) in self.note.lines.iter().enumerate().skip(self.top).take(ROWS) {
            let y = ED_Y + (i - self.top) * LINE_H;
            let ticked = item(line);
            let mut x = ED_X;
            let colour = if ticked == Some(true) { DONE } else { TEXT };
            let start = if i == self.row { left } else { 0 };
            for (j, ch) in line.iter().enumerate().skip(start).take(COLS) {
                if ticked.is_some() && j < 6 {
                    if j == 0 {
                        // The box over the "- [ ] " marker: an outline, and a tick when done.
                        let (bx, by) = (x + 2, y + 1);
                        c.fill(bx, by, 16, 2, BOX);
                        c.fill(bx, by + 14, 16, 2, BOX);
                        c.fill(bx, by, 2, 16, BOX);
                        c.fill(bx + 14, by, 2, 16, BOX);
                        if ticked == Some(true) {
                            c.fill(bx + 4, by + 4, 8, 8, BOX);
                        }
                    }
                } else {
                    let mut b = [0u8; 4];
                    c.text(x, y + 2, ch.encode_utf8(&mut b), colour, 2);
                }
                x += CHAR_W;
            }
            if ticked == Some(true) && line.len() > 6 {
                let from = ED_X + 6usize.saturating_sub(start) * CHAR_W;
                c.fill(from, y + 9, (x.max(from) - from).min(W - from - 4), 2, DONE);
            }
            if i == self.row && !self.in_list {
                let cx = ED_X + (self.col - start) * CHAR_W;
                c.fill(cx, y, 2, LINE_H - 2, CURSOR);
            }
        }
        c.fill(LIST_W, BAR_Y, W - LIST_W, H - BAR_Y, BAR);
        c.fill(0, BAR_Y, LIST_W, H - BAR_Y, BAR);
        let help = "Ctrl+N noua  Ctrl+T bifa  Ctrl+S salveaza  Ctrl+D sterge  Tab lista  Esc";
        c.text(8, BAR_Y + 4, help, TEXT, 1);
        let status: String = self.status.chars().take(120).collect();
        c.text(8, BAR_Y + 14, &status, 0x00_50_60_70, 1);
        win.present_all(c);
    }
}

// ---- the terminal ----

fn cli(args: &[&str]) -> i64 {
    let dir = notes_dir();
    if let Err(e) = ensure_dir(&dir) {
        println!("notite: {}", e);
        return 1;
    }
    let names = note_names(&dir);
    let pick = |s: Option<&&str>| -> Result<String, String> {
        let n: usize = s.and_then(|s| s.parse().ok()).ok_or("care nota? (numarul din `notite lista`)")?;
        names.get(n.wrapping_sub(1)).map(|f| format!("{}/{}", dir, f)).ok_or(format!("nu exista nota {} (sunt {})", n, names.len()))
    };
    let result: Result<String, String> = match args[0] {
        "lista" => {
            let mut out = format!("notite: {} notite in {}", names.len(), dir);
            for (i, n) in names.iter().enumerate() {
                let t = read_text(&format!("{}/{}", dir, n)).unwrap_or_default();
                let (done, all) = progress(&t);
                out.push_str(&format!("\n{}. {} ({}, {}/{} bifate)", i + 1, title_of(&t), n, done, all));
            }
            Ok(out)
        }
        "arata" => pick(args.get(1)).and_then(|p| read_text(&p)).map(|t| t.trim_end().to_string()),
        "noua" => {
            let title = args[1..].join(" ");
            let path = format!("{}/{}", dir, new_name(&dir));
            save_text(&path, &format!("# {}\n", title)).map(|_| format!("notite: noua {}", path))
        }
        "adauga" | "sarcina" => pick(args.get(1)).and_then(|p| {
            let text = args.get(2..).map(|a| a.join(" ")).unwrap_or_default();
            let mut note = Note::parse(&read_text(&p)?);
            let line = if args[0] == "sarcina" { format!("- [ ] {}", text) } else { text };
            note.lines.push(line.chars().collect());
            save_text(&p, &note.text()).map(|_| format!("notite: {}: adaugat \"{}\"", p, line))
        }),
        "bifeaza" => pick(args.get(1)).and_then(|p| {
            let k: usize = args.get(2).and_then(|s| s.parse().ok()).ok_or("a cata sarcina?")?;
            let mut note = Note::parse(&read_text(&p)?);
            let row = note.lines.iter().enumerate().filter(|(_, l)| item(l).is_some()).map(|(i, _)| i).nth(k.wrapping_sub(1)).ok_or(format!("nota are mai putin de {} sarcini", k))?;
            note.toggle(row);
            let text = note.text();
            save_text(&p, &text)?;
            let (done, all) = progress(&text);
            Ok(format!("notite: {}: sarcina {} {}; {}/{} bifate", p, k, if item(&note.lines[row]) == Some(true) { "bifata" } else { "debifata" }, done, all))
        }),
        _ => Err(String::from("folosire: notite [lista | arata N | noua <titlu> | adauga N <text> | sarcina N <text> | bifeaza N <al catelea>]")),
    };
    match result {
        Ok(s) => {
            println!("{}", s);
            0
        }
        Err(e) => {
            println!("notite: {}", e);
            1
        }
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if !args.is_empty() {
        return cli(&args);
    }
    let dir = notes_dir();
    if let Err(e) = ensure_dir(&dir) {
        println!("notite: {}", e);
        return 1;
    }
    let win = match Window::open("Notite", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("notite: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let names = note_names(&dir);
    let mut app = App {
        dir,
        names,
        titles: Vec::new(),
        sel: 0,
        note: Note { lines: alloc::vec![Vec::new()] },
        row: 0,
        col: 0,
        top: 0,
        dirty: false,
        in_list: false,
        status: String::new(),
        delete_asked: false,
    };
    if app.names.is_empty() {
        app.new_note();
    } else {
        app.refresh_titles();
        app.open_note(0);
    }
    app.draw(&mut c, &win);
    loop {
        match win.wait_event_for(2000) {
            Err(()) => {
                app.save(false); // closed with the title bar button
                break;
            }
            Ok(None) => {
                if app.dirty {
                    app.save(false);
                } else {
                    continue;
                }
            }
            Ok(Some(Event::Key(k))) => {
                if !app.key(k) {
                    break;
                }
            }
            Ok(Some(Event::Ctrl(k))) => app.ctrl(k),
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => app.click(x, y),
            Ok(Some(_)) => continue,
        }
        app.draw(&mut c, &win);
    }
    0
}
