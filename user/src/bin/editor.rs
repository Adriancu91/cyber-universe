//! Text editor (P4 first; P6-TUF-20 = coada #18 of the TUF lab: tabs, line numbers, find / replace, colours for Rust and
//! Markdown). `editor [file...]` opens each file in a tab (a missing file is a new one). Keys: arrows, Home, End,
//! Backspace, Delete; Ctrl+S save (asks a name for a new file), Ctrl+O open, Ctrl+N new tab, Ctrl+T next tab (or a
//! click on the tab), Ctrl+W close the tab, Ctrl+F find (Enter = next), Ctrl+H replace (Enter = the next one, Ctrl+A =
//! all), Ctrl+G go to a line, Ctrl+R Kronos summarises the saved file (P6-TUF-65), Ctrl+C copies the current line
//! and Ctrl+V pastes the system's copy memory at the cursor (P6-462, PLAN-OS 2.7 b), Ctrl+Q quit (twice when something is not saved). Files are UTF-8, at most 1 MiB.
//! P6-TUF-45 (coada #43): Open and Save as show the folder's files (Tab = stick / disc, Up / Down / click, the typed
//! start of a name picks the row, Enter goes into a folder); saving over a file puts its version from before this
//! editor touched it in `<stick or disc>/.cos/editor/<date-time>/...`; Save as onto another existing file asks twice.
//! Inspiration (ideas only): the tabbed editors of desktop systems (one file per tab, a gutter of line numbers, a find
//! bar at the bottom) and the usual colour rules for Rust and Markdown.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
// Small blocks from a 2 MiB heap; a big file's text in kernel regions of its own.
cyber_user::heap_mare!(2 * 1024 * 1024);

const W: usize = 820;
const H: usize = 560;
const TABS_H: usize = 24;
const TOP: usize = TABS_H + 6;
const LINE_H: usize = 22;
const CHAR_W: usize = 12;
const GUTTER: usize = 5 * CHAR_W + 8;
const PROMPT_Y: usize = H - 42;
const STATUS_Y: usize = H - 18;
const ROWS: usize = (PROMPT_Y - TOP) / LINE_H;
const COLS: usize = (W - GUTTER - 6) / CHAR_W;
const MAX: usize = 1024 * 1024;
const TAB_W: usize = 150;
const MAX_TABS: usize = 5;

const BG: u32 = 0x00_FF_FF_FF;
const BAR: u32 = 0x00_E8_EC_F0;
const TAB_ON: u32 = 0x00_FF_FF_FF;
const TAB_OFF: u32 = 0x00_CC_D3_DA;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const GUTTER_BG: u32 = 0x00_F2_F4_F6;
const GUTTER_FG: u32 = 0x00_98_A2_AC;
const CURRENT: u32 = 0x00_F5_F8_FF;
const CURSOR: u32 = 0x00_20_70_C0;
const FOUND: u32 = 0x00_FF_E8_80;
const FOUND_NOW: u32 = 0x00_FF_B0_40;
const PROMPT_BG: u32 = 0x00_FF_F6_D8;

const KEYWORD: u32 = 0x00_8E_24_AA;
const STRING: u32 = 0x00_2E_7D_32;
const COMMENT: u32 = 0x00_8A_8A_8A;
const NUMBER: u32 = 0x00_C0_5A_00;
const TYPE: u32 = 0x00_1F_5F_B0;
const MACRO: u32 = 0x00_B0_30_60;

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- files ----

fn load(path: &str) -> Result<(Vec<u8>, bool), String> {
    let size = cyber_user::stat(path);
    if size == cyber_user::E_NOT_FOUND {
        return Ok((Vec::new(), false));
    }
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX {
        return Err(format!("{}: prea mare ({} octeti, cel mult 1 MiB)", path, size));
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
    Ok((data, true))
}

/// The stick or the disk a path is on (`/usb`, `/disk`): the places with a trash. Elsewhere (`/etc`, `/tmp`) none.
fn place_of(path: &str) -> Option<&'static str> {
    ["/usb", "/disk"].into_iter().find(|p| path.strip_prefix(p).is_some_and(|r| r.starts_with('/')))
}

/// Moves `path` to `<place>/.cos/editor/<date-time>/<path inside the place>` (P6-TUF-45, coada #43), making the folders;
/// a name already there gets `.2`, `.3`, ... Returns where it went.
fn to_trash(path: &str) -> Result<String, String> {
    let Some(place) = place_of(path) else {
        return Err(format!("{}: nu are cos", path));
    };
    let rel = &path[place.len() + 1..];
    let stamp = cyber_user::time()
        .map(|t| format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second))
        .unwrap_or_else(|| String::from("fara-ora"));
    let mut dest = format!("{}/.cos/editor/{}/{}", place, stamp, rel);
    let mut dir = String::from(place);
    for part in dest[place.len() + 1..].split('/').collect::<Vec<_>>().split_last().map(|(_, d)| d.to_vec()).unwrap_or_default() {
        dir.push('/');
        dir.push_str(part);
        if cyber_user::stat(&dir) == cyber_user::E_NOT_FOUND {
            let r = create(&dir, true);
            if r < 0 {
                return Err(format!("cosul {}: {}", dir, error_text(r)));
            }
        }
    }
    let base = dest.clone();
    let mut k = 2;
    while cyber_user::stat(&dest) != cyber_user::E_NOT_FOUND {
        dest = format!("{}.{}", base, k);
        k += 1;
    }
    let r = cyber_user::rename(path, &dest);
    if r < 0 {
        return Err(format!("{} -> cos: {}", path, error_text(r)));
    }
    println!("editor: varianta veche a lui {} e in cos: {}", path, dest);
    Ok(dest)
}

/// Replaces the file: the new text goes to `<path>.nou` first, so a failed write never loses the old one. `keep_old`:
/// the file there now goes to the trash instead of being removed.
fn save_file(path: &str, data: &[u8], keep_old: bool) -> Result<(), String> {
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    let r = create(&fresh, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(&fresh);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut done = 0;
    while done < data.len() {
        let n = write(fd as u64, &data[done..data.len().min(done + 64 * 1024)]);
        if n <= 0 {
            break;
        }
        done += n as usize;
    }
    close(fd);
    if done != data.len() {
        let _ = cyber_user::remove(&fresh);
        return Err(format!("{}: salvare incompleta ({} din {} octeti)", path, done, data.len()));
    }
    if cyber_user::stat(path) >= 0 {
        if keep_old {
            // The version from before this editor touched it goes to the trash; if that fails nothing is replaced.
            if let Err(e) = to_trash(path) {
                let _ = cyber_user::remove(&fresh);
                return Err(e);
            }
        } else {
            let r = cyber_user::remove(path);
            if r < 0 {
                return Err(format!("{}: {}", path, error_text(r)));
            }
        }
    }
    let r = cyber_user::rename(&fresh, path);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

// ---- colours ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Plain,
    Rust,
    Markdown,
}

fn lang_of(path: &str) -> Lang {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".rs") {
        Lang::Rust
    } else if p.ends_with(".md") || p.ends_with(".markdown") {
        Lang::Markdown
    } else {
        Lang::Plain
    }
}

const RUST_WORDS: [&str; 38] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
];

/// What carries from one line to the next: inside a /* */ comment (Rust), inside a ``` block (Markdown).
#[derive(Clone, Copy, Default)]
struct Carry {
    open: bool,
}

/// The colour of each character of `line`, and the state for the next line.
fn colours(line: &[char], lang: Lang, carry: Carry) -> (Vec<u32>, Carry) {
    let mut out = alloc::vec![TEXT; line.len()];
    match lang {
        Lang::Plain => (out, carry),
        Lang::Rust => rust_colours(line, &mut out, carry),
        Lang::Markdown => markdown_colours(line, &mut out, carry),
    }
}

fn rust_colours(l: &[char], out: &mut [u32], mut carry: Carry) -> (Vec<u32>, Carry) {
    let n = l.len();
    let mut i = 0;
    while i < n {
        if carry.open {
            out[i] = COMMENT;
            if l[i] == '*' && l.get(i + 1) == Some(&'/') {
                out[i + 1] = COMMENT;
                carry.open = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        let c = l[i];
        if c == '/' && l.get(i + 1) == Some(&'/') {
            out[i..].fill(COMMENT);
            break;
        }
        if c == '/' && l.get(i + 1) == Some(&'*') {
            carry.open = true;
            out[i] = COMMENT;
            out[i + 1] = COMMENT;
            i += 2;
            continue;
        }
        if c == '"' {
            let start = i;
            i += 1;
            while i < n && l[i] != '"' {
                i += if l[i] == '\\' { 2 } else { 1 };
            }
            let end = (i + 1).min(n);
            out[start..end].fill(STRING);
            i = end;
            continue;
        }
        if c == '\'' {
            // A character ('a', '\n') and not a lifetime ('a without the closing quote).
            let end = if l.get(i + 1) == Some(&'\\') { l[i + 2..].iter().position(|&x| x == '\'').map(|p| i + 2 + p) } else if l.get(i + 2) == Some(&'\'') { Some(i + 2) } else { None };
            if let Some(e) = end {
                out[i..=e].fill(STRING);
                i = e + 1;
                continue;
            }
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < n && (l[i].is_ascii_alphanumeric() || l[i] == '_' || l[i] == '.' && l.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
                i += 1;
            }
            out[start..i].fill(NUMBER);
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < n && (l[i].is_alphanumeric() || l[i] == '_') {
                i += 1;
            }
            let word: String = l[start..i].iter().collect();
            let colour = if l.get(i) == Some(&'!') {
                out[i] = MACRO;
                MACRO
            } else if RUST_WORDS.contains(&word.as_str()) {
                KEYWORD
            } else if c.is_uppercase() {
                TYPE
            } else {
                TEXT
            };
            out[start..i].fill(colour);
            continue;
        }
        i += 1;
    }
    (out.to_vec(), carry)
}

fn markdown_colours(l: &[char], out: &mut [u32], mut carry: Carry) -> (Vec<u32>, Carry) {
    let n = l.len();
    let trimmed = l.iter().position(|c| !c.is_whitespace()).unwrap_or(n);
    if l[trimmed..].starts_with(&['`', '`', '`']) {
        out.fill(STRING);
        carry.open = !carry.open;
        return (out.to_vec(), carry);
    }
    if carry.open {
        out.fill(STRING);
        return (out.to_vec(), carry);
    }
    if l.first() == Some(&'#') {
        out.fill(TYPE);
        return (out.to_vec(), carry);
    }
    if l.first() == Some(&'>') {
        out.fill(COMMENT);
        return (out.to_vec(), carry);
    }
    // A list marker: "- ", "* ", "+ " or "1. ".
    let rest = &l[trimmed..];
    if rest.len() >= 2 && matches!(rest[0], '-' | '*' | '+') && rest[1] == ' ' {
        out[trimmed] = NUMBER;
    } else if let Some(p) = rest.iter().position(|c| !c.is_ascii_digit()) {
        if p > 0 && rest[p] == '.' {
            out[trimmed..=trimmed + p].fill(NUMBER);
        }
    }
    let mut i = 0;
    while i < n {
        match l[i] {
            '`' => {
                let end = l[i + 1..].iter().position(|&c| c == '`').map_or(n, |p| i + 2 + p);
                out[i..end].fill(STRING);
                i = end;
            }
            '*' | '_' if l.get(i + 1) == Some(&l[i]) => {
                let m = l[i];
                let end = (i + 2..n.saturating_sub(1)).find(|&j| l[j] == m && l[j + 1] == m).map_or(n, |j| j + 2);
                out[i..end].fill(KEYWORD);
                i = end;
            }
            '[' => {
                let close = l[i..].iter().position(|&c| c == ']').map(|p| i + p);
                match close {
                    Some(cl) if l.get(cl + 1) == Some(&'(') => {
                        let end = l[cl..].iter().position(|&c| c == ')').map_or(n, |p| cl + p + 1);
                        out[i..=cl].fill(TYPE);
                        out[cl + 1..end].fill(COMMENT);
                        i = end;
                    }
                    _ => i += 1,
                }
            }
            _ => i += 1,
        }
    }
    (out.to_vec(), carry)
}

// ---- documents ----

struct Doc {
    path: String,
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
    top: usize,
    left: usize,
    modified: bool,
    lang: Lang,
    /// The file as it was before this editor first saved over it is already in the trash.
    trashed: bool,
}

impl Doc {
    fn new(path: &str, data: &[u8]) -> Doc {
        let text = String::from_utf8_lossy(data);
        let mut lines: Vec<Vec<char>> = text.split('\n').map(|l| l.chars().collect()).collect();
        if lines.is_empty() {
            lines.push(Vec::new());
        }
        Doc { path: path.to_string(), lines, row: 0, col: 0, top: 0, left: 0, modified: false, lang: lang_of(path), trashed: false }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut s = String::new();
        for (i, l) in self.lines.iter().enumerate() {
            if i > 0 {
                s.push('\n');
            }
            s.extend(l.iter());
        }
        s.into_bytes()
    }

    fn name(&self) -> String {
        if self.path.is_empty() {
            return String::from("(fara nume)");
        }
        self.path.rsplit('/').next().unwrap_or(&self.path).to_string()
    }

    fn insert(&mut self, c: char) {
        if c == '\n' {
            let rest = self.lines[self.row].split_off(self.col);
            self.lines.insert(self.row + 1, rest);
            self.row += 1;
            self.col = 0;
        } else {
            self.lines[self.row].insert(self.col, c);
            self.col += 1;
        }
        self.modified = true;
    }

    fn key(&mut self, k: char) {
        let len = self.lines[self.row].len();
        match k {
            '\u{8}' => {
                if self.col > 0 {
                    self.col -= 1;
                    self.lines[self.row].remove(self.col);
                    self.modified = true;
                } else if self.row > 0 {
                    let cur = self.lines.remove(self.row);
                    self.row -= 1;
                    self.col = self.lines[self.row].len();
                    self.lines[self.row].extend(cur);
                    self.modified = true;
                }
            }
            KEY_DELETE => {
                if self.col < len {
                    self.lines[self.row].remove(self.col);
                    self.modified = true;
                } else if self.row + 1 < self.lines.len() {
                    let next = self.lines.remove(self.row + 1);
                    self.lines[self.row].extend(next);
                    self.modified = true;
                }
            }
            KEY_LEFT => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.lines[self.row].len();
                }
            }
            KEY_RIGHT => {
                if self.col < len {
                    self.col += 1;
                } else if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
            }
            KEY_UP if self.row > 0 => {
                self.row -= 1;
                self.col = self.col.min(self.lines[self.row].len());
            }
            KEY_DOWN if self.row + 1 < self.lines.len() => {
                self.row += 1;
                self.col = self.col.min(self.lines[self.row].len());
            }
            KEY_HOME => self.col = 0,
            KEY_END => self.col = len,
            '\t' => {
                for _ in 0..4 {
                    self.insert(' ');
                }
            }
            '\n' => self.insert('\n'),
            c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) => self.insert(c),
            _ => {}
        }
    }

    /// The next place of `what` after the cursor (wrapping round): (row, col).
    fn find(&self, what: &[char], from_next: bool) -> Option<(usize, usize)> {
        if what.is_empty() {
            return None;
        }
        let n = self.lines.len();
        for k in 0..=n {
            let row = (self.row + k) % n;
            let line = &self.lines[row];
            let start = if k == 0 { self.col + from_next as usize } else { 0 };
            // Back on the cursor's line after going round: only the part before the cursor is left.
            let limit = if k == n { self.col } else { line.len() };
            let mut c = start;
            while c + what.len() <= line.len() && c <= limit {
                if line[c..c + what.len()] == *what {
                    return Some((row, c));
                }
                c += 1;
            }
        }
        None
    }

    fn scroll(&mut self) {
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + ROWS {
            self.top = self.row + 1 - ROWS;
        }
        if self.col < self.left {
            self.left = self.col;
        } else if self.col >= self.left + COLS {
            self.left = self.col + 1 - COLS;
        }
    }
}

// ---- the editor ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    None,
    Find,
    Replace,
    ReplaceWith,
    Goto,
    Open,
    SaveAs,
}

struct Editor {
    docs: Vec<Doc>,
    cur: usize,
    ask: Ask,
    input: Vec<char>,
    find: Vec<char>,
    status: String,
    quit_warned: bool,
    close_warned: bool,
    /// The bottom line holds the last search: the first key typed replaces it (as if it were selected).
    prefilled: bool,
    /// Open / Save as: the chosen row of the file list (None = what is typed).
    pick: Option<usize>,
    /// Save as onto another file that exists: the path, waiting for a second Enter.
    confirm: Option<String>,
}

impl Editor {
    fn doc(&mut self) -> &mut Doc {
        &mut self.docs[self.cur]
    }

    fn open_path(&mut self, path: &str) {
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.cur = i;
            return;
        }
        if self.docs.len() >= MAX_TABS {
            self.status = format!("cel mult {} fisiere deschise: inchide unul (Ctrl+W)", MAX_TABS);
            return;
        }
        match load(path) {
            Ok((data, existed)) => {
                println!("editor: deschis {} ({} octeti)", path, data.len());
                self.docs.push(Doc::new(path, &data));
                self.cur = self.docs.len() - 1;
                self.status = if existed { format!("deschis {}", path) } else { String::from("fisier nou") };
            }
            Err(e) => {
                println!("editor: {}", e);
                self.status = e;
            }
        }
    }

    fn save(&mut self) {
        if self.doc().path.is_empty() {
            let here = self.here();
            self.start(Ask::SaveAs, &here);
            return;
        }
        let data = self.doc().bytes();
        let path = self.doc().path.clone();
        let keep_old = !self.doc().trashed && place_of(&path).is_some();
        match save_file(&path, &data, keep_old) {
            Ok(()) => {
                self.doc().modified = false;
                self.doc().trashed |= keep_old;
                println!("editor: salvat {} ({} octeti)", path, data.len());
                self.status = String::from("salvat");
            }
            Err(e) => {
                println!("editor: {}", e);
                self.status = format!("nu pot salva: {}", e);
            }
        }
    }

    fn start(&mut self, ask: Ask, prefill: &str) {
        self.ask = ask;
        self.input = prefill.chars().collect();
        self.prefilled = matches!(ask, Ask::Find | Ask::Replace | Ask::Open | Ask::SaveAs) && !prefill.is_empty();
        self.pick = None;
        self.confirm = None;
    }

    /// Open / Save as show the file list.
    fn files(&self) -> bool {
        matches!(self.ask, Ask::Open | Ask::SaveAs)
    }

    /// The rows of the file list for what is typed now.
    fn rows(&self) -> Vec<(String, bool)> {
        let text: String = self.input.iter().collect();
        let (dir, name) = split_input(&text);
        entries(dir, name)
    }

    /// The folder to start Open / Save as in: the current file's, else the newest other tab's, else `/disk/`.
    fn here(&self) -> String {
        let with_path = |d: &Doc| d.path.rsplit_once('/').filter(|(a, _)| !a.is_empty()).map(|(a, _)| format!("{}/", a));
        with_path(&self.docs[self.cur]).or_else(|| self.docs.iter().rev().find_map(with_path)).unwrap_or_else(|| String::from("/disk/"))
    }

    /// Moves the cursor to the next match of the search text; false when there is none.
    fn find_next(&mut self, from_next: bool) -> bool {
        let what = self.find.clone();
        match self.doc().find(&what, from_next) {
            Some((r, c)) => {
                let d = self.doc();
                d.row = r;
                d.col = c;
                let count: usize = d.lines.iter().map(|l| count_in(l, &what)).sum();
                self.status = format!("\"{}\": {} locuri", what.iter().collect::<String>(), count);
                true
            }
            None => {
                self.status = format!("\"{}\" nu apare", what.iter().collect::<String>());
                false
            }
        }
    }

    fn replace_one(&mut self) {
        let (what, with) = (self.find.clone(), self.input.clone());
        if !self.find_next(false) {
            return;
        }
        let d = self.doc();
        let (r, c) = (d.row, d.col);
        d.lines[r].splice(c..c + what.len(), with.iter().copied());
        d.col = c + with.len();
        d.modified = true;
        self.status = String::from("inlocuit 1 (Enter = urmatorul, Ctrl+A = toate)");
    }

    fn replace_all(&mut self) {
        let (what, with) = (self.find.clone(), self.input.clone());
        if what.is_empty() {
            return;
        }
        let mut count = 0;
        let d = self.doc();
        for line in d.lines.iter_mut() {
            let mut c = 0;
            while c + what.len() <= line.len() {
                if line[c..c + what.len()] == *what {
                    line.splice(c..c + what.len(), with.iter().copied());
                    c += with.len();
                    count += 1;
                } else {
                    c += 1;
                }
            }
        }
        if count > 0 {
            d.modified = true;
            d.col = d.col.min(d.lines[d.row].len());
        }
        println!("editor: inlocuit {} x \"{}\" cu \"{}\"", count, what.iter().collect::<String>(), with.iter().collect::<String>());
        self.status = format!("inlocuite {}", count);
        self.ask = Ask::None;
    }

    /// Enter in the bottom line.
    fn answer(&mut self) {
        let text: String = self.input.iter().collect();
        match self.ask {
            Ask::Find => {
                self.find = self.input.clone();
                self.find_next(true);
            }
            Ask::Replace => {
                self.find = self.input.clone();
                self.start(Ask::ReplaceWith, "");
            }
            Ask::ReplaceWith => self.replace_one(),
            Ask::Goto => {
                match text.trim().parse::<usize>() {
                    Ok(n) if n >= 1 => {
                        let d = self.doc();
                        d.row = (n - 1).min(d.lines.len() - 1);
                        d.col = 0;
                    }
                    _ => self.status = String::from("scrie un numar de rand"),
                }
                self.ask = Ask::None;
            }
            Ask::Open | Ask::SaveAs => {
                let text = String::from(text.trim());
                let (dir, name) = split_input(&text);
                let rows = entries(dir, name);
                // Open takes the first row that fits what is typed; Save as only a row chosen with Up / Down.
                let pick = self.pick.or((self.ask == Ask::Open && !name.is_empty() && !rows.is_empty()).then_some(0));
                let path = match pick.and_then(|i| rows.get(i)) {
                    Some((n, folder)) => {
                        let p = apply_row(dir, n, *folder);
                        if *folder {
                            self.input = p.chars().collect();
                            self.pick = None;
                            return;
                        }
                        p
                    }
                    None => text,
                };
                if path.is_empty() || path.ends_with('/') {
                    self.status = String::from("scrie un nume de fisier sau alege unul din lista");
                    return;
                }
                if self.ask == Ask::Open {
                    self.ask = Ask::None;
                    self.open_path(&path);
                    return;
                }
                // Save as onto another file that exists: a second Enter, and its old version goes to the trash.
                let other = path != self.doc().path && cyber_user::stat(&path) >= 0;
                if other && self.confirm.as_deref() != Some(path.as_str()) {
                    self.status = format!("{} exista: Enter din nou il inlocuieste (cel vechi merge in cos), Esc renunta", path);
                    println!("editor: {} exista, cer confirmare", path);
                    self.input = path.chars().collect();
                    self.confirm = Some(path);
                    self.pick = None;
                    return;
                }
                self.ask = Ask::None;
                self.confirm = None;
                let d = self.doc();
                if d.path != path {
                    d.trashed = false;
                }
                d.lang = lang_of(&path);
                d.path = path;
                self.save();
            }
            Ask::None => {}
        }
    }

    /// False when the editor should close.
    fn ctrl(&mut self, k: char) -> bool {
        if k != 'q' {
            self.quit_warned = false;
        }
        if k != 'w' {
            self.close_warned = false;
        }
        match k {
            's' => self.save(),
            'o' => {
                let here = self.here();
                self.start(Ask::Open, &here);
            }
            'n' => {
                if self.docs.len() < MAX_TABS {
                    self.docs.push(Doc::new("", b""));
                    self.cur = self.docs.len() - 1;
                } else {
                    self.status = format!("cel mult {} fisiere deschise", MAX_TABS);
                }
            }
            't' => self.cur = (self.cur + 1) % self.docs.len(),
            'w' => {
                if self.doc().modified && !self.close_warned {
                    self.close_warned = true;
                    self.status = String::from("nesalvat! Ctrl+W din nou il inchide oricum");
                    return true;
                }
                self.close_warned = false;
                self.docs.remove(self.cur);
                if self.docs.is_empty() {
                    return false;
                }
                self.cur = self.cur.min(self.docs.len() - 1);
            }
            'f' => {
                let prefill: String = self.find.iter().collect();
                self.start(Ask::Find, &prefill);
            }
            'h' => {
                let prefill: String = self.find.iter().collect();
                self.start(Ask::Replace, &prefill);
            }
            'a' if self.ask == Ask::ReplaceWith => self.replace_all(),
            'g' => self.start(Ask::Goto, ""),
            // P6-462 (PLAN-OS 2.7 b): the system's copy memory (also read / filled by the remote control).
            'c' => {
                let d = self.doc();
                let mut line: String = d.lines[d.row].iter().collect();
                line.push('\n');
                let r = cyber_user::clip_set(&line);
                self.status = if r < 0 { format!("copierea refuzata: {}", error_text(r)) } else { format!("copiat randul ({} caractere)", line.chars().count() - 1) };
                println!("editor: Ctrl+C: {}", self.status);
            }
            'v' => {
                let mut buf = alloc::vec![0u8; 4096];
                let mut n = cyber_user::clip_get(&mut buf);
                if n > buf.len() as i64 {
                    buf = alloc::vec![0u8; n as usize];
                    n = cyber_user::clip_get(&mut buf);
                }
                self.status = if n < 0 {
                    format!("lipirea refuzata: {}", error_text(n))
                } else if n == 0 {
                    String::from("memoria de copiere e goala")
                } else {
                    let text = String::from_utf8_lossy(&buf[..(n as usize).min(buf.len())]).into_owned();
                    let d = self.doc();
                    for c in text.chars().filter(|c| *c != '\r') {
                        d.insert(c);
                    }
                    format!("lipit {} caractere", text.chars().count())
                };
                println!("editor: Ctrl+V: {}", self.status);
            }
            // P6-TUF-65 (coada #63): Kronos summarises the saved file in its own window.
            'r' => {
                let (path, modified) = (self.doc().path.clone(), self.doc().modified);
                self.status = if path.is_empty() {
                    String::from("salveaza intai fisierul (Ctrl+S); rezumatul se face din fisierul salvat")
                } else if modified {
                    String::from("modificari nesalvate: Ctrl+S intai, rezumatul se face din fisierul salvat")
                } else {
                    let r = cyber_user::spawn_with("/bin/kronos", &format!("--rezuma={}", path));
                    if r < 0 { format!("Kronos nu porneste: {}", error_text(r)) } else { format!("Kronos face rezumatul lui {} (fereastra lui)", path) }
                };
                println!("editor: Ctrl+R: {}", self.status);
            }
            'q' => {
                let unsaved = self.docs.iter().filter(|d| d.modified).count();
                if unsaved == 0 || self.quit_warned {
                    return false;
                }
                self.quit_warned = true;
                self.status = format!("modificari nesalvate in {} fisiere! Ctrl+Q din nou ca sa iesi", unsaved);
            }
            _ => {}
        }
        true
    }

    fn key(&mut self, k: char) {
        self.quit_warned = false;
        self.close_warned = false;
        if self.ask != Ask::None {
            let files = self.files();
            match k {
                '\u{1b}' => {
                    self.ask = Ask::None;
                    self.confirm = None;
                }
                '\n' => self.answer(),
                '\u{8}' => {
                    self.input.pop();
                    self.pick = None;
                    self.confirm = None;
                }
                KEY_DOWN if files => {
                    let n = self.rows().len();
                    self.pick = match self.pick {
                        None if n > 0 => Some(0),
                        Some(i) if i + 1 < n.min(LIST_ROWS) => Some(i + 1),
                        p => p,
                    };
                }
                KEY_UP if files => self.pick = self.pick.and_then(|i| i.checked_sub(1)),
                '\t' if files => {
                    let to = if self.input.iter().collect::<String>().starts_with("/usb/") { "/disk/" } else { "/usb/" };
                    self.input = to.chars().collect();
                    self.pick = None;
                    self.confirm = None;
                }
                c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && self.input.len() < 200 => {
                    // Find / Replace: the first key replaces the last search. Open / Save as: a `/` first = a whole path.
                    if self.prefilled && (!files || c == '/') {
                        self.input.clear();
                    }
                    self.input.push(c);
                    self.pick = None;
                    self.confirm = None;
                }
                _ => {}
            }
            self.prefilled = false;
            return;
        }
        if k == '\u{1b}' {
            return;
        }
        self.doc().key(k);
    }

    fn click(&mut self, x: usize, y: usize) {
        if self.files() {
            for (i, (_, at)) in PLACES.iter().enumerate() {
                let bx = LIST_X + 10 + i * 110;
                if (bx..bx + 100).contains(&x) && (TOP + 8..TOP + 32).contains(&y) {
                    self.input = at.chars().collect();
                    self.pick = None;
                    self.confirm = None;
                    return;
                }
            }
            if (LIST_X..LIST_X + LIST_W).contains(&x) && y >= LIST_Y && (y - LIST_Y) / LINE_H < self.rows().len().min(LIST_ROWS) {
                self.pick = Some((y - LIST_Y) / LINE_H);
                self.answer();
            }
            return;
        }
        if y < TABS_H {
            let i = x / TAB_W;
            if i < self.docs.len() {
                self.cur = i;
            }
            return;
        }
        if (TOP..PROMPT_Y).contains(&y) && x >= GUTTER {
            let d = self.doc();
            let row = d.top + (y - TOP) / LINE_H;
            if row < d.lines.len() {
                d.row = row;
                d.col = (d.left + (x - GUTTER) / CHAR_W).min(d.lines[row].len());
            }
        }
    }

    /// The file list over the text: the two places (Tab switches), the folder, its rows (Up / Down / click).
    fn draw_files(&self, c: &mut Canvas) {
        let text: String = self.input.iter().collect();
        let (dir, _) = split_input(&text);
        let rows = self.rows();
        let h = LIST_Y - TOP + LIST_ROWS * LINE_H + 40;
        c.fill(LIST_X - 2, TOP - 2, LIST_W + 4, h + 4, CURSOR);
        c.fill(LIST_X, TOP, LIST_W, h, BG);
        for (i, (label, at)) in PLACES.iter().enumerate() {
            let on = dir.starts_with(at);
            let x = LIST_X + 10 + i * 110;
            c.fill(x, TOP + 8, 100, 24, if on { CURSOR } else { TAB_OFF });
            c.text(x + 10, TOP + 12, label, if on { BG } else { TEXT }, 2);
        }
        let shown: String = dir.chars().rev().take((LIST_W - 260) / 6).collect::<Vec<_>>().into_iter().rev().collect();
        c.text(LIST_X + 240, TOP + 16, &shown, DIM, 1);
        let place_missing = PLACES.iter().any(|(_, at)| dir == *at) && cyber_user::stat(dir.trim_end_matches('/')) < 0;
        if rows.is_empty() {
            let why = if place_missing { "(nu e pus / nu exista)" } else { "(nimic aici; scrie un nume nou)" };
            c.text(LIST_X + 14, LIST_Y + 4, why, DIM, 2);
        }
        for (i, (name, folder)) in rows.iter().take(LIST_ROWS).enumerate() {
            let y = LIST_Y + i * LINE_H;
            if self.pick == Some(i) {
                c.fill(LIST_X + 6, y - 2, LIST_W - 12, LINE_H, CURRENT);
                c.fill(LIST_X + 6, y - 2, 4, LINE_H, CURSOR);
            }
            let label: String = if *folder { format!("{}/", name) } else { name.clone() };
            let label: String = label.chars().take((LIST_W - 40) / CHAR_W).collect();
            c.text(LIST_X + 16, y + 2, &label, if *folder { TYPE } else { TEXT }, 2);
        }
        if rows.len() > LIST_ROWS {
            c.text(LIST_X + 16, LIST_Y + LIST_ROWS * LINE_H + 4, &format!("... si inca {} (scrie inceputul numelui)", rows.len() - LIST_ROWS), DIM, 1);
        }
        let help = if self.ask == Ask::SaveAs { "Sus/Jos alege, Enter intra in dosar sau salveaza, Tab stick/disc" } else { "Sus/Jos alege, Enter deschide, Tab stick/disc, Esc renunta" };
        c.text(LIST_X + 16, TOP + h - 16, help, DIM, 1);
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        self.doc().scroll();
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, W, TABS_H, BAR);
        for (i, d) in self.docs.iter().enumerate() {
            let x = i * TAB_W;
            c.fill(x + 1, 2, TAB_W - 2, TABS_H - 2, if i == self.cur { TAB_ON } else { TAB_OFF });
            let mut name: String = d.name().chars().take(20).collect();
            if d.modified {
                name.push_str(" *");
            }
            c.text(x + 8, 9, &name, if i == self.cur { TEXT } else { DIM }, 1);
        }
        let find = if self.ask == Ask::None && self.find.is_empty() { Vec::new() } else { self.find.clone() };
        let d = &self.docs[self.cur];
        c.fill(0, TOP - 6, GUTTER - 4, PROMPT_Y - TOP + 6, GUTTER_BG);
        // The colour state of the lines above the screen (a /* comment or a ``` block that started earlier).
        let mut carry = Carry::default();
        for line in &d.lines[..d.top] {
            carry = colours(line, d.lang, carry).1;
        }
        for (i, line) in d.lines.iter().enumerate().skip(d.top).take(ROWS) {
            let y = TOP + (i - d.top) * LINE_H;
            let (cols, next) = colours(line, d.lang, carry);
            carry = next;
            if i == d.row {
                c.fill(GUTTER - 4, y - 2, W - GUTTER + 4, LINE_H, CURRENT);
            }
            let num = format!("{:>5}", i + 1);
            c.text(0, y + 2, &num, if i == d.row { TEXT } else { GUTTER_FG }, 2);
            if !find.is_empty() {
                let mut k = 0;
                while k + find.len() <= line.len() {
                    if line[k..k + find.len()] == *find {
                        let now = i == d.row && k == d.col;
                        for j in k..k + find.len() {
                            if j >= d.left && j < d.left + COLS {
                                c.fill(GUTTER + (j - d.left) * CHAR_W, y - 1, CHAR_W, LINE_H - 2, if now { FOUND_NOW } else { FOUND });
                            }
                        }
                        k += find.len();
                    } else {
                        k += 1;
                    }
                }
            }
            let mut b = [0u8; 4];
            for (j, ch) in line.iter().enumerate().skip(d.left).take(COLS) {
                c.text(GUTTER + (j - d.left) * CHAR_W, y + 2, ch.encode_utf8(&mut b), cols[j], 2);
            }
            if i == d.row && self.ask == Ask::None {
                c.fill(GUTTER + (d.col - d.left) * CHAR_W, y, 2, LINE_H - 2, CURSOR);
            }
        }
        if self.files() {
            self.draw_files(c);
        }
        if self.ask != Ask::None {
            let label = match self.ask {
                Ask::Find => "Cauta (Enter = urmatorul, Esc):",
                Ask::Replace => "Inlocuieste ce:",
                Ask::ReplaceWith => "cu (Enter = unul, Ctrl+A = toate):",
                Ask::Goto => "Mergi la randul:",
                Ask::Open => "Deschide fisierul:",
                Ask::SaveAs => "Salveaza ca:",
                Ask::None => "",
            };
            c.fill(0, PROMPT_Y, W, STATUS_Y - PROMPT_Y, PROMPT_BG);
            c.text(6, PROMPT_Y + 8, label, DIM, 1);
            let input: String = self.input.iter().collect();
            let x = 6 + label.len() * 6 + 8;
            let shown: String = input.chars().rev().take((W - x - 20) / CHAR_W).collect::<Vec<_>>().into_iter().rev().collect();
            c.text(x, PROMPT_Y + 4, &shown, TEXT, 2);
            c.fill(x + shown.chars().count() * CHAR_W, PROMPT_Y + 2, 2, 18, CURSOR);
        }
        c.fill(0, STATUS_Y, W, H - STATUS_Y, BAR);
        let lang = match d.lang {
            Lang::Rust => "Rust",
            Lang::Markdown => "Markdown",
            Lang::Plain => "text",
        };
        let s = format!(
            "rand {}, col {}  {}  {}   ^S salv ^O desch ^N nou ^T tab ^W inch ^F cauta ^H inloc ^G rand ^Q iese  {}",
            d.row + 1,
            d.col + 1,
            lang,
            if d.path.is_empty() { "(fara nume)" } else { &d.path },
            self.status
        );
        let s: String = s.chars().take(W / 6 - 2).collect();
        c.text(6, STATUS_Y + 5, &s, DIM, 1);
        win.present_all(c);
    }
}

// ---- the file list of Open / Save as (P6-TUF-45, coada #43) ----

/// The folder part of what is typed (up to the last `/`, kept) and the name part after it.
fn split_input(input: &str) -> (&str, &str) {
    match input.rfind('/') {
        Some(i) => (&input[..=i], &input[i + 1..]),
        None => ("/disk/", input),
    }
}

/// The rows of the list for `dir`: `..` (when not at a place's top), then folders, then files, those starting with
/// `prefix` (case ignored); `.cos` and the editor's own `.nou` files are not shown. (name, is a folder)
fn entries(dir: &str, prefix: &str) -> Vec<(String, bool)> {
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = cyber_user::list(dir.trim_end_matches('/'), &mut buf);
    let mut v: Vec<(String, bool)> = Vec::new();
    if n < 0 {
        return v;
    }
    let low = prefix.to_lowercase();
    let text = core::str::from_utf8(&buf[..n as usize]).unwrap_or("");
    for line in text.lines() {
        let (name, folder) = match line.strip_suffix('/') {
            Some(d) => (d, true),
            None => (line, false),
        };
        if name.is_empty() || name == ".cos" || name.ends_with(".nou") || !name.to_lowercase().starts_with(&low) {
            continue;
        }
        v.push((String::from(name), folder));
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    let top = dir.trim_end_matches('/').matches('/').count() <= 1;
    if !top && "..".starts_with(&low) {
        v.insert(0, (String::from(".."), true));
    }
    v
}

/// `dir` + a chosen row: a folder gives the new folder (ending in `/`), a file its full path.
fn apply_row(dir: &str, name: &str, folder: bool) -> String {
    if name == ".." {
        let t = dir.trim_end_matches('/');
        return match t.rfind('/') {
            Some(i) if i > 0 => format!("{}/", &t[..i]),
            _ => String::from(dir),
        };
    }
    if folder {
        format!("{}{}/", dir, name)
    } else {
        format!("{}{}", dir, name)
    }
}

const LIST_ROWS: usize = 14;
const LIST_X: usize = 60;
const LIST_W: usize = W - 120;
const LIST_Y: usize = TOP + 40;
const PLACES: [(&str, &str); 2] = [("Stick", "/usb/"), ("Disc", "/disk/")];

fn count_in(line: &[char], what: &[char]) -> usize {
    if what.is_empty() || line.len() < what.len() {
        return 0;
    }
    let mut n = 0;
    let mut k = 0;
    while k + what.len() <= line.len() {
        if line[k..k + what.len()] == *what {
            n += 1;
            k += what.len();
        } else {
            k += 1;
        }
    }
    n
}

fn main() -> i64 {
    let paths: Vec<String> = cyber_user::args().skip(1).map(|s| s.to_string()).collect();
    let mut e = Editor { docs: Vec::new(), cur: 0, ask: Ask::None, input: Vec::new(), find: Vec::new(), status: String::new(), quit_warned: false, close_warned: false, prefilled: false, pick: None, confirm: None };
    for p in paths.iter().take(MAX_TABS) {
        e.open_path(p);
    }
    if e.docs.is_empty() {
        e.docs.push(Doc::new("", b""));
    }
    e.cur = 0;
    let win = match Window::open("Editor", W, H) {
        Ok(w) => w,
        Err(err) => {
            println!("editor: nu pot deschide fereastra ({})", error_text(err));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    e.draw(&mut c, &win);
    while let Some(ev) = win.wait_event() {
        let go_on = match ev {
            Event::Ctrl(k) => e.ctrl(k),
            Event::Key(k) => {
                e.key(k);
                true
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                e.click(x, y);
                true
            }
            _ => true,
        };
        if !go_on {
            break;
        }
        e.draw(&mut c, &win);
    }
    0
}
