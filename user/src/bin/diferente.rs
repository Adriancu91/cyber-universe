//! File and folder comparison, `diferente` (P6-TUF-63, coada #61 of the TUF lab = O2; the kernel shell keeps its small
//! `compara` for reports): two text files side by side, the changed
//! lines coloured (red = only in the first, green = only in the second, yellow = changed); two folders as a list of
//! what is only on one side, what differs and what is the same, with Enter opening a differing file.
//! `diferente <a> <b>` opens the window (without arguments it asks for the two paths); `diferente --text <a> <b>` writes a
//! unified diff (files) or the list (folders) for the terminal and the agent; exit code 0 = the same, 1 = different,
//! 2 = an error. Binary files (a zero byte in the first 8 KiB) are only said to be the same or different.
//! Window keys: n / p = next / previous difference, Up / Down, Space = a page down, Home / End, Left / Right = sideways,
//! Esc = back to the folder list, then close. The differences come from `diff.rs` (Myers), shared with `git` later.
//! Inspiration (ideas only): the side-by-side compare tools of desktop systems and `diff -u`. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../diff.rs"]
mod diff;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, error_text, open, println, read};
use diff::Op;

cyber_user::entry!(main);
cyber_user::heap_mare!(8 * 1024 * 1024);

const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;
const MAX_DEPTH: usize = 8;

const W: usize = 900;
const H: usize = 600;
const TOP: usize = 50;
const ROW: usize = 14;
const ROWS: usize = (H - TOP - 30) / ROW;
const COL: usize = (W - 12) / 2;

const BG: u32 = 0x00_FF_FF_FF;
const HEAD: u32 = 0x00_E8_EC_F0;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_80_8C_98;
const DEL: u32 = 0x00_FD_DD_DD;
const ADD: u32 = 0x00_DD_F5_DD;
const CHANGE: u32 = 0x00_FF_F2_C8;
const PICK: u32 = 0x00_CF_E3_F7;
const RED: u32 = 0x00_B0_20_20;
const GREEN: u32 = 0x00_1E_80_30;
const AMBER: u32 = 0x00_A0_6A_00;
const FIELD: u32 = 0x00_FF_F4_D6;

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- files and folders ----

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: prea mare pentru comparare ({} octeti, cel mult {})", path, size, MAX_FILE));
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

fn is_dir(path: &str) -> bool {
    cyber_user::stat(path) == cyber_user::E_IS_DIR
}

fn is_binary(data: &[u8]) -> bool {
    data[..data.len().min(8192)].contains(&0)
}

fn lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    if v.last() == Some(&"") {
        v.pop();
    }
    v
}

/// The names in a folder (folders end in `/`), sorted.
fn names(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut v: Vec<String> = String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| !l.is_empty()).map(String::from).collect();
    v.sort();
    v
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    OnlyA,
    OnlyB,
    Differ,
    Same,
}

struct Entry {
    /// The path below both folders (a folder ends in `/`).
    rel: String,
    state: State,
}

fn join(dir: &str, name: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

fn walk(a: &str, b: &str, rel: &str, depth: usize, out: &mut Vec<Entry>) {
    let (na, nb) = (names(&join(a, rel)), names(&join(b, rel)));
    let mut all: Vec<&String> = na.iter().chain(nb.iter()).collect();
    all.sort();
    all.dedup();
    for name in all {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        let path = if rel.is_empty() { name.clone() } else { format!("{}/{}", rel.trim_end_matches('/'), name) };
        let (in_a, in_b) = (na.contains(name), nb.contains(name));
        if !(in_a && in_b) {
            out.push(Entry { rel: path, state: if in_a { State::OnlyA } else { State::OnlyB } });
            continue;
        }
        if name.ends_with('/') {
            if depth < MAX_DEPTH {
                walk(a, b, &path, depth + 1, out);
            }
            continue;
        }
        let same = match (read_file(&join(a, &path)), read_file(&join(b, &path))) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        };
        out.push(Entry { rel: path, state: if same { State::Same } else { State::Differ } });
    }
}

// ---- the terminal ----

fn text_mode(a: &str, b: &str) -> i64 {
    match (is_dir(a), is_dir(b)) {
        (true, true) => {
            let mut entries = Vec::new();
            walk(a, b, "", 0, &mut entries);
            let mut n = [0usize; 4];
            for e in &entries {
                let (i, word) = match e.state {
                    State::OnlyA => (0, "doar in A"),
                    State::OnlyB => (1, "doar in B"),
                    State::Differ => (2, "diferit"),
                    State::Same => (3, ""),
                };
                n[i] += 1;
                if i < 3 {
                    println!("{}: {}", word, e.rel);
                }
            }
            println!("diferente: {} la fel, {} diferite, {} doar in A, {} doar in B", n[3], n[2], n[0], n[1]);
            (n[0] + n[1] + n[2] > 0) as i64
        }
        (false, false) => {
            let (x, y) = match (read_file(a), read_file(b)) {
                (Ok(x), Ok(y)) => (x, y),
                (Err(e), _) | (_, Err(e)) => {
                    println!("diferente: {}", e);
                    return 2;
                }
            };
            if x == y {
                println!("diferente: la fel ({} octeti)", x.len());
                return 0;
            }
            if is_binary(&x) || is_binary(&y) {
                println!("diferente: fisiere binare diferite ({} si {} octeti)", x.len(), y.len());
                return 1;
            }
            let (ta, tb) = (String::from_utf8_lossy(&x), String::from_utf8_lossy(&y));
            let (la, lb) = (lines(&ta), lines(&tb));
            let u = diff::unified(&la, &lb, a, b, 3);
            for l in u.lines() {
                println!("{}", l);
            }
            let (d, ad) = diff::counts(&diff::diff(&la, &lb));
            println!("diferente: {} randuri scoase, {} adaugate", d, ad);
            1
        }
        _ => {
            println!("diferente: {} si {} trebuie sa fie amandoua fisiere sau amandoua dosare", a, b);
            2
        }
    }
}

// ---- the window ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Same,
    Del,
    Add,
    Change,
}

struct Row {
    left: Option<usize>,
    right: Option<usize>,
    kind: Kind,
}

struct FileView {
    a: String,
    b: String,
    la: Vec<String>,
    lb: Vec<String>,
    rows: Vec<Row>,
    /// The rows where a run of changes starts.
    blocks: Vec<usize>,
    top: usize,
    side: usize,
    summary: String,
}

fn file_view(a: &str, b: &str) -> Result<FileView, String> {
    let (x, y) = (read_file(a)?, read_file(b)?);
    let mut v = FileView { a: a.to_string(), b: b.to_string(), la: Vec::new(), lb: Vec::new(), rows: Vec::new(), blocks: Vec::new(), top: 0, side: 0, summary: String::new() };
    if is_binary(&x) || is_binary(&y) {
        v.summary = if x == y { format!("fisiere binare la fel ({} octeti)", x.len()) } else { format!("fisiere binare diferite ({} si {} octeti)", x.len(), y.len()) };
        return Ok(v);
    }
    let (ta, tb) = (String::from_utf8_lossy(&x), String::from_utf8_lossy(&y));
    let (la, lb) = (lines(&ta), lines(&tb));
    let ops = diff::diff(&la, &lb);
    let mut i = 0;
    while i < ops.len() {
        if let Op::Same(x, y) = ops[i] {
            v.rows.push(Row { left: Some(x), right: Some(y), kind: Kind::Same });
            i += 1;
            continue;
        }
        let (mut dels, mut adds) = (Vec::new(), Vec::new());
        while i < ops.len() {
            match ops[i] {
                Op::Del(x) => dels.push(x),
                Op::Add(y) => adds.push(y),
                Op::Same(..) => break,
            }
            i += 1;
        }
        v.blocks.push(v.rows.len());
        for k in 0..dels.len().max(adds.len()) {
            let (l, r) = (dels.get(k).copied(), adds.get(k).copied());
            let kind = match (l, r) {
                (Some(_), Some(_)) => Kind::Change,
                (Some(_), None) => Kind::Del,
                _ => Kind::Add,
            };
            v.rows.push(Row { left: l, right: r, kind });
        }
    }
    let (d, ad) = diff::counts(&ops);
    v.summary = if v.blocks.is_empty() {
        format!("la fel ({} randuri)", la.len())
    } else {
        format!("{} diferente: {} randuri scoase, {} adaugate", v.blocks.len(), d, ad)
    };
    v.la = la.iter().map(|s| s.to_string()).collect();
    v.lb = lb.iter().map(|s| s.to_string()).collect();
    Ok(v)
}

struct FolderView {
    a: String,
    b: String,
    entries: Vec<Entry>,
    pick: usize,
    top: usize,
}

enum Screen {
    Ask { fields: [String; 2], at: usize, error: String },
    Folder(FolderView),
    File(FileView),
}

struct App {
    screen: Screen,
    /// The folder list to go back to from a file.
    parent: Option<FolderView>,
}

impl App {
    fn open(&mut self, a: &str, b: &str) {
        let screen = match (is_dir(a), is_dir(b)) {
            (true, true) => {
                let mut entries = Vec::new();
                walk(a, b, "", 0, &mut entries);
                let differ = entries.iter().filter(|e| e.state != State::Same).count();
                println!("diferente: dosare {} si {}: {} intrari, {} diferente", a, b, entries.len(), differ);
                Screen::Folder(FolderView { a: a.to_string(), b: b.to_string(), entries, pick: 0, top: 0 })
            }
            (false, false) => match file_view(a, b) {
                Ok(v) => {
                    println!("diferente: {} si {}: {}", a, b, v.summary);
                    Screen::File(v)
                }
                Err(e) => Screen::Ask { fields: [a.to_string(), b.to_string()], at: 0, error: e },
            },
            _ => Screen::Ask { fields: [a.to_string(), b.to_string()], at: 0, error: String::from("trebuie doua fisiere sau doua dosare") },
        };
        self.screen = screen;
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        match &mut self.screen {
            Screen::Ask { fields, at, error } => match k {
                '\u{1b}' => return false,
                '\t' | KEY_DOWN | KEY_UP => *at = 1 - *at,
                '\n' => {
                    let (a, b) = (fields[0].trim().to_string(), fields[1].trim().to_string());
                    if a.is_empty() || b.is_empty() {
                        *error = String::from("scrie doua cai");
                    } else {
                        self.open(&a, &b);
                    }
                }
                '\u{8}' => {
                    fields[*at].pop();
                }
                c if !c.is_control() && (c as u32) < 0xF700 => fields[*at].push(c),
                _ => {}
            },
            Screen::Folder(f) => {
                let n = f.entries.len();
                match k {
                    '\u{1b}' => return false,
                    KEY_UP => f.pick = f.pick.saturating_sub(1),
                    KEY_DOWN => f.pick = (f.pick + 1).min(n.saturating_sub(1)),
                    KEY_HOME => f.pick = 0,
                    KEY_END => f.pick = n.saturating_sub(1),
                    'n' => {
                        if let Some(i) = (f.pick + 1..n).find(|&i| f.entries[i].state != State::Same) {
                            f.pick = i;
                        }
                    }
                    'p' => {
                        if let Some(i) = (0..f.pick).rev().find(|&i| f.entries[i].state != State::Same) {
                            f.pick = i;
                        }
                    }
                    '\n' => {
                        if let Some(e) = f.entries.get(f.pick).filter(|e| matches!(e.state, State::Differ | State::Same) && !e.rel.ends_with('/')) {
                            let (a, b) = (join(&f.a, &e.rel), join(&f.b, &e.rel));
                            match file_view(&a, &b) {
                                Ok(v) => {
                                    println!("diferente: {}: {}", e.rel, v.summary);
                                    let Screen::Folder(folder) = core::mem::replace(&mut self.screen, Screen::File(v)) else { unreachable!() };
                                    self.parent = Some(folder);
                                }
                                Err(err) => println!("diferente: {}", err),
                            }
                        }
                    }
                    _ => {}
                }
                keep_in_view(&mut self.screen);
            }
            Screen::File(v) => {
                let max_top = v.rows.len().saturating_sub(ROWS);
                match k {
                    '\u{1b}' | '\u{8}' => {
                        match self.parent.take() {
                            Some(folder) => self.screen = Screen::Folder(folder),
                            None if k == '\u{1b}' => return false,
                            None => {}
                        }
                        return true;
                    }
                    KEY_UP => v.top = v.top.saturating_sub(1),
                    KEY_DOWN => v.top = (v.top + 1).min(max_top),
                    ' ' => v.top = (v.top + ROWS - 2).min(max_top),
                    KEY_HOME => v.top = 0,
                    KEY_END => v.top = max_top,
                    KEY_LEFT => v.side = v.side.saturating_sub(20),
                    KEY_RIGHT => v.side += 20,
                    'n' => {
                        if let Some(&r) = v.blocks.iter().find(|&&r| r > v.top + 3) {
                            v.top = r.saturating_sub(3).min(max_top);
                            println!("diferente: diferenta de la randul {}", r + 1);
                        }
                    }
                    'p' => {
                        if let Some(&r) = v.blocks.iter().rev().find(|&&r| r + 3 < v.top) {
                            v.top = r.saturating_sub(3).min(max_top);
                            println!("diferente: diferenta de la randul {}", r + 1);
                        }
                    }
                    _ => {}
                }
            }
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        match &self.screen {
            Screen::Ask { fields, at, error } => {
                c.text(20, 20, "Compara doua fisiere sau doua dosare", TEXT, 2);
                for (i, label) in ["Primul (A)", "Al doilea (B)"].iter().enumerate() {
                    let y = 70 + i * 60;
                    c.text(20, y, label, DIM, 1);
                    c.fill(20, y + 12, W - 40, 26, if i == *at { FIELD } else { HEAD });
                    let mut t = fields[i].clone();
                    if i == *at {
                        t.push('_');
                    }
                    c.text(26, y + 20, &t, TEXT, 1);
                }
                c.text(20, 200, "Tab = celalalt camp, Enter = compara, Esc = inchide", DIM, 1);
                c.text(20, 220, error, RED, 1);
            }
            Screen::Folder(f) => {
                c.fill(0, 0, W, TOP - 6, HEAD);
                c.text(8, 8, &format!("A: {}", f.a), TEXT, 1);
                c.text(8, 22, &format!("B: {}", f.b), TEXT, 1);
                let count = |s: State| f.entries.iter().filter(|e| e.state == s).count();
                c.text(W / 2, 8, &format!("{} diferite, {} doar in A, {} doar in B, {} la fel", count(State::Differ), count(State::OnlyA), count(State::OnlyB), count(State::Same)), TEXT, 1);
                for (row, e) in f.entries.iter().enumerate().skip(f.top).take(ROWS) {
                    let y = TOP + (row - f.top) * ROW;
                    if row == f.pick {
                        c.fill(0, y, W, ROW, PICK);
                    }
                    let (word, color) = match e.state {
                        State::OnlyA => ("doar in A", RED),
                        State::OnlyB => ("doar in B", GREEN),
                        State::Differ => ("diferit", AMBER),
                        State::Same => ("la fel", DIM),
                    };
                    c.text(8, y + 3, word, color, 1);
                    c.text(80, y + 3, &e.rel, if e.state == State::Same { DIM } else { TEXT }, 1);
                }
                c.text(8, H - 18, "Sus / Jos = alege, n / p = urmatoarea / precedenta diferenta, Enter = deschide fisierul, Esc = inchide", DIM, 1);
            }
            Screen::File(v) => {
                c.fill(0, 0, W, TOP - 6, HEAD);
                c.text(8, 8, &format!("A: {}", v.a), RED, 1);
                c.text(COL + 12, 8, &format!("B: {}", v.b), GREEN, 1);
                c.text(8, 24, &v.summary, TEXT, 1);
                let chars = (COL - 44) / 6;
                for (i, r) in v.rows.iter().enumerate().skip(v.top).take(ROWS) {
                    let y = TOP + (i - v.top) * ROW;
                    let bg = match r.kind {
                        Kind::Same => BG,
                        Kind::Del => DEL,
                        Kind::Add => ADD,
                        Kind::Change => CHANGE,
                    };
                    for (x0, n, lines) in [(0usize, r.left, &v.la), (COL + 12, r.right, &v.lb)] {
                        if let Some(n) = n {
                            if bg != BG {
                                c.fill(x0, y, COL, ROW, bg);
                            }
                            c.text(x0 + 4, y + 3, &format!("{:>5}", n + 1), DIM, 1);
                            let line: String = lines[n].chars().skip(v.side).take(chars).collect();
                            c.text(x0 + 40, y + 3, &line, TEXT, 1);
                        } else if bg != BG {
                            c.fill(x0, y, COL, ROW, 0x00_F0_F0_F0);
                        }
                    }
                }
                c.fill(COL + 5, TOP, 2, ROWS * ROW, HEAD);
                let back = if self.parent.is_some() { "Esc = inapoi la dosare" } else { "Esc = inchide" };
                c.text(8, H - 18, &format!("n / p = diferenta urmatoare / precedenta, Sus / Jos / Spatiu, Stanga / Dreapta = lateral, {}", back), DIM, 1);
            }
        }
        win.present_all(c);
    }
}

/// Keeps the chosen folder row on screen.
fn keep_in_view(screen: &mut Screen) {
    if let Screen::Folder(f) = screen {
        if f.pick < f.top {
            f.top = f.pick;
        } else if f.pick >= f.top + ROWS {
            f.top = f.pick + 1 - ROWS;
        }
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.first() == Some(&"--text") {
        return match (args.get(1), args.get(2)) {
            (Some(a), Some(b)) => text_mode(a, b),
            _ => {
                println!("diferente: folosire: diferente --text <a> <b>");
                2
            }
        };
    }
    let win = match Window::open("Diferente", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("diferente: nu pot deschide fereastra ({})", error_text(e));
            return 2;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { screen: Screen::Ask { fields: [String::new(), String::new()], at: 0, error: String::new() }, parent: None };
    if let (Some(a), Some(b)) = (args.first(), args.get(1)) {
        app.open(a, b);
    }
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => app.key(k),
            _ => true,
        };
        if !go_on {
            break;
        }
        app.draw(&mut c, &win);
    }
    println!("diferente: inchis");
    0
}
