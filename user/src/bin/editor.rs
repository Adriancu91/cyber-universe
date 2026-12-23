//! Text editor (P4 first; P6-TUF-20 = coada #18 of the TUF lab: tabs, line numbers, find / replace, colours for Rust and
//! Markdown). `editor [file...]` opens each file in a tab (a missing file is a new one). Keys: arrows, Home, End,
//! Backspace, Delete; Ctrl+S save (asks a name for a new file), Ctrl+O open, Ctrl+N new tab, Ctrl+T next tab (or a
//! click on the tab), Ctrl+W close the tab, Ctrl+F find (Enter = next), Ctrl+H replace (Enter = the next one, Ctrl+A =
//! all), Ctrl+G go to a line, Ctrl+R Kronos summarises the saved file (P6-TUF-65), Ctrl+C copies the current line
//! and Ctrl+V pastes the system's copy memory at the cursor (P6-462, PLAN-OS 2.7 b), Ctrl+Q quit (twice when something is not saved). Files are UTF-8, at most 1 MiB.
//! P6-TUF-45 (coada #43): Open and Save as show the folder's files (Tab = stick / disc, Up / Down / click, the typed
//! start of a name picks the row, Enter goes into a folder); saving over a file puts its version from before this
//! editor touched it in `<stick or disc>/.cos/editor/<date-time>/...`; Save as onto another existing file asks twice.
//! P6-TUF-94 (coada #5, PLAN 4.2): colours for Python too; Ctrl+B the project's file tree, Ctrl+E search in every file of
//! the project (Enter opens the file at that line), Ctrl+D the changes against the saved file (removed / added lines).
//! P6-TUF-119 (PLAN 4.2, lot 2): Ctrl+Z / Ctrl+Y undo / redo (a word at a time), a selection (Ctrl+K starts it at the
//! cursor, Ctrl+A all) that Ctrl+C / Ctrl+X / Ctrl+V and typing act on, Tab / Ctrl+U move the selected lines, Enter keeps
//! the indent (4 more after an opening bracket), the pair of the bracket at the cursor is shown, colours for TOML / JSON.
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
const SELECTED: u32 = 0x00_C8_DC_F8;
const PAIR: u32 = 0x00_B8_E8_C0;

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
    Python,
    Toml,
    Json,
}

fn lang_of(path: &str) -> Lang {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".rs") {
        Lang::Rust
    } else if p.ends_with(".md") || p.ends_with(".markdown") {
        Lang::Markdown
    } else if p.ends_with(".py") || p.ends_with(".pyw") {
        Lang::Python
    } else if p.ends_with(".toml") || p.ends_with("cargo.lock") {
        Lang::Toml
    } else if p.ends_with(".json") {
        Lang::Json
    } else {
        Lang::Plain
    }
}

const RUST_WORDS: [&str; 38] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
];

const PYTHON_WORDS: [&str; 38] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def", "del", "elif", "else",
    "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "match", "nonlocal", "not", "or", "pass", "raise",
    "return", "self", "try", "while", "with", "yield",
];
/// Letters that may stand right before a Python string (r"..", b'..', f"..", rb"..").
const PYTHON_PREFIXES: [&str; 8] = ["r", "b", "f", "u", "rb", "br", "fr", "rf"];

/// What carries from one line to the next: inside a /* */ comment (Rust), inside a ``` block (Markdown), inside a
/// triple-quoted string (Python; `quote` is its quote character).
#[derive(Clone, Copy, Default)]
struct Carry {
    open: bool,
    quote: char,
}

/// The colour of each character of `line`, and the state for the next line.
fn colours(line: &[char], lang: Lang, carry: Carry) -> (Vec<u32>, Carry) {
    let mut out = alloc::vec![TEXT; line.len()];
    match lang {
        Lang::Plain => (out, carry),
        Lang::Rust => rust_colours(line, &mut out, carry),
        Lang::Markdown => markdown_colours(line, &mut out, carry),
        Lang::Python => python_colours(line, &mut out, carry),
        Lang::Toml | Lang::Json => data_colours(line, &mut out, carry, lang == Lang::Toml),
    }
}

/// TOML and JSON (P6-TUF-119): strings (a TOML `"""` / `'''` string may go on over many lines), the names before
/// `=` (TOML) or the string names before `:` (JSON), `[tables]`, numbers and dates, true / false / null, `#` comments.
fn data_colours(l: &[char], out: &mut [u32], mut carry: Carry, toml: bool) -> (Vec<u32>, Carry) {
    let n = l.len();
    let first = l.iter().position(|c| !c.is_whitespace()).unwrap_or(n);
    if toml && !carry.open && l.get(first) == Some(&'[') {
        let end = l.iter().rposition(|&c| c == ']').map_or(n, |e| e + 1);
        out[first..end].fill(TYPE);
        if let Some(h) = l[end..].iter().position(|&c| c == '#') {
            out[end + h..].fill(COMMENT);
        }
        return (out.to_vec(), carry);
    }
    // TOML: everything before the first `=` outside a string is the name.
    let eq = if toml && !carry.open { l.iter().position(|&c| c == '=' || c == '"' || c == '\'' || c == '#').filter(|&k| l[k] == '=') } else { None };
    if let Some(e) = eq {
        out[first.min(e)..e].fill(KEYWORD);
    }
    let mut i = eq.map_or(0, |e| e + 1);
    while i < n {
        if carry.open {
            let q = carry.quote;
            let start = i;
            while i < n {
                if l[i] == '\\' && q == '"' {
                    i += 2;
                    continue;
                }
                if l[i] == q && l.get(i + 1) == Some(&q) && l.get(i + 2) == Some(&q) {
                    i += 3;
                    carry.open = false;
                    break;
                }
                i += 1;
            }
            let end = i.min(n);
            out[start..end].fill(STRING);
            i = end;
            continue;
        }
        let c = l[i];
        if toml && c == '#' {
            out[i..].fill(COMMENT);
            break;
        }
        if c == '"' || toml && c == '\'' {
            let start = i;
            if toml && l.get(i + 1) == Some(&c) && l.get(i + 2) == Some(&c) {
                carry.open = true;
                carry.quote = c;
                out[i..i + 3].fill(STRING);
                i += 3;
                continue;
            }
            i += 1;
            while i < n && l[i] != c {
                i += if l[i] == '\\' && c == '"' { 2 } else { 1 };
            }
            let end = (i + 1).min(n);
            // JSON: a string followed by `:` is a name.
            let name = !toml && l[end..].iter().find(|x| !x.is_whitespace()) == Some(&':');
            out[start..end].fill(if name { KEYWORD } else { STRING });
            i = end;
            continue;
        }
        if c.is_ascii_digit() || (c == '-' || c == '+') && l.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < n && (l[i].is_ascii_alphanumeric() || matches!(l[i], '_' | '.' | '-' | ':' | '+')) {
                i += 1;
            }
            out[start..i].fill(NUMBER);
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < n && l[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let word: String = l[start..i].iter().collect();
            if matches!(word.as_str(), "true" | "false" | "null" | "inf" | "nan") {
                out[start..i].fill(MACRO);
            }
            continue;
        }
        i += 1;
    }
    (out.to_vec(), carry)
}

/// Python (P6-TUF-94): `#` comments, strings with one or three quotes (three may go on over many lines), numbers,
/// the keywords, decorators (`@name` at the start of a line), the name after `def` / `class`, and capitalised names.
fn python_colours(l: &[char], out: &mut [u32], mut carry: Carry) -> (Vec<u32>, Carry) {
    let n = l.len();
    let mut i = 0;
    let mut named = false;
    while i < n {
        if carry.open {
            let q = carry.quote;
            let start = i;
            while i < n {
                if l[i] == '\\' {
                    i += 2;
                    continue;
                }
                if l[i] == q && l.get(i + 1) == Some(&q) && l.get(i + 2) == Some(&q) {
                    i += 3;
                    carry.open = false;
                    break;
                }
                i += 1;
            }
            let end = i.min(n);
            out[start..end].fill(STRING);
            i = end;
            continue;
        }
        let c = l[i];
        if c == '#' {
            out[i..].fill(COMMENT);
            break;
        }
        if c == '"' || c == '\'' {
            let start = i;
            if l.get(i + 1) == Some(&c) && l.get(i + 2) == Some(&c) {
                carry.open = true;
                carry.quote = c;
                out[i..i + 3].fill(STRING);
                i += 3;
                continue;
            }
            i += 1;
            while i < n && l[i] != c {
                i += if l[i] == '\\' { 2 } else { 1 };
            }
            let end = (i + 1).min(n);
            out[start..end].fill(STRING);
            i = end;
            continue;
        }
        if c == '@' && l[..i].iter().all(|x| x.is_whitespace()) && l.get(i + 1).is_some_and(|d| d.is_alphabetic() || *d == '_') {
            let start = i;
            i += 1;
            while i < n && (l[i].is_alphanumeric() || l[i] == '_' || l[i] == '.') {
                i += 1;
            }
            out[start..i].fill(MACRO);
            continue;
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
            let lower = word.to_ascii_lowercase();
            let colour = if matches!(l.get(i), Some('"') | Some('\'')) && PYTHON_PREFIXES.contains(&lower.as_str()) {
                STRING
            } else if PYTHON_WORDS.contains(&word.as_str()) {
                KEYWORD
            } else if named || c.is_uppercase() {
                TYPE
            } else {
                TEXT
            };
            named = word == "def" || word == "class";
            out[start..i].fill(colour);
            continue;
        }
        i += 1;
    }
    (out.to_vec(), carry)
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

/// A place in the text: (line, column), both from 0.
type Pos = (usize, usize);

/// What one change did (P6-TUF-119): at `at`, `removed` was taken out and `inserted` put in (lines joined by '\n').
/// Changes with the same `group` are undone together (a replace-all, an indent of many lines); `kind` lets the next
/// typed letter or Backspace join the change before it, so Ctrl+Z takes back a word, not a letter.
struct Change {
    at: Pos,
    removed: Vec<char>,
    inserted: Vec<char>,
    /// The cursor before the change (where Ctrl+Z puts it back).
    before: Pos,
    group: u64,
    kind: Kind,
    /// Its number: the file is unchanged when the last change applied is the one it was saved after.
    id: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Type,
    Back,
    Del,
    Other,
}

/// At most this many changes are kept for Ctrl+Z, and this many characters in all of them.
const UNDO_MAX: usize = 1000;
const UNDO_CHARS: usize = 2 * 1024 * 1024;
/// How far (in lines) the pair of a bracket is looked for.
const PAIR_LINES: usize = 2000;
const INDENT: usize = 4;

/// Where the cursor ends after `text` is put at `at`.
fn pos_after(at: Pos, text: &[char]) -> Pos {
    match text.iter().rposition(|&c| c == '\n') {
        Some(i) => (at.0 + text.iter().filter(|&&c| c == '\n').count(), text.len() - i - 1),
        None => (at.0, at.1 + text.len()),
    }
}

fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{')
}

fn pair_of(c: char) -> Option<char> {
    Some(match c {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        ')' => '(',
        ']' => '[',
        '}' => '{',
        _ => return None,
    })
}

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
    /// P6-TUF-119: the other end of the selection (Ctrl+K starts it at the cursor, Ctrl+A takes all the text).
    mark: Option<Pos>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// The number of the last change applied when the file was saved (0 = none since it was opened).
    saved: u64,
    next_id: u64,
    group: u64,
    /// Between `begin_group` and `end_group`: every edit goes in the same group.
    in_group: bool,
    /// A letter typed now may join the change before it (false after a move of the cursor or another key).
    joinable: bool,
}

impl Doc {
    fn new(path: &str, data: &[u8]) -> Doc {
        let text = String::from_utf8_lossy(data);
        let mut lines: Vec<Vec<char>> = text.split('\n').map(|l| l.chars().collect()).collect();
        if lines.is_empty() {
            lines.push(Vec::new());
        }
        Doc {
            path: path.to_string(),
            lines,
            row: 0,
            col: 0,
            top: 0,
            left: 0,
            modified: false,
            lang: lang_of(path),
            trashed: false,
            mark: None,
            undo: Vec::new(),
            redo: Vec::new(),
            saved: 0,
            next_id: 1,
            group: 0,
            in_group: false,
            joinable: false,
        }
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

    fn cursor(&self) -> Pos {
        (self.row, self.col)
    }

    fn set_cursor(&mut self, p: Pos) {
        self.row = p.0.min(self.lines.len() - 1);
        self.col = p.1.min(self.lines[self.row].len());
    }

    /// The selection, start first; None when there is none (or it is empty).
    fn selection(&self) -> Option<(Pos, Pos)> {
        let m = self.mark?;
        let c = self.cursor();
        match m.cmp(&c) {
            core::cmp::Ordering::Less => Some((m, c)),
            core::cmp::Ordering::Greater => Some((c, m)),
            core::cmp::Ordering::Equal => None,
        }
    }

    fn text(&self, a: Pos, b: Pos) -> Vec<char> {
        if a.0 == b.0 {
            return self.lines[a.0][a.1..b.1].to_vec();
        }
        let mut t = self.lines[a.0][a.1..].to_vec();
        for l in &self.lines[a.0 + 1..b.0] {
            t.push('\n');
            t.extend_from_slice(l);
        }
        t.push('\n');
        t.extend_from_slice(&self.lines[b.0][..b.1]);
        t
    }

    /// Puts `text` in place of a..b (a <= b); the place right after it.
    fn put(&mut self, a: Pos, b: Pos, text: &[char]) -> Pos {
        if a.0 == b.0 && !text.contains(&'\n') {
            self.lines[a.0].splice(a.1..b.1, text.iter().copied());
            return (a.0, a.1 + text.len());
        }
        let tail = self.lines[b.0].split_off(b.1);
        let mut fresh: Vec<Vec<char>> = Vec::new();
        let mut cur: Vec<char> = self.lines[a.0][..a.1].to_vec();
        for &c in text {
            if c == '\n' {
                fresh.push(core::mem::take(&mut cur));
            } else {
                cur.push(c);
            }
        }
        let end = (a.0 + fresh.len(), cur.len());
        cur.extend(tail);
        fresh.push(cur);
        self.lines.splice(a.0..=b.0, fresh);
        end
    }

    /// The one way the text changes: a..b becomes `text`, kept for Ctrl+Z; the cursor goes after it.
    fn edit(&mut self, a: Pos, b: Pos, text: &[char], kind: Kind) {
        let before = self.cursor();
        let removed = self.text(a, b);
        let end = self.put(a, b, text);
        self.redo.clear();
        let join = self.joinable && self.undo.last().is_some_and(|last| {
            last.kind == kind
                && match kind {
                    // A letter right after the ones typed before; a space starts a new word.
                    Kind::Type => removed.is_empty() && pos_after(last.at, &last.inserted) == a && !(text == [' '] && last.inserted.last() != Some(&' ')),
                    // Backspace right before what the last ones took.
                    Kind::Back => text.is_empty() && b == last.at,
                    Kind::Del => text.is_empty() && a == last.at,
                    Kind::Other => false,
                }
        });
        if join {
            let id = self.next_id;
            self.next_id += 1;
            let last = self.undo.last_mut().unwrap();
            match kind {
                Kind::Type => last.inserted.extend_from_slice(text),
                Kind::Back => {
                    let mut r = removed;
                    r.extend_from_slice(&last.removed);
                    last.removed = r;
                    last.at = a;
                }
                _ => last.removed.extend_from_slice(&removed),
            }
            last.id = id;
        } else {
            let id = self.next_id;
            self.next_id += 1;
            if !self.in_group {
                self.group += 1;
            }
            self.undo.push(Change { at: a, removed, inserted: text.to_vec(), before, group: self.group, kind, id });
            self.trim_undo();
        }
        self.joinable = kind != Kind::Other;
        self.set_cursor(end);
        self.update_modified();
    }

    /// Several edits undone as one (replace all, indenting many lines): `edit` calls between `begin` and the next key.
    fn begin_group(&mut self) {
        self.group += 1;
        self.in_group = true;
        self.joinable = false;
    }

    fn end_group(&mut self) {
        self.in_group = false;
        self.joinable = false;
    }

    fn trim_undo(&mut self) {
        let mut chars: usize = self.undo.iter().map(|c| c.removed.len() + c.inserted.len()).sum();
        while self.undo.len() > 1 && (self.undo.len() > UNDO_MAX || chars > UNDO_CHARS) {
            let g = self.undo[0].group;
            while self.undo.len() > 1 && self.undo[0].group == g {
                let c = self.undo.remove(0);
                chars -= c.removed.len() + c.inserted.len();
            }
        }
    }

    fn update_modified(&mut self) {
        self.modified = self.undo.last().map_or(0, |c| c.id) != self.saved;
    }

    /// The file was just saved: the text now is what is on the disk.
    fn mark_saved(&mut self) {
        self.saved = self.undo.last().map_or(0, |c| c.id);
        self.joinable = false;
        self.modified = false;
    }

    /// Ctrl+Z: takes back the last group of changes. How many changes it took back.
    fn undo(&mut self) -> usize {
        let Some(g) = self.undo.last().map(|c| c.group) else {
            return 0;
        };
        let mut n = 0;
        while self.undo.last().is_some_and(|c| c.group == g) {
            let c = self.undo.pop().unwrap();
            let end = pos_after(c.at, &c.inserted);
            self.put(c.at, end, &c.removed);
            self.set_cursor(c.before);
            self.redo.push(c);
            n += 1;
        }
        self.mark = None;
        self.joinable = false;
        self.update_modified();
        n
    }

    /// Ctrl+Y: does again what Ctrl+Z took back.
    fn redo(&mut self) -> usize {
        let Some(g) = self.redo.last().map(|c| c.group) else {
            return 0;
        };
        let mut n = 0;
        while self.redo.last().is_some_and(|c| c.group == g) {
            let c = self.redo.pop().unwrap();
            let end = pos_after(c.at, &c.removed);
            let after = self.put(c.at, end, &c.inserted);
            self.set_cursor(after);
            self.undo.push(c);
            n += 1;
        }
        self.mark = None;
        self.joinable = false;
        self.update_modified();
        n
    }

    /// Removes the selection (one change); false when there was none.
    fn cut_selection(&mut self) -> bool {
        match self.selection() {
            Some((a, b)) => {
                self.edit(a, b, &[], Kind::Other);
                self.mark = None;
                true
            }
            None => {
                self.mark = None;
                false
            }
        }
    }

    /// The spaces at the start of line `r`.
    fn indent_of(&self, r: usize) -> usize {
        self.lines[r].iter().take_while(|&&c| c == ' ').count()
    }

    /// Enter: the new line starts with the spaces of this one, 4 more after an opening bracket (and after `:` in
    /// Python); between `{` and `}` the closing one goes on a line of its own.
    fn newline(&mut self) {
        let (r, c) = self.cursor();
        let line = &self.lines[r];
        let base = self.indent_of(r).min(c);
        let before = line[..c].iter().rev().find(|ch| !ch.is_whitespace()).copied();
        let after = line[c..].iter().find(|ch| !ch.is_whitespace()).copied();
        let deeper = self.lang != Lang::Markdown && before.is_some_and(|b| is_open(b) || b == ':' && self.lang == Lang::Python);
        // The spaces right after the cursor go (the new line gets its own).
        let skip = line[c..].iter().take_while(|&&ch| ch == ' ').count();
        let mut text = alloc::vec!['\n'];
        text.extend(core::iter::repeat(' ').take(base + if deeper { INDENT } else { 0 }));
        let split = deeper && before.and_then(pair_of) == after && after.is_some();
        let land = pos_after((r, c), &text);
        if split {
            text.push('\n');
            text.extend(core::iter::repeat(' ').take(base));
        }
        self.edit((r, c), (r, c + skip), &text, Kind::Other);
        self.set_cursor(land);
    }

    /// A closing bracket typed on a line of only spaces goes back 4 spaces.
    fn close_bracket(&mut self, ch: char) -> bool {
        let (r, c) = self.cursor();
        if self.lang == Lang::Markdown || c < INDENT || !self.lines[r][..c].iter().all(|&x| x == ' ') {
            return false;
        }
        let want = self.pair_line(r).map_or(c - INDENT, |p| self.indent_of(p)).min(c);
        self.edit((r, want), (r, c), &[ch], Kind::Other);
        true
    }

    /// The line of the bracket that a closing one typed at the start of line `r` would close.
    fn pair_line(&self, r: usize) -> Option<usize> {
        let mut depth = 0i32;
        for k in (r.saturating_sub(PAIR_LINES)..r).rev() {
            for &ch in self.lines[k].iter().rev() {
                if matches!(ch, ')' | ']' | '}') {
                    depth += 1;
                } else if is_open(ch) {
                    if depth == 0 {
                        return Some(k);
                    }
                    depth -= 1;
                }
            }
        }
        None
    }

    /// The bracket at the cursor (or right before it) and its pair: both places.
    fn bracket_pair(&self) -> Option<(Pos, Pos)> {
        let (r, c) = self.cursor();
        let line = &self.lines[r];
        let at = [c, c.wrapping_sub(1)].into_iter().find(|&k| k < line.len() && pair_of(line[k]).is_some())?;
        let ch = line[at];
        let want = pair_of(ch)?;
        let mut depth = 0usize;
        if is_open(ch) {
            for k in r..self.lines.len().min(r + PAIR_LINES) {
                let from = if k == r { at + 1 } else { 0 };
                for (j, &x) in self.lines[k].iter().enumerate().skip(from) {
                    if x == ch {
                        depth += 1;
                    } else if x == want {
                        if depth == 0 {
                            return Some(((r, at), (k, j)));
                        }
                        depth -= 1;
                    }
                }
            }
        } else {
            for k in (r.saturating_sub(PAIR_LINES)..=r).rev() {
                let upto = if k == r { at } else { self.lines[k].len() };
                for j in (0..upto).rev() {
                    let x = self.lines[k][j];
                    if x == ch {
                        depth += 1;
                    } else if x == want {
                        if depth == 0 {
                            return Some(((r, at), (k, j)));
                        }
                        depth -= 1;
                    }
                }
            }
        }
        None
    }

    /// Tab with a selection / Ctrl+U: 4 spaces more (or fewer) at the start of each selected line (else this line).
    fn shift_lines(&mut self, more: bool) -> usize {
        let (a, b) = self.selection().unwrap_or((self.cursor(), self.cursor()));
        let last = if b.0 > a.0 && b.1 == 0 { b.0 - 1 } else { b.0 };
        let (mark, cur) = (self.mark, self.cursor());
        self.begin_group();
        let mut n = 0;
        for r in a.0..=last {
            if more {
                if self.lines[r].is_empty() {
                    continue;
                }
                self.edit((r, 0), (r, 0), &[' '; INDENT], Kind::Other);
            } else {
                let k = self.indent_of(r).min(INDENT);
                if k == 0 {
                    continue;
                }
                self.edit((r, 0), (r, k), &[], Kind::Other);
            }
            n += 1;
        }
        self.end_group();
        // The selection stays on the same lines.
        let fix = |p: Pos, d: &Doc| {
            if p.1 == 0 || p.0 < a.0 || p.0 > last {
                return p;
            }
            (p.0, if more { p.1 + INDENT } else { p.1.saturating_sub(INDENT) }.min(d.lines[p.0].len()))
        };
        self.mark = mark.map(|m| fix(m, self));
        let c = fix(cur, self);
        self.set_cursor(c);
        n
    }

    fn key(&mut self, k: char) {
        let len = self.lines[self.row].len();
        let typing = matches!(k, '\u{8}' | KEY_DELETE | '\t' | '\n') || !k.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&k);
        if !typing {
            self.joinable = false;
        }
        // Typing over a selection replaces it; Backspace / Delete remove it.
        if typing && self.selection().is_some() {
            if k == '\t' {
                self.shift_lines(true);
                return;
            }
            self.cut_selection();
            if matches!(k, '\u{8}' | KEY_DELETE) {
                return;
            }
        } else if typing {
            self.mark = None;
        }
        let (r, c) = self.cursor();
        match k {
            '\u{8}' => {
                if c > 0 {
                    // In the spaces at the start of a line Backspace goes back to the previous stop of 4.
                    let k = if self.lines[r][..c].iter().all(|&x| x == ' ') { (c - 1) % INDENT + 1 } else { 1 };
                    self.edit((r, c - k), (r, c), &[], Kind::Back);
                } else if r > 0 {
                    let up = self.lines[r - 1].len();
                    self.edit((r - 1, up), (r, 0), &[], Kind::Back);
                }
            }
            KEY_DELETE => {
                if c < len {
                    self.edit((r, c), (r, c + 1), &[], Kind::Del);
                } else if r + 1 < self.lines.len() {
                    self.edit((r, c), (r + 1, 0), &[], Kind::Del);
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
            KEY_HOME => {
                // The first press goes to the first letter, the second to the very start.
                let first = self.indent_of(r);
                self.col = if c == first { 0 } else { first };
            }
            KEY_END => self.col = len,
            '\t' => {
                let n = INDENT - c % INDENT;
                self.edit((r, c), (r, c), &[' '; INDENT][..n], Kind::Type);
            }
            '\n' => self.newline(),
            ch if !ch.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&ch) => {
                if !(matches!(ch, ')' | ']' | '}') && self.close_bracket(ch)) {
                    self.edit((r, c), (r, c), &[ch], Kind::Type);
                }
            }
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
    /// P6-TUF-94: the project's file tree (Ctrl+B), the project search (Ctrl+E: the text, then the results), the
    /// changes against the saved file (Ctrl+D).
    Tree,
    ProjectFind,
    Results,
    Diff,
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
    /// The project of the current file (its folder, or the nearest folder above with a project marker).
    root: String,
    tree: Vec<TreeRow>,
    hits: Vec<Hit>,
    /// What the project search looked for, and in how many files.
    hits_of: (Vec<char>, usize),
    diff: Vec<DiffRow>,
    /// The chosen row of the tree / results / changes, and the first one shown.
    sel: usize,
    sel_top: usize,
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
                self.doc().mark_saved();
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
        self.prefilled = matches!(ask, Ask::Find | Ask::Replace | Ask::ProjectFind | Ask::Open | Ask::SaveAs) && !prefill.is_empty();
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
        d.edit((r, c), (r, c + what.len()), &with, Kind::Other);
        self.status = String::from("inlocuit 1 (Enter = urmatorul, Ctrl+A = toate)");
    }

    fn replace_all(&mut self) {
        let (what, with) = (self.find.clone(), self.input.clone());
        if what.is_empty() {
            return;
        }
        let mut count = 0;
        let d = self.doc();
        let here = d.cursor();
        d.begin_group();
        for r in 0..d.lines.len() {
            let mut c = 0;
            while c + what.len() <= d.lines[r].len() {
                if d.lines[r][c..c + what.len()] == *what {
                    d.edit((r, c), (r, c + what.len()), &with, Kind::Other);
                    c += with.len();
                    count += 1;
                } else {
                    c += 1;
                }
            }
        }
        d.end_group();
        d.set_cursor(here);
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
            Ask::ProjectFind => {
                if self.input.is_empty() {
                    self.status = String::from("scrie ce cauti");
                    return;
                }
                self.find = self.input.clone();
                self.project_search();
            }
            Ask::Tree | Ask::Results | Ask::Diff | Ask::None => {}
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
            'b' => self.open_tree(),
            'e' => {
                let prefill: String = self.find.iter().collect();
                self.root = project_root(&self.doc().path.clone(), &self.here());
                self.start(Ask::ProjectFind, &prefill);
            }
            'd' => self.show_diff(),
            // P6-462 (PLAN-OS 2.7 b): the system's copy memory (also read / filled by the remote control). P6-TUF-119:
            // Ctrl+C / Ctrl+X take the selection when there is one, else the whole current line.
            'c' | 'x' => {
                let cut = k == 'x';
                let d = self.doc();
                let (text, what) = match d.selection() {
                    Some((a, b)) => (d.text(a, b), None),
                    None => {
                        let mut l = d.lines[d.row].clone();
                        l.push('\n');
                        (l, Some(d.row))
                    }
                };
                let s: String = text.iter().collect();
                let r = cyber_user::clip_set(&s);
                self.status = if r < 0 {
                    format!("copierea refuzata: {}", error_text(r))
                } else {
                    let d = self.doc();
                    if cut {
                        match what {
                            None => {
                                d.cut_selection();
                            }
                            Some(row) if row + 1 < d.lines.len() => d.edit((row, 0), (row + 1, 0), &[], Kind::Other),
                            Some(row) => {
                                let len = d.lines[row].len();
                                let (a, b) = if row > 0 { ((row - 1, d.lines[row - 1].len()), (row, len)) } else { ((0, 0), (0, len)) };
                                d.edit(a, b, &[], Kind::Other);
                            }
                        }
                    }
                    let n = text.len() - what.is_some() as usize;
                    match (cut, what.is_some()) {
                        (false, true) => format!("copiat randul ({} caractere)", n),
                        (false, false) => format!("copiat {} caractere", n),
                        (true, true) => format!("taiat randul ({} caractere)", n),
                        (true, false) => format!("taiat {} caractere", n),
                    }
                };
                println!("editor: Ctrl+{}: {}", if cut { 'X' } else { 'C' }, self.status);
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
                    let chars: Vec<char> = text.chars().filter(|c| *c != '\r').collect();
                    let d = self.doc();
                    // The selection (if any) is replaced: one change, one Ctrl+Z.
                    let (a, b) = d.selection().unwrap_or((d.cursor(), d.cursor()));
                    d.mark = None;
                    d.edit(a, b, &chars, Kind::Other);
                    format!("lipit {} caractere", text.chars().count())
                };
                println!("editor: Ctrl+V: {}", self.status);
            }
            // P6-TUF-119: undo / redo, the selection, indenting lines back.
            'z' | 'y' => {
                let d = self.doc();
                let n = if k == 'z' { d.undo() } else { d.redo() };
                let left = if k == 'z' { d.undo.len() } else { d.redo.len() };
                self.status = match (k, n) {
                    ('z', 0) => String::from("nimic de anulat"),
                    ('y', 0) => String::from("nimic de refacut"),
                    ('z', _) => format!("anulat ({} schimbari, mai sunt {})", n, left),
                    _ => format!("refacut ({} schimbari, mai sunt {})", n, left),
                };
                println!("editor: Ctrl+{}: {}", k.to_ascii_uppercase(), self.status);
            }
            'k' => {
                let d = self.doc();
                if d.mark.is_some() {
                    d.mark = None;
                    self.status = String::from("selectia anulata");
                } else {
                    d.mark = Some(d.cursor());
                    self.status = String::from("selectia incepe aici: muta cursorul (sageti, clic), apoi Ctrl+C / Ctrl+X / Tab");
                }
            }
            'a' => {
                let d = self.doc();
                let last = d.lines.len() - 1;
                d.mark = Some((0, 0));
                d.set_cursor((last, d.lines[last].len()));
                self.status = String::from("tot textul e selectat");
            }
            'u' => {
                let n = self.doc().shift_lines(false);
                self.status = format!("{} randuri mutate la stanga", n);
                println!("editor: Ctrl+U: {}", self.status);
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
        if self.listing() {
            self.list_key(k);
            return;
        }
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
            self.doc().mark = None;
            return;
        }
        self.doc().key(k);
    }

    fn click(&mut self, x: usize, y: usize) {
        if self.listing() {
            let (px, pw) = self.panel_x();
            let rh = self.row_h();
            if (px..px + pw).contains(&x) && y >= PANEL_ROWS_Y && (y - PANEL_ROWS_Y) / rh < self.fit() {
                let i = self.sel_top + (y - PANEL_ROWS_Y) / rh;
                if i < self.list_len() {
                    self.sel = i;
                    self.list_key('\n');
                }
            }
            return;
        }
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
                d.joinable = false;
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
        let sel = d.selection();
        let pair = if self.ask == Ask::None { d.bracket_pair() } else { None };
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
            // P6-TUF-119: the selection (a line end inside it shows as one more cell), the bracket pair.
            if let Some((a, e)) = sel.filter(|(a, e)| a.0 <= i && i <= e.0) {
                let from = if i == a.0 { a.1 } else { 0 };
                let to = if i == e.0 { e.1 } else { line.len() + 1 };
                for j in from.max(d.left)..to.min(d.left + COLS) {
                    c.fill(GUTTER + (j - d.left) * CHAR_W, y - 1, CHAR_W, LINE_H - 2, SELECTED);
                }
            }
            if let Some((p, q)) = pair {
                for (pr, pc) in [p, q] {
                    if pr == i && pc >= d.left && pc < d.left + COLS {
                        c.fill(GUTTER + (pc - d.left) * CHAR_W, y - 1, CHAR_W, LINE_H - 2, PAIR);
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
        if self.listing() {
            self.draw_panel(c);
        }
        if self.ask != Ask::None && !self.listing() {
            let label = match self.ask {
                Ask::Find => "Cauta (Enter = urmatorul, Esc):",
                Ask::Replace => "Inlocuieste ce:",
                Ask::ReplaceWith => "cu (Enter = unul, Ctrl+A = toate):",
                Ask::Goto => "Mergi la randul:",
                Ask::Open => "Deschide fisierul:",
                Ask::SaveAs => "Salveaza ca:",
                Ask::ProjectFind => "Cauta in proiect:",
                _ => "",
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
            Lang::Python => "Python",
            Lang::Toml => "TOML",
            Lang::Json => "JSON",
            Lang::Plain => "text",
        };
        let s = format!(
            "rand {}, col {}  {}  {}  ^S salv ^Z anul ^K selec ^C/X/V ^F cauta ^H inloc ^B arbore ^E proiect ^D dif ^Q iese  {}",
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

// ---- the project: the tree, the search in all its files, the changes against the saved file (P6-TUF-94) ----

/// A row of the file tree: the full path, how deep it is under the project, a folder, a folder shown open.
struct TreeRow {
    path: String,
    depth: usize,
    folder: bool,
    open: bool,
}

/// A place the project search found: the file, the line and column (from 0), the line's text.
struct Hit {
    path: String,
    line: usize,
    col: usize,
    text: String,
}

/// A row of the changes: ' ' the same, '-' only in the saved file, '+' only in the editor, '@' where a part starts.
/// `at` = the line in the editor's text (for Enter), when there is one.
struct DiffRow {
    kind: char,
    text: String,
    at: Option<usize>,
}

/// The files that mark the top folder of a project.
const PROJECT_MARKS: [&str; 5] = ["Cargo.toml", "pyproject.toml", "setup.py", ".git", ".proiect"];
/// At most this many files are searched, and this many places kept.
const SEARCH_FILES: usize = 2000;
const SEARCH_HITS: usize = 1000;
/// More changed lines than this: the changes are shown as "all of it removed, all of it new".
const DIFF_MAX_D: usize = 1000;
const DIFF_CONTEXT: usize = 2;

const PANEL_Y: usize = TOP - 4;
const PANEL_H: usize = PROMPT_Y - PANEL_Y - 4;
const PANEL_ROWS_Y: usize = PANEL_Y + 30;
const TREE_W: usize = 330;
const SMALL_H: usize = 13;
const ADDED: u32 = 0x00_DD_F4_DD;
const REMOVED: u32 = 0x00_FB_DD_DD;
const ADDED_FG: u32 = 0x00_1B_6B_2A;
const REMOVED_FG: u32 = 0x00_A0_24_24;

fn parent(path: &str) -> &str {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

/// The project of `path`: the nearest folder above it (on its stick or disk) holding one of PROJECT_MARKS, else
/// the file's own folder. A file with no name: `here` (the folder Open would start in).
fn project_root(path: &str, here: &str) -> String {
    if path.is_empty() {
        return String::from(here.trim_end_matches('/'));
    }
    let own = String::from(parent(path));
    let Some(place) = place_of(path) else {
        return own;
    };
    let mut dir = own.clone();
    loop {
        if PROJECT_MARKS.iter().any(|m| cyber_user::stat(&format!("{}/{}", dir, m)) >= 0) {
            return dir;
        }
        if dir == place || dir.len() <= place.len() {
            return own;
        }
        dir = String::from(parent(&dir));
    }
}

/// The folders and files right inside `dir` (no `..`, nothing hidden), folders first.
fn children(dir: &str) -> Vec<(String, bool)> {
    entries(&format!("{}/", dir.trim_end_matches('/')), "").into_iter().filter(|(n, _)| !n.starts_with('.')).collect()
}

/// Every file under `root` (folders walked with a list, not by recursion: the program's stack is small), sorted,
/// at most SEARCH_FILES; true when there were more.
fn project_files(root: &str) -> (Vec<String>, bool) {
    let mut files = Vec::new();
    let mut dirs = alloc::vec![String::from(root.trim_end_matches('/'))];
    let mut more = false;
    while let Some(dir) = dirs.pop() {
        for (name, folder) in children(&dir) {
            let p = format!("{}/{}", dir, name);
            if folder {
                dirs.push(p);
            } else if files.len() < SEARCH_FILES {
                files.push(p);
            } else {
                more = true;
            }
        }
    }
    files.sort();
    (files, more)
}

/// `path` shown under the project: without `root/` in front.
fn short<'a>(path: &'a str, root: &str) -> &'a str {
    path.strip_prefix(root).and_then(|r| r.strip_prefix('/')).unwrap_or(path)
}

/// The shortest list of changes from `a` (the saved lines) to `b` (the editor's): (kind, line in a, line in b) with
/// kind ' ', '-' or '+'. The common start and end are taken off first; the middle uses the greedy "furthest reaching
/// path" walk over the edit graph (inspiration, ideas only: E. Myers, "An O(ND) Difference Algorithm and Its
/// Variations", 1986), keeping for each step only the diagonals it reached, so memory grows with the changes, not the
/// file. Past DIFF_MAX_D changes it gives up on the shortest list: all of the middle removed, then all of it added.
fn line_diff(a: &[Vec<char>], b: &[Vec<char>]) -> Vec<(char, usize, usize)> {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut out: Vec<(char, usize, usize)> = (0..pre).map(|i| (' ', i, i)).collect();
    let middle = middle_diff(ma, mb).unwrap_or_else(|| {
        let mut v: Vec<(char, usize, usize)> = (0..ma.len()).map(|i| ('-', i, 0)).collect();
        v.extend((0..mb.len()).map(|j| ('+', ma.len(), j)));
        v
    });
    out.extend(middle.into_iter().map(|(k, i, j)| (k, i + pre, j + pre)));
    out.extend((0..suf).map(|s| (' ', a.len() - suf + s, b.len() - suf + s)));
    out
}

fn middle_diff(a: &[Vec<char>], b: &[Vec<char>]) -> Option<Vec<(char, usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    let off = max as isize + 1;
    // v[k + off] = the furthest x reached on diagonal k = x - y.
    let mut v = alloc::vec![0i32; 2 * max + 3];
    // trace[d] = the part -d-1 ..= d+1 of v as it was before step d.
    let mut trace: Vec<Vec<i32>> = Vec::new();
    let mut found = None;
    'steps: for d in 0..=(max.min(DIFF_MAX_D)) as isize {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]) {
                v[(off + k + 1) as usize] as isize
            } else {
                v[(off + k - 1) as usize] as isize + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(off + k) as usize] = x as i32;
            if x >= n && y >= m {
                found = Some(d);
                break 'steps;
            }
            k += 2;
        }
    }
    let dmax = found?;
    // Back from the end: each step came from diagonal k+1 (a line added) or k-1 (a line removed).
    let mut rev = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=dmax).rev() {
        let t = &trace[d as usize];
        let at = |k: isize| t[(k + d + 1) as usize] as isize;
        let k = x - y;
        let pk = if k == -d || (k != d && at(k - 1) < at(k + 1)) { k + 1 } else { k - 1 };
        let px = at(pk);
        let py = px - pk;
        while x > px && y > py {
            x -= 1;
            y -= 1;
            rev.push((' ', x as usize, y as usize));
        }
        if x == px {
            y -= 1;
            rev.push(('+', x as usize, y as usize));
        } else {
            x -= 1;
            rev.push(('-', x as usize, y as usize));
        }
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        rev.push((' ', x as usize, y as usize));
    }
    rev.reverse();
    Some(rev)
}

impl Editor {
    /// The tree, the results and the changes are lists with a chosen row.
    fn listing(&self) -> bool {
        matches!(self.ask, Ask::Tree | Ask::Results | Ask::Diff)
    }

    fn list_len(&self) -> usize {
        match self.ask {
            Ask::Tree => self.tree.len(),
            Ask::Results => self.hits.len(),
            Ask::Diff => self.diff.len(),
            _ => 0,
        }
    }

    /// The tree is a panel on the left (the text stays visible); the results and the changes take the whole width.
    fn panel_x(&self) -> (usize, usize) {
        if self.ask == Ask::Tree { (0, TREE_W) } else { (8, W - 16) }
    }

    fn row_h(&self) -> usize {
        if self.ask == Ask::Tree { LINE_H } else { SMALL_H }
    }

    /// How many rows fit in the panel.
    fn fit(&self) -> usize {
        (PANEL_Y + PANEL_H - 20 - PANEL_ROWS_Y) / self.row_h()
    }

    fn open_list(&mut self, ask: Ask) {
        self.ask = ask;
        self.sel = 0;
        self.sel_top = 0;
    }

    fn open_tree(&mut self) {
        self.root = project_root(&self.doc().path.clone(), &self.here());
        self.tree = children(&self.root)
            .into_iter()
            .map(|(name, folder)| TreeRow { path: format!("{}/{}", self.root, name), depth: 0, folder, open: false })
            .collect();
        println!("editor: arborele proiectului {} ({} intrari)", self.root, self.tree.len());
        self.open_list(Ask::Tree);
        // The current file's row is chosen when it is at the top of the project.
        let path = self.doc().path.clone();
        if let Some(i) = self.tree.iter().position(|r| r.path == path) {
            self.sel = i;
        }
    }

    /// Enter / Right on a closed folder opens it (its rows go under it), Left / Enter on an open one closes it.
    fn tree_toggle(&mut self, i: usize, open: bool) {
        let (path, depth, was) = (self.tree[i].path.clone(), self.tree[i].depth, self.tree[i].open);
        if !self.tree[i].folder || was == open {
            return;
        }
        self.tree[i].open = open;
        if open {
            let rows: Vec<TreeRow> = children(&path)
                .into_iter()
                .map(|(name, folder)| TreeRow { path: format!("{}/{}", path, name), depth: depth + 1, folder, open: false })
                .collect();
            let n = rows.len();
            self.tree.splice(i + 1..i + 1, rows);
            println!("editor: arbore: deschis {} ({} intrari)", short(&path, &self.root), n);
        } else {
            let end = (i + 1..self.tree.len()).find(|&j| self.tree[j].depth <= depth).unwrap_or(self.tree.len());
            self.tree.drain(i + 1..end);
        }
    }

    /// Ctrl+E then Enter: every saved file of the project, line by line (exact text, as Ctrl+F); binary files skipped.
    fn project_search(&mut self) {
        let what = self.find.clone();
        let (files, more) = project_files(&self.root);
        let mut hits = Vec::new();
        let mut in_files = 0;
        let mut total = 0usize;
        for path in &files {
            let Ok((data, _)) = load(path) else { continue };
            if data.iter().take(8192).any(|&b| b == 0) {
                continue;
            }
            let text = String::from_utf8_lossy(&data);
            let mut here = false;
            for (ln, line) in text.split('\n').enumerate() {
                let chars: Vec<char> = line.chars().collect();
                let count = count_in(&chars, &what);
                if count == 0 {
                    continue;
                }
                total += count;
                here = true;
                if hits.len() < SEARCH_HITS {
                    let col = (0..=chars.len() - what.len()).find(|&c| chars[c..c + what.len()] == *what).unwrap_or(0);
                    hits.push(Hit { path: path.clone(), line: ln, col, text: line.trim().chars().take(200).collect() });
                }
            }
            in_files += here as usize;
        }
        let shown: String = what.iter().collect();
        println!("editor: cautare in proiect \"{}\" in {}: {} locuri in {} fisiere (din {} cautate)", shown, self.root, total, in_files, files.len());
        if let Some(h) = hits.first() {
            println!("editor:   primul: {}:{}: {}", short(&h.path, &self.root), h.line + 1, h.text);
        }
        if more {
            println!("editor:   cautat doar in primele {} fisiere", SEARCH_FILES);
        }
        self.status = if total == 0 { format!("\"{}\" nu apare in proiect", shown) } else { format!("\"{}\": {} locuri in {} fisiere", shown, total, in_files) };
        self.hits = hits;
        self.hits_of = (what, files.len());
        self.open_list(Ask::Results);
    }

    /// Ctrl+D: what changed in the editor against the file as it is saved now, with a few lines around each change.
    fn show_diff(&mut self) {
        let d = &self.docs[self.cur];
        let saved: Vec<Vec<char>> = if d.path.is_empty() {
            Vec::new()
        } else {
            match load(&d.path) {
                Ok((data, true)) => String::from_utf8_lossy(&data).split('\n').map(|l| l.chars().collect()).collect(),
                Ok((_, false)) => Vec::new(),
                Err(e) => {
                    self.status = e;
                    return;
                }
            }
        };
        let ops = line_diff(&saved, &d.lines);
        let (plus, minus) = (ops.iter().filter(|o| o.0 == '+').count(), ops.iter().filter(|o| o.0 == '-').count());
        // Only the changed lines and DIFF_CONTEXT lines around them; a row '@' starts each part.
        let near = |i: usize| ops[i.saturating_sub(DIFF_CONTEXT)..(i + DIFF_CONTEXT + 1).min(ops.len())].iter().any(|o| o.0 != ' ');
        let mut rows = Vec::new();
        let mut last_shown: Option<usize> = None;
        for (i, &(kind, ia, ib)) in ops.iter().enumerate() {
            if !near(i) {
                continue;
            }
            if last_shown.is_none_or(|l| l + 1 != i) {
                rows.push(DiffRow { kind: '@', text: format!("-- in fisierul salvat de la randul {}, in editor de la randul {} --", ia + 1, ib + 1), at: Some(ib) });
            }
            last_shown = Some(i);
            let (num, line, at) = match kind {
                '-' => (ia + 1, &saved[ia], None),
                _ => (ib + 1, &d.lines[ib], Some(ib)),
            };
            rows.push(DiffRow { kind, text: format!("{:>5} {} {}", num, kind, line.iter().take(200).collect::<String>()), at });
        }
        let name = if d.path.is_empty() { String::from("(fara nume)") } else { d.path.clone() };
        println!("editor: diferente fata de {} salvat: +{} -{} randuri", name, plus, minus);
        self.status = if plus + minus == 0 { String::from("nicio diferenta fata de fisierul salvat") } else { format!("+{} -{} randuri fata de fisierul salvat", plus, minus) };
        self.diff = rows;
        self.open_list(Ask::Diff);
    }

    /// The keys of the tree, the results and the changes.
    fn list_key(&mut self, k: char) {
        let n = self.list_len();
        let fit = self.fit();
        match k {
            '\u{1b}' => {
                self.ask = Ask::None;
                return;
            }
            KEY_UP => self.sel = self.sel.saturating_sub(1),
            KEY_DOWN if self.sel + 1 < n => self.sel += 1,
            KEY_HOME => self.sel = 0,
            KEY_END => self.sel = n.saturating_sub(1),
            KEY_RIGHT if self.ask == Ask::Tree && n > 0 => self.tree_toggle(self.sel, true),
            KEY_LEFT if self.ask == Ask::Tree && n > 0 => {
                if self.tree[self.sel].open {
                    self.tree_toggle(self.sel, false);
                } else {
                    // On a closed row: up to its folder.
                    let depth = self.tree[self.sel].depth;
                    if let Some(p) = (0..self.sel).rev().find(|&j| self.tree[j].depth < depth) {
                        self.sel = p;
                    }
                }
            }
            '\n' if n > 0 => self.list_enter(),
            _ => {}
        }
        let n = self.list_len();
        self.sel = self.sel.min(n.saturating_sub(1));
        if self.sel < self.sel_top {
            self.sel_top = self.sel;
        } else if self.sel >= self.sel_top + fit {
            self.sel_top = self.sel + 1 - fit;
        }
    }

    fn list_enter(&mut self) {
        let i = self.sel;
        match self.ask {
            Ask::Tree => {
                if self.tree[i].folder {
                    let open = !self.tree[i].open;
                    self.tree_toggle(i, open);
                    return;
                }
                let path = self.tree[i].path.clone();
                println!("editor: arbore: deschid {}", short(&path, &self.root));
                self.ask = Ask::None;
                self.open_path(&path);
            }
            Ask::Results => {
                let (path, line, col) = (self.hits[i].path.clone(), self.hits[i].line, self.hits[i].col);
                self.ask = Ask::None;
                self.open_path(&path);
                if self.docs[self.cur].path == path {
                    let d = self.doc();
                    d.row = line.min(d.lines.len() - 1);
                    d.col = col.min(d.lines[d.row].len());
                    println!("editor: rezultat: {} randul {}", short(&path, &self.root), line + 1);
                }
            }
            Ask::Diff => {
                if let Some(at) = self.diff[i].at {
                    self.ask = Ask::None;
                    let d = self.doc();
                    d.row = at.min(d.lines.len() - 1);
                    d.col = 0;
                }
            }
            _ => {}
        }
    }

    /// One row of the list: its text, its colour, its background (0 = none).
    fn list_row(&self, i: usize) -> (String, u32, u32) {
        match self.ask {
            Ask::Tree => {
                let r = &self.tree[i];
                let name = r.path.rsplit('/').next().unwrap_or("");
                let mark = if !r.folder { "  " } else if r.open { "- " } else { "+ " };
                let here = r.path == self.docs[self.cur].path;
                let text = format!("{}{}{}{}", "  ".repeat(r.depth), mark, name, if r.folder { "/" } else { "" });
                (text, if r.folder { TYPE } else if here { CURSOR } else { TEXT }, 0)
            }
            Ask::Results => {
                let h = &self.hits[i];
                (format!("{}:{}:  {}", short(&h.path, &self.root), h.line + 1, h.text), TEXT, 0)
            }
            Ask::Diff => {
                let r = &self.diff[i];
                match r.kind {
                    '+' => (r.text.clone(), ADDED_FG, ADDED),
                    '-' => (r.text.clone(), REMOVED_FG, REMOVED),
                    '@' => (r.text.clone(), TYPE, BAR),
                    _ => (r.text.clone(), DIM, 0),
                }
            }
            _ => (String::new(), TEXT, 0),
        }
    }

    fn draw_panel(&self, c: &mut Canvas) {
        let (x, w) = self.panel_x();
        let (rh, big) = (self.row_h(), self.ask == Ask::Tree);
        c.fill(x, PANEL_Y, w + 2, PANEL_H, CURSOR);
        c.fill(x, PANEL_Y, w, PANEL_H, BG);
        let title = match self.ask {
            Ask::Tree => format!("Proiectul {}", self.root),
            Ask::Results => format!("\"{}\" in {} ({} fisiere cautate): {} randuri", self.hits_of.0.iter().collect::<String>(), self.root, self.hits_of.1, self.hits.len()),
            _ => format!("Schimbarile: {}", self.status),
        };
        let title: String = title.chars().take((w - 16) / 6).collect();
        c.fill(x, PANEL_Y, w, 22, BAR);
        c.text(x + 8, PANEL_Y + 7, &title, TEXT, 1);
        let n = self.list_len();
        if n == 0 {
            let why = match self.ask {
                Ask::Tree => "(dosarul e gol)",
                Ask::Results => "(nu apare nicaieri)",
                _ => "(nicio diferenta)",
            };
            c.text(x + 12, PANEL_ROWS_Y + 2, why, DIM, if big { 2 } else { 1 });
        }
        let cw = if big { CHAR_W } else { 6 };
        for i in self.sel_top..(self.sel_top + self.fit()).min(n) {
            let y = PANEL_ROWS_Y + (i - self.sel_top) * rh;
            let (text, fg, bg) = self.list_row(i);
            if bg != 0 {
                c.fill(x + 4, y - 1, w - 8, rh, bg);
            }
            if i == self.sel {
                c.fill(x + 4, y - 1, w - 8, rh, CURRENT);
                c.fill(x + 4, y - 1, 3, rh, CURSOR);
            }
            let text: String = text.chars().take((w - 24) / cw).collect();
            c.text(x + 12, y + if big { 2 } else { 2 }, &text, fg, if big { 2 } else { 1 });
        }
        let help = match self.ask {
            Ask::Tree => "Sus/Jos, Enter deschide, Dreapta/Stanga dosarul, Esc",
            Ask::Results => "Sus/Jos alege, Enter deschide fisierul la rand, Esc",
            _ => "Sus/Jos, Enter merge la rand, Esc inchide",
        };
        c.text(x + 8, PANEL_Y + PANEL_H - 14, help, DIM, 1);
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
    let mut e = Editor { docs: Vec::new(), cur: 0, ask: Ask::None, input: Vec::new(), find: Vec::new(), status: String::new(), quit_warned: false, close_warned: false, prefilled: false, pick: None, confirm: None, root: String::new(), tree: Vec::new(), hits: Vec::new(), hits_of: (Vec::new(), 0), diff: Vec::new(), sel: 0, sel_top: 0 };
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
