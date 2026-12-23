//! Documents (P6-TUF-53, coada #51 of the TUF lab; a base for the office suite): a simple word processor. Paragraphs
//! are text, a title, a subtitle, or items of a bulleted or numbered list; letters can be bold. Saved as a small
//! Markdown file (user/src/doc.rs), exported as plain text.
//!   documente [fisier.md]       without a name: a new document in /usb/documente (or /disk/documente)
//!   documente fisier.sdoc        an office-suite document (P6-TUF-121, user/src/sdoc.rs): paragraphs and titles with
//!                                bold are edited; every other block is shown in grey and written back unchanged
//!   documente fisier.docx        a Word document (P6-TUF-123, user/src/docx.rs): the same, every part of the package kept
//!   documente --verifica f.sdoc|f.docx...   open + save in memory + compare, for each file (the "no loss" probe)
//!   documente --compara a b      which blocks (and, for .docx, which parts) differ
//! Keys: typing writes; Enter = new paragraph (in a list: a new item; on an empty item: the list ends); Backspace /
//! Delete; arrows, Home, End; Ctrl+B = bold on/off for what is typed next; Ctrl+T = the paragraph's kind (text >
//! titlu > subtitlu > lista > lista numerotata); Ctrl+S = save; Ctrl+E = export as text (<nume>.txt); Esc or Ctrl+Q
//! = close (twice when something is not saved). The buttons on top do the same.
//! Inspiration (ideas only): the paragraph styles and bold button of word processors; Markdown as the file format.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../doc.rs"]
mod doc;
#[path = "../sdoc.rs"]
mod sdoc;
#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../docx.rs"]
mod docx;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};
use doc::{Kind, Para};

cyber_user::entry!(main);
cyber_user::heap!(8 * 1024 * 1024);

const W: usize = 900;
const H: usize = 620;
const BAR_H: usize = 36;
const STATUS_H: usize = 20;
const LEFT: usize = 28;
const RIGHT: usize = W - 28;
const TOP: usize = BAR_H + 12;
const BOTTOM: usize = H - STATUS_H - 8;
const INDENT: usize = 30;

const BG: u32 = 0x00_FF_FF_FF;
const BAR: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BLUE: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const ON: u32 = 0x00_C8_DC_F0;

/// The buttons on top: label, x, width.
const BUTTONS: [(&str, usize, usize); 8] = [
    ("Titlu", 8, 64),
    ("Subtitlu", 76, 88),
    ("Text", 168, 52),
    ("Lista", 224, 64),
    ("1. Lista", 292, 88),
    ("Aldin", 384, 64),
    ("Salveaza", W - 220, 100),
    ("Export text", W - 116, 108),
];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// The letter scale and line height of a kind of paragraph.
fn look(kind: Kind) -> (usize, usize) {
    match kind {
        Kind::Title => (3, 34),
        Kind::Subtitle => (2, 26),
        _ => (2, 22),
    }
}

/// One line on the screen: paragraph, first and end letter, x where it starts, y (from the document's top).
#[derive(Clone, Copy)]
struct Line {
    para: usize,
    start: usize,
    end: usize,
    x: usize,
    y: usize,
}

struct Editor {
    path: String,
    paras: Vec<Para>,
    /// The cursor: paragraph and letter.
    at: (usize, usize),
    /// Bold for the letters typed next.
    bold: bool,
    dirty: bool,
    /// Esc / Ctrl+Q pressed once with unsaved changes.
    leaving: bool,
    scroll: usize,
    status: String,
    /// P6-TUF-121: an office-suite document (`.sdoc`), kept whole; `origins` says where each paragraph came from.
    sdoc: Option<sdoc::Sdoc>,
    /// P6-TUF-123: a Word document (`.docx`), kept whole the same way.
    docx: Option<docx::Docx>,
    origins: Vec<sdoc::Origin>,
}

impl Editor {
    /// The lines of the whole document, words kept whole when they fit.
    fn layout(&self) -> Vec<Line> {
        let mut out = Vec::new();
        let mut y = 0;
        for (pi, p) in self.paras.iter().enumerate() {
            let (scale, line_h) = look(p.kind);
            if pi > 0 {
                let same_list = p.kind.is_list() && self.paras[pi - 1].kind == p.kind;
                y += if same_list { 2 } else { 10 };
            }
            let x = LEFT + if p.kind.is_list() { INDENT } else { 0 };
            let cols = ((RIGHT - x) / (6 * scale)).max(1);
            let n = p.text.len();
            let mut start = 0;
            loop {
                let mut end = (start + cols).min(n);
                if end < n {
                    // Break after the last space of the line, if there is one.
                    if let Some(sp) = (start..end).rev().find(|&i| p.text[i] == ' ') {
                        end = sp + 1;
                    }
                }
                out.push(Line { para: pi, start, end, x, y });
                y += line_h;
                if end >= n {
                    break;
                }
                start = end;
            }
        }
        out
    }

    /// The line the cursor is on.
    fn cursor_line(&self, lines: &[Line]) -> usize {
        let (p, i) = self.at;
        lines
            .iter()
            .position(|l| l.para == p && i >= l.start && (i < l.end || (i == l.end && lines.iter().rfind(|m| m.para == p).is_some_and(|m| m.start == l.start))))
            .unwrap_or(0)
    }

    /// Bold for the next letters follows the letter before the cursor (as in word processors).
    fn follow_bold(&mut self) {
        let (p, i) = self.at;
        let para = &self.paras[p];
        self.bold = if i > 0 { para.bold[i - 1] } else { para.bold.first().copied().unwrap_or(false) };
    }

    /// True (and says so) when paragraph `p` is a block of a suite document this window does not edit.
    fn locked(&mut self, p: usize) -> bool {
        let fixed = matches!(self.origins.get(p), Some(sdoc::Origin::Fixed(_)));
        if fixed {
            self.status = String::from("blocul acesta se pastreaza neschimbat (aici se scriu doar textul, titlurile si aldinul)");
        }
        fixed
    }

    /// A document kept whole (suite or Word): only some blocks are edited, no lists.
    fn suite(&self) -> bool {
        self.sdoc.is_some() || self.docx.is_some()
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.leaving = false;
    }

    fn insert(&mut self, c: char) {
        let (p, i) = self.at;
        if self.locked(p) {
            return;
        }
        self.paras[p].text.insert(i, c);
        self.paras[p].bold.insert(i, self.bold);
        self.at.1 += 1;
        self.changed();
    }

    fn enter(&mut self) {
        let (p, i) = self.at;
        if matches!(self.origins.get(p), Some(sdoc::Origin::Fixed(_))) {
            // After a fixed block: a new empty paragraph below it.
            self.paras.insert(p + 1, Para::new(Kind::Text));
            self.origins.insert(p + 1, sdoc::Origin::New);
            self.at = (p + 1, 0);
            self.changed();
            return;
        }
        let kind = self.paras[p].kind;
        if kind.is_list() && self.paras[p].text.is_empty() {
            // Enter on an empty item ends the list.
            self.paras[p].kind = Kind::Text;
            self.changed();
            return;
        }
        let next = if kind.is_list() { kind } else { Kind::Text };
        let mut new = Para::new(next);
        new.text = self.paras[p].text.split_off(i);
        new.bold = self.paras[p].bold.split_off(i);
        self.paras.insert(p + 1, new);
        self.origins.insert(p + 1, sdoc::Origin::New);
        self.at = (p + 1, 0);
        self.changed();
    }

    fn backspace(&mut self) {
        let (p, i) = self.at;
        if self.locked(p) || (i == 0 && p > 0 && self.paras[p].kind == Kind::Text && self.locked(p - 1)) {
            return;
        }
        if i > 0 {
            self.paras[p].text.remove(i - 1);
            self.paras[p].bold.remove(i - 1);
            self.at.1 -= 1;
        } else if self.paras[p].kind != Kind::Text {
            // At the start of a title or list item: it becomes text first.
            self.paras[p].kind = Kind::Text;
        } else if p > 0 {
            let cur = self.paras.remove(p);
            self.origins.remove(p);
            let prev = &mut self.paras[p - 1];
            self.at = (p - 1, prev.text.len());
            prev.text.extend(cur.text);
            prev.bold.extend(cur.bold);
        } else {
            return;
        }
        self.changed();
    }

    fn delete(&mut self) {
        let (p, i) = self.at;
        if self.locked(p) || (i == self.paras[p].text.len() && p + 1 < self.paras.len() && self.locked(p + 1)) {
            return;
        }
        if i < self.paras[p].text.len() {
            self.paras[p].text.remove(i);
            self.paras[p].bold.remove(i);
        } else if p + 1 < self.paras.len() {
            let next = self.paras.remove(p + 1);
            self.origins.remove(p + 1);
            self.paras[p].text.extend(next.text);
            self.paras[p].bold.extend(next.bold);
        } else {
            return;
        }
        self.changed();
    }

    fn vertical(&mut self, down: bool) {
        let lines = self.layout();
        let li = self.cursor_line(&lines);
        let cur = lines[li];
        let target = if down { li + 1 } else { li.wrapping_sub(1) };
        let Some(t) = lines.get(target) else { return };
        let (cs, _) = look(self.paras[cur.para].kind);
        let (ts, _) = look(self.paras[t.para].kind);
        let px = cur.x + (self.at.1 - cur.start) * 6 * cs;
        let col = px.saturating_sub(t.x) / (6 * ts);
        let last = lines.get(target + 1).is_none_or(|n| n.para != t.para);
        let max = if last { t.end } else { t.end.saturating_sub(1).max(t.start) };
        self.at = (t.para, (t.start + col).min(max));
        self.follow_bold();
    }

    fn set_kind(&mut self, kind: Kind) {
        let p = self.at.0;
        if self.locked(p) {
            return;
        }
        if self.suite() && kind.is_list() {
            self.status = String::from("listele noi in documentele suitei: in lotul urmator");
            return;
        }
        self.paras[p].kind = kind;
        self.status = format!("paragraful e {}", kind.name());
        println!("documente: paragraful {} e {}", p + 1, kind.name());
        self.changed();
    }

    fn toggle_bold(&mut self) {
        if self.locked(self.at.0) {
            return;
        }
        self.bold = !self.bold;
        self.status = String::from(if self.bold { "aldin pornit" } else { "aldin oprit" });
        println!("documente: {}", self.status);
    }

    fn save(&mut self) {
        if self.suite() {
            return self.save_sdoc();
        }
        let md = doc::to_markdown(&self.paras);
        match write_file(&self.path, md.as_bytes()) {
            Ok(()) => {
                self.dirty = false;
                self.leaving = false;
                self.status = format!("salvat in {}", self.path);
                println!("documente: salvat {} ({} paragrafe, {} octeti)", self.path, self.paras.len(), md.len());
            }
            Err(e) => {
                self.status = e;
                println!("documente: {}", self.status);
            }
        }
    }

    /// Saves a suite document, then reads the saved file back so the window's paragraphs point at its new blocks.
    fn save_sdoc(&mut self) {
        let pairs: Vec<(Para, sdoc::Origin)> = self.paras.iter().cloned().zip(self.origins.iter().cloned()).collect();
        let bytes = match (&self.sdoc, &self.docx) {
            (Some(doc), _) => doc.save(&pairs).into_bytes(),
            (None, Some(doc)) => match doc.save(&pairs) {
                Ok(b) => b,
                Err(e) => {
                    self.status = format!("nu pot face fisierul: {}", e);
                    println!("documente: {}", self.status);
                    return;
                }
            },
            (None, None) => return,
        };
        if let Err(e) = write_file(&self.path, &bytes) {
            self.status = e;
            println!("documente: {}", self.status);
            return;
        }
        let text = bytes;
        let reopened = if self.docx.is_some() {
            docx::Docx::open(&text).map(|(d, l)| {
                self.docx = Some(d);
                l
            })
        } else {
            sdoc::Sdoc::open(&text).map(|(d, l)| {
                self.sdoc = Some(d);
                l
            }).map_err(|e| String::from(sdoc::refusal(&e)))
        };
        match reopened {
            Ok(list) => {
                let fixed = list.iter().filter(|(_, o)| matches!(o, sdoc::Origin::Fixed(_))).count();
                (self.paras, self.origins) = list.into_iter().unzip();
                let p = self.at.0.min(self.paras.len() - 1);
                self.at = (p, self.at.1.min(self.paras[p].text.len()));
                self.dirty = false;
                self.leaving = false;
                self.status = format!("salvat in {}", self.path);
                println!("documente: salvat {} ({} blocuri, {} pastrate neschimbate, {} octeti)", self.path, self.paras.len(), fixed, text.len());
            }
            Err(e) => {
                self.status = format!("salvat, dar nu se reciteste: {}", e);
                println!("documente: {}", self.status);
            }
        }
    }

    fn export(&mut self) {
        let stem = self.path.strip_suffix(".md").or_else(|| self.path.strip_suffix(".sdoc")).or_else(|| self.path.strip_suffix(".docx")).unwrap_or(&self.path);
        let target = format!("{}.txt", stem);
        let text = doc::to_text(&self.paras);
        self.status = match write_file(&target, text.as_bytes()) {
            Ok(()) => format!("exportat ca text in {}", target),
            Err(e) => e,
        };
        println!("documente: {}", self.status);
    }

    /// The buttons and the paragraph kinds they set.
    fn button(&mut self, i: usize) {
        match i {
            0 => self.set_kind(Kind::Title),
            1 => self.set_kind(Kind::Subtitle),
            2 => self.set_kind(Kind::Text),
            3 => self.set_kind(Kind::Bullet),
            4 => self.set_kind(Kind::Numbered),
            5 => self.toggle_bold(),
            6 => self.save(),
            _ => self.export(),
        }
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' => return self.leave(),
            '\n' => self.enter(),
            '\u{8}' => self.backspace(),
            KEY_DELETE => self.delete(),
            KEY_LEFT => {
                if self.at.1 > 0 {
                    self.at.1 -= 1;
                } else if self.at.0 > 0 {
                    self.at = (self.at.0 - 1, self.paras[self.at.0 - 1].text.len());
                }
                self.follow_bold();
            }
            KEY_RIGHT => {
                if self.at.1 < self.paras[self.at.0].text.len() {
                    self.at.1 += 1;
                } else if self.at.0 + 1 < self.paras.len() {
                    self.at = (self.at.0 + 1, 0);
                }
                self.follow_bold();
            }
            KEY_UP => self.vertical(false),
            KEY_DOWN => self.vertical(true),
            KEY_HOME | KEY_END => {
                let lines = self.layout();
                let l = lines[self.cursor_line(&lines)];
                let last = lines.iter().rfind(|m| m.para == l.para).is_some_and(|m| m.start == l.start);
                self.at.1 = if k == KEY_HOME { l.start } else if last { l.end } else { l.end.saturating_sub(1) };
                self.follow_bold();
            }
            '\t' => {
                for _ in 0..4 {
                    self.insert(' ');
                }
            }
            c if cyber_user::text::typed(c) => self.insert(c),
            _ => {}
        }
        true
    }

    /// False when the window should close: at once when saved, else on the second press.
    fn leave(&mut self) -> bool {
        if !self.dirty || self.leaving {
            return false;
        }
        self.leaving = true;
        self.status = String::from("documentul nu e salvat: Ctrl+S salveaza; Esc inca o data = iesi fara salvare");
        true
    }

    fn click(&mut self, x: usize, y: usize) {
        if y < BAR_H {
            if let Some(i) = BUTTONS.iter().position(|&(_, bx, bw)| (bx..bx + bw).contains(&x)) {
                self.button(i);
            }
            return;
        }
        if !(TOP..BOTTOM).contains(&y) {
            return;
        }
        let doc_y = y - TOP + self.scroll;
        let lines = self.layout();
        let Some(l) = lines.iter().rev().find(|l| l.y <= doc_y).copied() else { return };
        let (scale, _) = look(self.paras[l.para].kind);
        let col = (x.saturating_sub(l.x) + 3 * scale) / (6 * scale);
        let last = lines.iter().rfind(|m| m.para == l.para).is_some_and(|m| m.start == l.start);
        let max = if last { l.end } else { l.end.saturating_sub(1).max(l.start) };
        self.at = (l.para, (l.start + col).min(max));
        self.follow_bold();
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        let lines = self.layout();
        let li = self.cursor_line(&lines);
        // Keep the cursor's line in sight.
        let (_, line_h) = look(self.paras[lines[li].para].kind);
        let view = BOTTOM - TOP;
        if lines[li].y < self.scroll {
            self.scroll = lines[li].y;
        } else if lines[li].y + line_h > self.scroll + view {
            self.scroll = lines[li].y + line_h - view;
        }
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, W, BAR_H, BAR);
        let kind = self.paras[self.at.0].kind;
        for (i, &(label, x, w)) in BUTTONS.iter().enumerate() {
            let active = match i {
                0 => kind == Kind::Title,
                1 => kind == Kind::Subtitle,
                2 => kind == Kind::Text,
                3 => kind == Kind::Bullet,
                4 => kind == Kind::Numbered,
                5 => self.bold,
                _ => false,
            };
            let (bg, fg) = if i >= 6 { (BLUE, WHITE) } else if active { (ON, TEXT) } else { (WHITE, TEXT) };
            c.fill(x, 6, w, BAR_H - 12, bg);
            let tw = label.chars().count() * 6;
            c.text(x + (w - tw) / 2, 6 + (BAR_H - 12 - 7) / 2, label, fg, 1);
            if i == 5 {
                c.text(x + (w - tw) / 2 + 1, 6 + (BAR_H - 12 - 7) / 2, label, fg, 1);
            }
        }
        for (k, l) in lines.iter().enumerate() {
            if l.y + 40 < self.scroll || l.y >= self.scroll + view {
                continue;
            }
            let p = &self.paras[l.para];
            let (scale, _) = look(p.kind);
            let y = TOP + l.y - self.scroll;
            let fixed = matches!(self.origins.get(l.para), Some(sdoc::Origin::Fixed(_)));
            let colour = if fixed { DIM } else if matches!(p.kind, Kind::Title | Kind::Subtitle) { BLUE } else { TEXT };
            // The list mark on the item's first line.
            if l.start == 0 {
                match p.kind {
                    Kind::Bullet => c.fill(l.x - 16, y + 5 * scale / 2 + 2, 6, 6, TEXT),
                    Kind::Numbered => {
                        let n = format!("{}.", doc::list_number(&self.paras, l.para));
                        c.text(l.x - 6 - n.len() * 12, y + 2, &n, TEXT, 2);
                    }
                    _ => {}
                }
            }
            let mut buf = [0u8; 4];
            for i in l.start..l.end {
                let x = l.x + (i - l.start) * 6 * scale;
                let s = p.text[i].encode_utf8(&mut buf);
                let bold = p.bold[i] || p.kind == Kind::Subtitle;
                c.text(x, y + 2, s, colour, scale);
                if bold {
                    c.text(x + 1, y + 2, s, colour, scale);
                }
            }
            if k == li {
                let x = l.x + (self.at.1 - l.start) * 6 * scale;
                c.fill(x.saturating_sub(1), y, 2, 9 * scale + 2, BLUE);
            }
        }
        c.fill(0, H - STATUS_H, W, STATUS_H, BAR);
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        let info = format!("{}{}  |  {}  |  {}", name, if self.dirty { " *" } else { "" }, kind.name(), self.status);
        c.text(8, H - STATUS_H + 6, &info, DIM, 1);
        win.present_all(c);
    }
}

fn read_file(path: &str) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 32 * 1024];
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

/// Writes `data` to `<path>.nou`, then puts it in place of `path` only when it was written whole.
fn write_file(path: &str, data: &[u8]) -> Result<(), String> {
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    let r = cyber_user::create(&fresh, false);
    let fd = if r < 0 { r } else { cyber_user::open(&fresh) };
    if fd < 0 {
        return Err(format!("nu pot scrie {}: {}", path, error_text(fd)));
    }
    let n = cyber_user::write(fd as u64, data);
    cyber_user::close(fd);
    if n != data.len() as i64 {
        let _ = cyber_user::remove(&fresh);
        return Err(format!("{}: salvare incompleta", path));
    }
    let r = cyber_user::remove(path);
    let r = if r < 0 && r != cyber_user::E_NOT_FOUND { r } else { cyber_user::rename(&fresh, path) };
    if r < 0 {
        return Err(format!("nu pot inlocui {}: {}", path, error_text(r)));
    }
    Ok(())
}

/// A new document's name: /usb/documente/document.md (or -2, -3...), else the same on /disk.
fn new_path() -> String {
    for place in ["/usb", "/disk"] {
        if cyber_user::stat(place) < 0 {
            continue;
        }
        let dir = format!("{}/documente", place);
        let _ = cyber_user::create(&dir, true);
        if cyber_user::stat(&dir) < 0 {
            continue;
        }
        for n in 1..1000 {
            let p = if n == 1 { format!("{}/document.md", dir) } else { format!("{}/document-{}.md", dir, n) };
            if cyber_user::stat(&p) == cyber_user::E_NOT_FOUND {
                return p;
            }
        }
    }
    String::from("/tmp/document.md")
}

/// `documente --verifica <f.sdoc>...`: each file opened and saved in memory with no change, read back and compared.
/// 0 = all the same, 1 = a file differs or cannot be read, 2 = a file is refused.
fn check(files: &[String]) -> i64 {
    let mut worst = 0;
    for f in files {
        let Some(bytes) = read_file(f) else {
            println!("documente: verifica {}: nu pot citi fisierul", f);
            worst = worst.max(1);
            continue;
        };
        let result = if f.ends_with(".docx") {
            docx::round_trip(&bytes)
        } else {
            sdoc::round_trip(&bytes).map_err(|e| String::from(sdoc::refusal(&e)))
        };
        match result {
            Ok((true, k, x)) => println!("documente: verifica {}: la fel dupa salvare ({} blocuri editabile, {} pastrate)", f, k, x),
            Ok((false, _, _)) => {
                println!("documente: verifica {}: DIFERIT dupa salvare", f);
                worst = worst.max(1);
            }
            Err(e) => {
                println!("documente: verifica {}: refuzat: {}", f, e);
                worst = worst.max(2);
            }
        }
    }
    worst
}

/// `documente --compara <a.sdoc> <b.sdoc>`: the blocks that differ and whether the rest of the file is the same.
fn compare(a: &str, b: &str) -> i64 {
    if a.ends_with(".docx") {
        let (Some(x), Some(y)) = (read_file(a), read_file(b)) else {
            println!("documente: compara: nu pot citi amandoua documentele");
            return 2;
        };
        return match docx::differences(&x, &y) {
            Ok((parts, blocks)) => {
                let list: Vec<String> = blocks.iter().map(|i| format!("{}", i + 1)).collect();
                println!(
                    "documente: compara: parti diferite: {}; blocuri diferite: {}",
                    if parts.is_empty() { String::from("niciuna") } else { parts.join(", ") },
                    if list.is_empty() { String::from("niciunul") } else { list.join(", ") }
                );
                if parts.is_empty() && blocks.is_empty() { 0 } else { 1 }
            }
            Err(e) => {
                println!("documente: compara: {}", e);
                2
            }
        };
    }
    let open = |f: &str| read_file(f).and_then(|bytes| sdoc::Sdoc::open(&bytes).ok().map(|(d, _)| d));
    let (Some(x), Some(y)) = (open(a), open(b)) else {
        println!("documente: compara: nu pot deschide amandoua documentele");
        return 2;
    };
    let (na, nb, differ, rest) = sdoc::differences(&x, &y);
    let list: Vec<String> = differ.iter().map(|i| format!("{}", i + 1)).collect();
    println!(
        "documente: compara: {} / {} blocuri, diferite: {}; restul fisierului {}",
        na,
        nb,
        if list.is_empty() { String::from("niciunul") } else { list.join(", ") },
        if rest { "la fel" } else { "DIFERIT" }
    );
    if differ.is_empty() && rest { 0 } else { 1 }
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(String::from).collect();
    if args.first().map(String::as_str) == Some("--verifica") {
        return check(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("--compara") && args.len() == 3 {
        return compare(&args[1], &args[2]);
    }
    let path = args.first().cloned().unwrap_or_else(new_path);
    let mut suite: Option<sdoc::Sdoc> = None;
    let mut word: Option<docx::Docx> = None;
    let mut origins = Vec::new();
    let paras = match read_file(&path) {
        Some(bytes) if path.ends_with(".docx") => match docx::Docx::open(&bytes) {
            Ok((d, list)) => {
                let fixed = list.iter().filter(|(_, o)| matches!(o, sdoc::Origin::Fixed(_))).count();
                println!("documente: deschis {} (document Word: {} blocuri, {} pastrate neschimbate)", path, list.len(), fixed);
                word = Some(d);
                let (p, o): (Vec<Para>, Vec<sdoc::Origin>) = list.into_iter().unzip();
                origins = o;
                p
            }
            Err(e) => {
                println!("documente: {}: {}", path, e);
                return 2;
            }
        },
        Some(bytes) if path.ends_with(".sdoc") => match sdoc::Sdoc::open(&bytes) {
            Ok((d, list)) => {
                let fixed = list.iter().filter(|(_, o)| matches!(o, sdoc::Origin::Fixed(_))).count();
                println!("documente: deschis {} (documentul suitei: {} blocuri, {} pastrate neschimbate)", path, list.len(), fixed);
                suite = Some(d);
                let (p, o): (Vec<Para>, Vec<sdoc::Origin>) = list.into_iter().unzip();
                origins = o;
                p
            }
            Err(e) => {
                // Never opened, so never written over (unlike a reader that would show it empty).
                println!("documente: {}: {}", path, sdoc::refusal(&e));
                return 2;
            }
        },
        Some(bytes) => {
            let p = doc::parse(&String::from_utf8_lossy(&bytes));
            println!("documente: deschis {} ({} paragrafe)", path, p.len());
            p
        }
        None => {
            println!("documente: document nou {}", path);
            Vec::new()
        }
    };
    let paras = if paras.is_empty() { alloc::vec![Para::new(Kind::Text)] } else { paras };
    while origins.len() < paras.len() {
        origins.push(sdoc::Origin::New);
    }
    let mut e = Editor { path, paras, at: (0, 0), bold: false, dirty: false, leaving: false, scroll: 0, status: String::from("Ctrl+T = felul paragrafului, Ctrl+B = aldin, Ctrl+S = salveaza"), sdoc: suite, docx: word, origins };
    e.follow_bold();
    let win = match Window::open("Documente", W, H) {
        Ok(w) => w,
        Err(err) => {
            println!("documente: nu pot deschide fereastra ({})", error_text(err));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    e.draw(&mut c, &win);
    while let Some(ev) = win.wait_event() {
        match ev {
            Event::Key(k) => {
                if !e.key(k) {
                    break;
                }
            }
            Event::Ctrl('b') => e.toggle_bold(),
            Event::Ctrl('t') => {
                let mut next = e.paras[e.at.0].kind.next();
                if e.suite() && next.is_list() {
                    next = Kind::Text;
                }
                e.set_kind(next);
            }
            Event::Ctrl('s') => e.save(),
            Event::Ctrl('e') => e.export(),
            Event::Ctrl('q') => {
                if !e.leave() {
                    break;
                }
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => e.click(x, y),
            _ => {}
        }
        e.draw(&mut c, &win);
    }
    println!("documente: inchis");
    0
}
