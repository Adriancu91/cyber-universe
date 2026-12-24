//! The PDF viewer (P6-TUF-23, v1: the text of each page at its place; drawings, pictures and the fonts' own shapes come
//! in the next steps, see the plan). `pdf <file>` opens the window: n / p (or space / Backspace) = the next / previous
//! page, + / - / 0 = zoom / fit the width, the arrows move, g + number + Enter = go to a page, Esc closes.
//! From the terminal or the agent: `pdf info <file>`, `pdf text <file> [page] [--in <file.txt>]`.
//! P6-TUF-124 (laborator L2): annotations and forms (user/src/pdf_edit.rs). The window draws the page's notes,
//! highlights, links and form fields; Tab goes to the next field (typing fills a text field, Space ticks a box,
//! Enter / Esc leave it), c + text + Enter puts a note at the page's top left, a = the list of the page's annotations,
//! Ctrl+S saves by appending to the file (the original bytes stay as they are). From the terminal:
//! `pdf adnotari <file>`, `pdf completeaza <file> <field>=<value>... [--in <new.pdf>]`,
//! `pdf nota <file> <page> <text> [--in <new.pdf>]`.
//! Inspiration (ideas only): the simple document viewers of desktop systems (one page, next / previous, zoom).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../pdf.rs"]
#[allow(dead_code)]
mod pdf;
#[path = "../pdf_edit.rs"]
#[allow(dead_code)]
mod pdf_edit;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, GLYPH_W, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};
use pdf::{Doc, Glyph};
use pdf_edit::{Annot, Field, FieldKind, Update};

cyber_user::entry!(main);
// Small blocks from an 8 MiB heap; the file and big streams (1 MiB and more) in kernel regions of their own.
cyber_user::heap_mare!(8 * 1024 * 1024);

const W: usize = 820;
const H: usize = 620;
const BAR_H: usize = 26;
const VIEW_H: usize = H - BAR_H;
const MAX_FILE: usize = 64 * 1024 * 1024;

const BG: u32 = 0x00_52_58_60;
const PAPER: u32 = 0x00_FF_FF_FF;
const SHADOW: u32 = 0x00_38_3C_42;
const INK: u32 = 0x00_10_10_10;
const BAR: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;
const MARK: u32 = 0x00_FF_EE_70;
const NOTE: u32 = 0x00_F5_C5_18;
const LINK: u32 = 0x00_1E_6F_D0;
const FIELD: u32 = 0x00_E4_EE_FA;
const FOCUS: u32 = 0x00_1E_6F_D0;
const PANEL: u32 = 0x00_F4_F6_F8;
const AUTHOR: &str = "Cyber Universe";

static mut PIXELS: [u32; W * H] = [0; W * H];

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: fisier prea mare ({} octeti)", path, size));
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

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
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
        return Err(format!("{}: scrierea nu a mers", path));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

/// Replaces `path` with `data` through a new file next to it, so a failed write leaves the old file whole.
fn replace(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{}.nou", path);
    write_new(&tmp, data)?;
    let _ = cyber_user::remove(path);
    let r = cyber_user::rename(&tmp, path);
    if r < 0 {
        return Err(format!("{}: {} (fisierul nou e in {})", path, error_text(r), tmp));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

/// The PDF date of now (D:YYYYMMDDHHmmSS), or "" without a clock.
fn pdf_date() -> String {
    match cyber_user::time() {
        Some(t) => format!("D:{:04}{:02}{:02}{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second),
        None => String::new(),
    }
}

fn kind_name(k: FieldKind) -> &'static str {
    match k {
        FieldKind::Text => "text",
        FieldKind::Check => "bifa",
        FieldKind::Radio => "alegere",
        FieldKind::Push => "buton",
        FieldKind::Choice => "lista",
        FieldKind::Signature => "semnatura",
        FieldKind::Other => "alt fel",
    }
}

fn annot_name(k: &str) -> &str {
    match k {
        "Text" => "notita",
        "Highlight" => "evidentiere",
        "Underline" => "subliniere",
        "StrikeOut" => "taiere",
        "FreeText" => "text pe pagina",
        "Link" => "legatura",
        "Widget" => "camp",
        "Ink" => "desen",
        "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" => "forma",
        "Stamp" => "stampila",
        "Popup" => "fereastra notitei",
        other => other,
    }
}

fn load(path: &str) -> Result<Doc, String> {
    let data = read_file(path)?;
    Doc::open(data).map_err(|e| format!("{}: {}", path, e))
}

struct Viewer {
    doc: Doc,
    name: String,
    /// P6-TUF-65: the whole path, for Kronos' summary (`k`).
    path: String,
    page: usize,
    glyphs: Vec<Glyph>,
    /// Pixels per point; None = fit the page's width.
    zoom: Option<f64>,
    scroll: (i64, i64),
    goto: Option<String>,
    /// P6-TUF-124: the page's annotations, the form's fields, the values typed (field index -> value), the notes
    /// waiting to be saved (page, text), the field being filled, the note being typed, the side list, the message.
    annots: Vec<Annot>,
    fields: Vec<Field>,
    values: alloc::collections::BTreeMap<usize, String>,
    notes: Vec<(usize, String)>,
    focus: Option<usize>,
    note: Option<String>,
    list: bool,
    status: String,
    leaving: bool,
}

impl Viewer {
    fn show(&mut self, i: usize) {
        self.page = i.min(self.doc.pages.len() - 1);
        self.glyphs = pdf::page_glyphs(&self.doc, self.page);
        self.annots = pdf_edit::annotations(&self.doc, self.page);
        self.scroll = (0, 0);
        println!("pdf: pagina {} din {}: {} litere", self.page + 1, self.doc.pages.len(), self.glyphs.len());
    }

    fn page_size(&self) -> (f64, f64) {
        let m = self.doc.pages[self.page].media;
        let (w, h) = (m[2] - m[0], m[3] - m[1]);
        if self.doc.pages[self.page].rotate.rem_euclid(180) == 90 { (h, w) } else { (w, h) }
    }

    fn scale(&self) -> f64 {
        self.zoom.unwrap_or_else(|| (W as f64 - 40.0) / self.page_size().0.max(1.0))
    }

    fn dirty(&self) -> bool {
        !self.values.is_empty() || !self.notes.is_empty()
    }

    fn value(&self, i: usize) -> String {
        self.values.get(&i).cloned().unwrap_or_else(|| self.fields[i].value.clone())
    }

    /// Tab: the next field that can be filled (on any page), its page shown.
    fn next_field(&mut self) {
        let n = self.fields.len();
        let start = self.focus.map(|f| f + 1).unwrap_or(0);
        for k in 0..n {
            let i = (start + k) % n;
            let f = &self.fields[i];
            if f.read_only || !matches!(f.kind, FieldKind::Text | FieldKind::Check | FieldKind::Radio | FieldKind::Choice) {
                continue;
            }
            let (page, line) = (f.widgets.first().and_then(|w| w.1), format!("pdf: campul {} ({}) = \"{}\"", f.name, kind_name(f.kind), self.value(i)));
            if let Some(p) = page.filter(|p| *p != self.page) {
                self.show(p);
            }
            self.focus = Some(i);
            println!("{}", line);
            return;
        }
        self.status = String::from("documentul nu are campuri de completat");
    }

    /// The keys while a field is being filled. False = leave the field.
    fn field_key(&mut self, i: usize, k: char) -> bool {
        let kind = self.fields[i].kind;
        match k {
            '\u{1b}' | '\n' => {
                println!("pdf: campul {} = \"{}\"", self.fields[i].name, self.value(i));
                return false;
            }
            '\t' => {
                self.next_field();
                return true;
            }
            _ => {}
        }
        if matches!(kind, FieldKind::Check | FieldKind::Radio) {
            if k == ' ' {
                let on = self.value(i) != "Off" && !self.value(i).is_empty();
                let v = if on { String::from("Off") } else { self.fields[i].options.first().cloned().unwrap_or(String::from("Yes")) };
                self.values.insert(i, v);
            }
            return true;
        }
        let mut v = self.value(i);
        match k {
            '\u{8}' => {
                v.pop();
            }
            c if cyber_user::text::typed(c) && v.chars().count() < 500 => v.push(c),
            _ => return true,
        }
        self.values.insert(i, v);
        true
    }

    /// Ctrl+S: the typed values and the new notes appended to the file, which is then read again.
    fn save(&mut self) {
        if !self.dirty() {
            self.status = String::from("nimic de salvat");
            return;
        }
        let mut u = Update::new(&self.doc);
        let date = pdf_date();
        let mut result = Ok(());
        for (i, v) in &self.values {
            let f = &self.fields[*i];
            let v = if matches!(f.kind, FieldKind::Check | FieldKind::Radio) && v == "Off" { "nu" } else { v.as_str() };
            if let Err(e) = u.set_field(f, v) {
                result = Err(e);
                break;
            }
        }
        if result.is_ok() {
            for (p, text) in &self.notes {
                let top = self.doc.pages[*p].media;
                if let Err(e) = u.add_note(*p, top[0] + 24.0, top[3] - 24.0, text, AUTHOR, &date) {
                    result = Err(e);
                    break;
                }
            }
        }
        let bytes = result.and_then(|_| u.finish());
        let saved = bytes.and_then(|b| replace(&self.path, &b).map(|_| b));
        match saved.and_then(|b| Doc::open(b)) {
            Ok(doc) => {
                let (n, m) = (self.values.len(), self.notes.len());
                self.doc = doc;
                self.fields = pdf_edit::fields(&self.doc);
                self.values.clear();
                self.notes.clear();
                self.leaving = false;
                let page = self.page;
                self.show(page);
                self.status = format!("salvat: {} campuri, {} notite adaugate la {}", n, m, self.name);
            }
            Err(e) => self.status = format!("nu am salvat: {}", e),
        }
        println!("pdf: {}", self.status);
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        if let Some(n) = &mut self.note {
            match k {
                '\n' => {
                    let text = n.trim().to_string();
                    self.note = None;
                    if !text.is_empty() {
                        println!("pdf: notita noua pe pagina {}: \"{}\"", self.page + 1, text);
                        self.notes.push((self.page, text));
                        self.status = String::from("notita pusa; Ctrl+S o salveaza in fisier");
                    }
                }
                '\u{1b}' => self.note = None,
                '\u{8}' => {
                    n.pop();
                }
                c if cyber_user::text::typed(c) && n.chars().count() < 500 => n.push(c),
                _ => {}
            }
            return true;
        }
        if let Some(i) = self.focus {
            if !self.field_key(i, k) {
                self.focus = None;
            }
            return true;
        }
        if k == '\u{1b}' || k == 'q' {
            if self.dirty() && !self.leaving {
                self.leaving = true;
                self.status = String::from("nu e salvat: Ctrl+S salveaza; Esc inca o data = iesi fara salvare");
                return true;
            }
            return false;
        }
        match k {
            '\t' => {
                self.next_field();
                return true;
            }
            'c' => {
                self.note = Some(String::new());
                return true;
            }
            'a' => {
                self.list = !self.list;
                return true;
            }
            _ => {}
        }
        if let Some(g) = &mut self.goto {
            match k {
                '0'..='9' if g.len() < 6 => g.push(k),
                '\u{8}' => {
                    g.pop();
                }
                '\n' => {
                    let n = g.parse::<usize>().unwrap_or(0);
                    self.goto = None;
                    if n >= 1 {
                        self.show(n - 1);
                    }
                }
                _ => self.goto = None,
            }
            return true;
        }
        let s = self.scale();
        match k {
            'n' | ' ' if self.page + 1 < self.doc.pages.len() => self.show(self.page + 1),
            'p' | '\u{8}' if self.page > 0 => self.show(self.page - 1),
            '+' | '=' => self.zoom = Some((s * 1.25).min(8.0)),
            '-' => self.zoom = Some((s / 1.25).max(0.2)),
            '0' => {
                self.zoom = None;
                self.scroll = (0, 0);
            }
            'g' => self.goto = Some(String::new()),
            // P6-TUF-65 (coada #63): Kronos summarises the document in its own window.
            'k' => {
                let r = cyber_user::spawn_with("/bin/kronos", &format!("--rezuma={}", self.path));
                println!("pdf: k: rezumatul cu Kronos{}", if r < 0 { format!(" nu porneste: {}", error_text(r)) } else { String::new() });
            }
            KEY_DOWN => self.scroll.1 += 80,
            KEY_UP => self.scroll.1 -= 80,
            KEY_RIGHT => self.scroll.0 += 80,
            KEY_LEFT => self.scroll.0 -= 80,
            _ => {}
        }
        true
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, VIEW_H, BG);
        let s = self.scale();
        let (pw, ph) = self.page_size();
        let (sw, sh) = ((pw * s) as i64, (ph * s) as i64);
        let max_y = (sh + 40 - VIEW_H as i64).max(0);
        let max_x = (sw + 40 - W as i64).max(0);
        self.scroll = (self.scroll.0.clamp(0, max_x), self.scroll.1.clamp(0, max_y));
        let left = if sw + 40 <= W as i64 { (W as i64 - sw) / 2 } else { 20 - self.scroll.0 };
        let top = 20 - self.scroll.1;
        let clip = |v: i64, hi: usize| v.clamp(0, hi as i64) as usize;
        let (x0, y0, x1, y1) = (clip(left, W), clip(top, VIEW_H), clip(left + sw, W), clip(top + sh, VIEW_H));
        if x1 > x0 && y1 > y0 {
            c.fill(clip(left + 4, W), clip(top + 4, VIEW_H), x1.saturating_sub(clip(left + 4, W)) + 4, y1.saturating_sub(clip(top + 4, VIEW_H)) + 4, SHADOW);
            c.fill(x0, y0, x1 - x0, y1 - y0, PAPER);
        }
        let page = &self.doc.pages[self.page];
        let m = page.media;
        let rot = page.rotate.rem_euclid(360);
        // A point of the page -> a pixel of the window.
        let at = |x: f64, y: f64| -> (i64, i64) {
            let (px, py) = (x - m[0], y - m[1]);
            let (rx, ry) = match rot {
                90 => (py, px),
                180 => (pw - px, py),
                270 => (pw - py, ph - px),
                _ => (px, ph - py),
            };
            let (rx, ry) = if rot == 90 || rot == 180 { (rx, ph - ry) } else { (rx, ry) };
            (left + (rx * s) as i64, top + (ry * s) as i64)
        };
        let boxed = |r: [f64; 4]| -> Option<(usize, usize, usize, usize)> {
            let (a, b) = (at(r[0], r[1]), at(r[2], r[3]));
            let (x0, x1) = (a.0.min(b.0).clamp(0, W as i64), a.0.max(b.0).clamp(0, W as i64));
            let (y0, y1) = (a.1.min(b.1).clamp(0, VIEW_H as i64), a.1.max(b.1).clamp(0, VIEW_H as i64));
            if x1 <= x0 || y1 <= y0 {
                return None;
            }
            Some((x0 as usize, y0 as usize, (x1 - x0) as usize, (y1 - y0) as usize))
        };
        let outline = |c: &mut Canvas, (x, y, w, h): (usize, usize, usize, usize), color: u32, t: usize| {
            c.fill(x, y, w, t.min(h), color);
            c.fill(x, (y + h).saturating_sub(t), w, t.min(h), color);
            c.fill(x, y, t.min(w), h, color);
            c.fill((x + w).saturating_sub(t), y, t.min(w), h, color);
        };
        for a in &self.annots {
            if matches!(a.kind.as_str(), "Highlight") {
                if let Some(b) = boxed(a.rect) {
                    c.fill(b.0, b.1, b.2, b.3, MARK);
                }
            }
        }
        for g in &self.glyphs {
            // PDF space (y up, from the media box) -> the page turned by /Rotate -> pixels.
            let (px, py) = (g.x - m[0], g.y - m[1]);
            let (rx, ry) = match rot {
                90 => (py, px),
                180 => (pw - px, py),
                270 => (pw - py, ph - px),
                _ => (px, ph - py),
            };
            let (rx, ry) = if rot == 90 || rot == 180 { (rx, ph - ry) } else { (rx, ry) };
            let px_size = g.size * s;
            // Our font: 5 x 7 pixels for the capitals, so the scale is chosen by the glyph's width on the page.
            let k = ((g.w.max(g.size * 0.45) * s) / (GLYPH_W as f64 + 1.0)).max(1.0) as usize;
            let k = k.min((px_size / 7.0).max(1.0) as usize).max(1);
            let x = left + (rx * s) as i64;
            let y = top + (ry * s) as i64 - 7 * k as i64 - 1;
            if x < 0 || y < 0 || x >= W as i64 || y + 10 * k as i64 >= VIEW_H as i64 {
                continue;
            }
            c.text(x as usize, y as usize, &g.text, INK, k);
        }
        let names: alloc::collections::BTreeMap<u32, usize> =
            self.fields.iter().enumerate().flat_map(|(i, f)| f.widgets.iter().map(move |w| (w.0, i))).collect();
        for a in &self.annots {
            let Some(b) = boxed(a.rect) else { continue };
            match a.kind.as_str() {
                "Highlight" => {}
                "Text" => {
                    c.fill(b.0, b.1, 14.min(b.2.max(14)), 14, NOTE);
                    outline(c, (b.0, b.1, 14, 14), INK, 1);
                }
                "Link" => c.fill(b.0, (b.1 + b.3).saturating_sub(2), b.2, 2, LINK),
                "Widget" => {
                    let i = a.num.and_then(|n| names.get(&n).copied());
                    c.fill(b.0, b.1, b.2, b.3, FIELD);
                    let focused = i.is_some() && i == self.focus;
                    outline(c, b, if focused { FOCUS } else { SHADOW }, if focused { 2 } else { 1 });
                    if let Some(i) = i {
                        let v = self.value(i);
                        let shown = match self.fields[i].kind {
                            FieldKind::Check | FieldKind::Radio => String::from(if v.is_empty() || v == "Off" { "" } else { "X" }),
                            _ if focused => format!("{}_", v),
                            _ => v,
                        };
                        let k = if b.3 >= 22 { 2 } else { 1 };
                        let room = (b.2.saturating_sub(6)) / ((GLYPH_W + 1) * k);
                        let tail: String = shown.chars().rev().take(room).collect::<Vec<_>>().into_iter().rev().collect();
                        if b.3 >= 9 {
                            c.text(b.0 + 3, b.1 + (b.3.saturating_sub(7 * k)) / 2, &tail, INK, k);
                        }
                    }
                }
                _ => outline(c, b, SHADOW, 1),
            }
        }
        // The notes typed and not saved yet: at the page's top left, like the saved ones.
        for (p, _) in &self.notes {
            if *p == self.page {
                let (x, y) = at(m[0] + 24.0, m[3] - 24.0);
                if x >= 0 && y >= 0 && (x as usize) + 14 < W && (y as usize) + 14 < VIEW_H {
                    c.fill(x as usize, y as usize, 14, 14, NOTE);
                    outline(c, (x as usize, y as usize, 14, 14), INK, 1);
                }
            }
        }
        if self.list {
            let pw = 300;
            c.fill(W - pw, 0, pw, VIEW_H, PANEL);
            c.fill(W - pw, 0, 1, VIEW_H, SHADOW);
            c.text(W - pw + 10, 10, &format!("Pagina {}: {} adnotari", self.page + 1, self.annots.len()), TEXT, 1);
            let mut y = 30;
            for a in self.annots.iter().filter(|a| a.kind != "Popup") {
                if y + 24 > VIEW_H {
                    break;
                }
                let what = match &a.field {
                    Some(f) => format!("{}: {}", annot_name(&a.kind), f),
                    None => String::from(annot_name(&a.kind)),
                };
                c.text(W - pw + 10, y, &what.chars().take(46).collect::<String>(), TEXT, 1);
                let field = a.num.and_then(|n| names.get(&n).copied());
                let detail = match field {
                    Some(i) => format!("= {}", self.value(i)),
                    None if a.author.is_empty() => a.contents.clone(),
                    None => format!("{} ({})", a.contents, a.author),
                };
                c.text(W - pw + 18, y + 11, &detail.chars().take(45).collect::<String>(), SHADOW, 1);
                y += 26;
            }
            for (p, t) in &self.notes {
                if *p == self.page && y + 24 <= VIEW_H {
                    c.text(W - pw + 10, y, "notita (nesalvata)", TEXT, 1);
                    c.text(W - pw + 18, y + 11, &t.chars().take(45).collect::<String>(), SHADOW, 1);
                    y += 26;
                }
            }
        }
        c.fill(0, VIEW_H, W, BAR_H, BAR);
        let info = match (&self.goto, &self.note, self.focus) {
            (Some(g), _, _) => format!("mergi la pagina: {}_  (Enter)", g),
            (_, Some(n), _) => format!("notita: {}_   (Enter = pune notita, Esc = renunta)", n),
            (_, _, Some(i)) => format!(
                "campul {} ({}): {}   Tab urmatorul, Enter/Esc gata{}",
                self.fields[i].name,
                kind_name(self.fields[i].kind),
                if matches!(self.fields[i].kind, FieldKind::Check | FieldKind::Radio) { "Spatiu bifeaza" } else { "scrie valoarea" },
                if self.dirty() { ", Ctrl+S salveaza" } else { "" }
            ),
            _ if !self.status.is_empty() => format!("{}   {}", self.name, self.status),
            _ => format!(
                "{}   pagina {} / {}   {}%   n/p  +/-/0  g salt  Tab campuri  c notita  a lista  k rezumat{}",
                self.name,
                self.page + 1,
                self.doc.pages.len(),
                (s * 100.0 * 72.0 / 96.0) as u32,
                if self.doc.repaired { "   (fisier reparat la citire)" } else { "" }
            ),
        };
        c.text(8, VIEW_H + 9, &info, TEXT, 1);
        win.present_all(c);
    }
}

fn info(path: &str) -> Result<String, String> {
    let doc = load(path)?;
    let m = doc.pages[0].media;
    let mut s = format!("pdf: {}: PDF {}, {} pagini, prima {}x{} pt", path, doc.version, doc.pages.len(), (m[2] - m[0]) as i64, (m[3] - m[1]) as i64);
    for (key, label) in [("Title", "titlu"), ("Author", "autor"), ("Producer", "facut cu")] {
        if let Some(v) = doc.info(key).filter(|v| !v.trim().is_empty()) {
            s.push_str(&format!(", {} \"{}\"", label, v.trim()));
        }
    }
    if doc.repaired {
        s.push_str(", tabela xref stricata: obiectele gasite prin cautare");
    }
    Ok(s)
}

fn text(path: &str, page: Option<usize>) -> Result<String, String> {
    let doc = load(path)?;
    let pages: Vec<usize> = match page {
        Some(p) if p >= 1 && p <= doc.pages.len() => alloc::vec![p - 1],
        Some(p) => return Err(format!("{}: nu exista pagina {} (sunt {})", path, p, doc.pages.len())),
        None => (0..doc.pages.len()).collect(),
    };
    let mut out = String::new();
    for i in pages {
        out.push_str(&format!("--- pagina {} ---\n", i + 1));
        for line in pdf::page_lines(&pdf::page_glyphs(&doc, i)) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    Ok(out)
}

fn annotations_cli(path: &str) -> Result<String, String> {
    let doc = load(path)?;
    let mut out = String::new();
    let mut total = 0;
    for i in 0..doc.pages.len() {
        for a in pdf_edit::annotations(&doc, i) {
            if a.kind == "Popup" {
                continue;
            }
            total += 1;
            out.push_str(&format!("pdf: pagina {}: {}", i + 1, annot_name(&a.kind)));
            if let Some(f) = &a.field {
                out.push_str(&format!(" {}", f));
            }
            if !a.contents.is_empty() {
                out.push_str(&format!(" \"{}\"", a.contents));
            }
            if !a.author.is_empty() && a.field.is_none() {
                out.push_str(&format!(" ({})", a.author));
            }
            out.push('\n');
        }
    }
    let fields = pdf_edit::fields(&doc);
    for f in &fields {
        out.push_str(&format!("pdf: camp {} ({}{}) = \"{}\"\n", f.name, kind_name(f.kind), if f.read_only { ", doar citire" } else { "" }, f.value));
    }
    out.push_str(&format!("pdf: {}: {} adnotari, {} campuri", path, total, fields.len()));
    Ok(out)
}

/// `completeaza` / `nota`: the update appended, written to `--in <file>` or over the file itself.
fn update_cli(path: &str, rest: &[&str], note: bool) -> Result<String, String> {
    let (rest, to) = match rest.iter().position(|a| *a == "--in") {
        Some(i) => (&rest[..i], rest.get(i + 1).copied()),
        None => (rest, None),
    };
    let doc = load(path)?;
    let mut u = Update::new(&doc);
    let what = if note {
        let page = rest.first().and_then(|p| p.parse::<usize>().ok()).filter(|p| *p >= 1 && *p <= doc.pages.len())
            .ok_or_else(|| format!("pagina trebuie sa fie intre 1 si {}", doc.pages.len()))?;
        let text = rest[1..].join(" ");
        if text.trim().is_empty() {
            return Err(String::from("notita nu are text"));
        }
        let m = doc.pages[page - 1].media;
        u.add_note(page - 1, m[0] + 24.0, m[3] - 24.0, text.trim(), AUTHOR, &pdf_date())?;
        format!("o notita pe pagina {}", page)
    } else {
        let fields = pdf_edit::fields(&doc);
        if rest.is_empty() {
            return Err(String::from("lipseste <camp>=<valoare>"));
        }
        for a in rest {
            let (name, value) = a.split_once('=').ok_or_else(|| format!("\"{}\" nu e de forma camp=valoare", a))?;
            let f = fields.iter().find(|f| f.name == name).ok_or_else(|| format!("documentul nu are campul {}", name))?;
            u.set_field(f, value)?;
        }
        format!("{} campuri completate", rest.len())
    };
    let bytes = u.finish()?;
    let dest = to.unwrap_or(path);
    if to.is_some() {
        write_new(dest, &bytes)?;
    } else {
        replace(dest, &bytes)?;
    }
    Ok(format!("pdf: {}: {}, adaugat la sfarsitul fisierului (inceputul lui neschimbat), scris in {}", path, what, dest))
}

fn cli(args: &[&str]) -> i64 {
    let r = match args {
        ["adnotari", path] => annotations_cli(path),
        ["completeaza", path, rest @ ..] => update_cli(path, rest, false),
        ["nota", path, rest @ ..] => update_cli(path, rest, true),
        ["info", path] => info(path),
        ["text", path, rest @ ..] => {
            let mut page = None;
            let mut to = None;
            let mut i = 0;
            while i < rest.len() {
                if rest[i] == "--in" {
                    to = rest.get(i + 1).copied();
                    i += 2;
                } else {
                    page = rest[i].parse::<usize>().ok().or(Some(0));
                    i += 1;
                }
            }
            text(path, page).and_then(|t| match to {
                Some(f) => write_new(f, t.as_bytes()).map(|_| format!("pdf: textul din {} scris in {} ({} octeti)", path, f, t.len())),
                None => Ok(t.trim_end().to_string()),
            })
        }
        _ => Err(String::from("folosire: pdf <fisier> | pdf info <fisier> | pdf text <fisier> [pagina] [--in <fisier.txt>] | pdf adnotari <fisier> | pdf completeaza <fisier> <camp>=<valoare>... [--in <nou.pdf>] | pdf nota <fisier> <pagina> <text> [--in <nou.pdf>]")),
    };
    match r {
        Ok(s) => {
            println!("{}", s);
            0
        }
        Err(e) => {
            println!("pdf: {}", e);
            1
        }
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.len() != 1 {
        return cli(&args);
    }
    let path = args[0];
    let doc = match load(path) {
        Ok(d) => d,
        Err(e) => {
            println!("pdf: {}", e);
            return 1;
        }
    };
    let win = match Window::open("PDF", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("pdf: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    let fields = pdf_edit::fields(&doc);
    let mut v = Viewer {
        doc,
        name,
        path: path.to_string(),
        page: 0,
        glyphs: Vec::new(),
        zoom: None,
        scroll: (0, 0),
        goto: None,
        annots: Vec::new(),
        fields,
        values: alloc::collections::BTreeMap::new(),
        notes: Vec::new(),
        focus: None,
        note: None,
        list: false,
        status: String::new(),
        leaving: false,
    };
    v.show(0);
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => v.key(k),
            Event::Ctrl('s') => {
                v.save();
                true
            }
            _ => true,
        };
        if !go_on {
            break;
        }
        v.draw(&mut c, &win);
    }
    0
}
