//! The window browser (P6-TUF-51, coada #49 of the TUF lab = O4 a): simple pages in a window, without JavaScript.
//! The page comes from the same pieces as /bin/web (html.rs with the window marks, http_client.rs: HTTPS only with a
//! checked certificate, web_get.rs); titles are big, links blue and underlined (a click opens them), pictures (PNG,
//! JPEG, BMP) stand in the page, form fields are filled in the address bar and sent with Enter.
//!   navigator [adresa]          without an address: the home page (bookmarks and the latest pages visited)
//! Bar: Inapoi, Inainte, Reincarca, Acasa, the address (a click or Ctrl+L to write; Enter opens), Semn (bookmark).
//! Keys on the page: Up/Down, Home/End, Space = one screen down, Backspace = back, Tab = next link, Enter = open it,
//! Ctrl+D = bookmark, Esc = close. A link to a file that is not a page (or sent as an attachment) is downloaded to
//! /usb/primite/ (/disk/primite/ when the stick cannot be written), never over another file, never started;
//! each one is noted in `.de-pe-internet.txt` of that folder ("downloaded from the internet").
//! v2 (P6-TUF-90, coada #95): basic CSS drawn (colours, backgrounds, bold / italic / underlined / struck text, centred
//! and right-aligned blocks), tables in columns with lines between the cells, and tabs: a strip under the bar, at most
//! 6; Ctrl+T = a new tab, Ctrl+W = close it, Ctrl+J / Ctrl+K = next / previous (as in the terminal), a right click on a
//! link opens it in a new tab.
//! Cookies are not kept at all (none sent, none saved); passwords are never saved.
//! Test option: --adresa A (connect to A instead of resolving the name), as /bin/web.
//! Inspiration (ideas only): simple graphical and text browsers; WHATWG HTML and RFC 9110/6266 as references.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../http_client.rs"]
#[allow(dead_code)]
mod http_client;
#[path = "../html.rs"]
#[allow(dead_code)]
mod html;
#[path = "../web_get.rs"]
mod web_get;
#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../jpeg.rs"]
#[allow(dead_code)]
mod jpeg;
#[path = "../bmp.rs"]
#[allow(dead_code)]
mod bmp;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(56 * 1024 * 1024);

const W: usize = 960;
const H: usize = 660;
const BAR_H: usize = 40;
const STATUS_H: usize = 20;
const MARGIN: usize = 16;
/// P6-TUF-90: the strip of tabs under the bar.
const TAB_H: usize = 24;
const MAX_TABS: usize = 6;
const PAGE_Y: usize = BAR_H + TAB_H + 6;
const PAGE_H: usize = H - PAGE_Y - STATUS_H;
const SCROLLBAR: usize = 10;
/// Characters per line of text (letters at scale 2 = 12 px).
const COLS: usize = (W - 2 * MARGIN - SCROLLBAR) / 12;
const LINE_H: usize = 22;
const HOME: &str = "acasa:";
/// The largest page and picture read, and the largest download (all kept in memory in this first version).
const MAX_PAGE: usize = 2 * 1024 * 1024;
const MAX_PICTURE: usize = 4 * 1024 * 1024;
const MAX_DOWNLOAD: usize = 16 * 1024 * 1024;
const MAX_PICTURES: usize = 40;
const PIC_MAX_H: usize = 420;

const BG: u32 = 0x00_FF_FF_FF;
const BAR: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BLUE: u32 = 0x00_1A_5F_B4;
const LINK: u32 = 0x00_1A_5F_B4;
const FIELD: u32 = 0x00_E8_F0_FA;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const FOCUS: u32 = 0x00_C8_DC_F0;
const WARN: u32 = 0x00_B0_30_20;
const GRID: u32 = 0x00_B8_C4_D0;

/// The buttons of the bar: label, x, width; the address box is between them.
const BUTTONS: [(&str, usize, usize); 5] = [("<", 6, 30), (">", 40, 30), ("Reincarca", 74, 66), ("Acasa", 144, 48), ("Semn", W - 54, 48)];
const ADDR_X: usize = 198;
const ADDR_W: usize = W - 54 - 6 - ADDR_X;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// What a piece of the page does when clicked.
#[derive(Clone, PartialEq, Debug)]
enum Target {
    Link(usize),
    Field(usize, String),
    Submit(usize),
}

/// A piece of a line: its text, and what it does.
struct Seg {
    text: String,
    target: Option<Target>,
    /// P6-TUF-90: its style (a number in `Page::styles`), and whether it is the gap between two table cells.
    style: usize,
    sep: bool,
}

enum RowKind {
    Text(Vec<Seg>),
    Heading(u8, Vec<Seg>),
    /// Picture number (from 0) and its alt text; the link it opens, if it is inside one.
    Picture(usize, String, Option<usize>),
    /// P6-TUF-90: a ruled line of a table, so many letters wide.
    Rule(usize),
}

struct Row {
    kind: RowKind,
    indent: usize,
    /// P6-TUF-90: the style of the block the line is in (its background and alignment), 0 = none.
    block: usize,
    /// A line of a table in columns (its letters stay where they are: the link numbers become spaces).
    table: bool,
}

/// A decoded picture, already made small enough for the page.
struct Pic {
    w: usize,
    h: usize,
    px: Vec<u32>,
}

struct Page {
    url: String,
    title: String,
    rows: Vec<Row>,
    links: Vec<String>,
    images: Vec<String>,
    forms: Vec<html::Form>,
    /// Pictures: not tried yet (None), failed (Some(None)), decoded.
    pics: Vec<Option<Option<Pic>>>,
    /// A warning page (certificate, network...): drawn in red.
    error: bool,
    /// P6-TUF-90: the styles of the page (html::Doc::styles), its own background, its tables in columns.
    styles: Vec<html::Style>,
    page_bg: Option<u32>,
    tables: usize,
}

/// P6-TUF-90: a tab not shown: its page (pictures let go), its history and where it was.
struct Tab {
    page: Page,
    back: Vec<String>,
    forward: Vec<String>,
    scroll: usize,
    chosen: Option<Target>,
}

fn empty_page() -> Page {
    Page { url: String::from(HOME), title: String::new(), rows: Vec::new(), links: Vec::new(), images: Vec::new(), forms: Vec::new(), pics: Vec::new(), error: false, styles: Vec::new(), page_bg: None, tables: 0 }
}

/// Where the bar's text box is used: the address, or a form field (form, field name).
#[derive(PartialEq)]
enum Edit {
    None,
    Address,
    Field(usize, String),
}

struct Browser {
    page: Page,
    back: Vec<String>,
    forward: Vec<String>,
    scroll: usize,
    edit: Edit,
    input: String,
    /// The link, field or button chosen with Tab.
    chosen: Option<Target>,
    status: String,
    address: Option<String>,
    /// Clickable places of the last drawing: x, y, w, h (window coordinates), target.
    spots: Vec<(usize, usize, usize, usize, Target)>,
    /// The height of the whole page as last laid out.
    total_h: usize,
    /// P6-TUF-90: the tabs; the one shown (`active`) is None there, its state is in the fields above.
    tabs: Vec<Option<Tab>>,
    active: usize,
}

/// The settings folder (stick first), as the settings use it.
/// True when `dir` is a folder, made now if it was missing (stat gives E_IS_DIR for folders).
fn have_dir(dir: &str) -> bool {
    cyber_user::stat(dir) == cyber_user::E_IS_DIR || cyber_user::create(dir, true) >= 0
}

fn config_dir() -> &'static str {
    if have_dir("/usb/config") {
        "/usb/config"
    } else {
        have_dir("/disk/config");
        "/disk/config"
    }
}

fn read_text(path: &str) -> String {
    read_all(path, 1024 * 1024).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn read_all(path: &str, max: usize) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 32 * 1024];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 || out.len() > max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    Some(out)
}

/// Writes a whole file (through `<path>.nou`, so a full disk leaves the old one).
fn write_all(path: &str, data: &[u8]) -> Result<(), i64> {
    let fresh = format!("{}.nou", path);
    let _ = cyber_user::remove(&fresh);
    let r = cyber_user::create(&fresh, false);
    let fd = if r < 0 { r } else { cyber_user::open(&fresh) };
    if fd < 0 {
        return Err(fd);
    }
    let mut done = 0;
    while done < data.len() {
        let n = cyber_user::write(fd as u64, &data[done..data.len().min(done + 64 * 1024)]);
        if n <= 0 {
            break;
        }
        done += n as usize;
    }
    cyber_user::close(fd);
    if done != data.len() {
        let _ = cyber_user::remove(&fresh);
        return Err(-10);
    }
    let r = cyber_user::remove(path);
    let r = if r < 0 && r != cyber_user::E_NOT_FOUND { r } else { cyber_user::rename(&fresh, path) };
    if r < 0 { Err(r) } else { Ok(()) }
}

/// An address as typed made into one we can open: a bare name gets https://.
fn normalise(typed: &str) -> String {
    let t = typed.trim();
    if t == HOME || t.starts_with("http://") || t.starts_with("https://") {
        return String::from(t);
    }
    let mut s = String::from("https://");
    s.push_str(t);
    if !t.contains('/') {
        s.push('/');
    }
    s
}

/// Whether `c` is one of the marks html.rs puts in the lines (they take no room).
fn is_mark(c: char) -> bool {
    ('\u{E000}'..='\u{E0FF}').contains(&c)
}

/// The lines of a rendered page made into rows with their pieces (links found, the ` [N]` numbers hidden, the style
/// marks followed).
fn rows_of(doc: &html::Doc) -> Vec<Row> {
    // The text of all lines with a '\n' between them, each letter with its link number (when inside a link) and, in a
    // table in columns, the cell it is in (a link is never spread over two cells).
    let mut chars: Vec<char> = Vec::new();
    let mut cell_of: Vec<usize> = Vec::new();
    for l in &doc.lines {
        let table = l.trim_start_matches(' ').starts_with(html::TABLE_ROW);
        let mut cell = 0;
        for c in l.chars() {
            if c == html::CELL {
                cell += 1;
            }
            chars.push(c);
            cell_of.push(if table { cell } else { usize::MAX });
        }
        chars.push('\n');
        cell_of.push(usize::MAX);
    }
    let mut link_of: Vec<Option<usize>> = alloc::vec![None; chars.len()];
    let mut hide: Vec<bool> = alloc::vec![false; chars.len()];
    // The links open, by cell.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            html::LINK_START => {
                open.retain(|o| o.0 != cell_of[i]);
                open.push((cell_of[i], i));
            }
            html::LINK_END => {
                // Its number: "[N]" right after it (or " [N]", maybe on the next line).
                let mut j = i + 1;
                while j < chars.len() && (chars[j] == ' ' || chars[j] == '\n') {
                    j += 1;
                }
                let mut k = j;
                let mut n = 0usize;
                if chars.get(k) == Some(&'[') {
                    k += 1;
                    while let Some(d) = chars.get(k).and_then(|c| c.to_digit(10)) {
                        n = n * 10 + d as usize;
                        k += 1;
                    }
                }
                if chars.get(k) == Some(&']') && n > 0 {
                    let cell = cell_of[i];
                    let start = open.iter().position(|o| o.0 == cell).map_or(i, |p| open.remove(p).1);
                    for (p, slot) in link_of.iter_mut().enumerate().take(i).skip(start) {
                        if chars[p] != '\n' && cell_of[p] == cell {
                            *slot = Some(n - 1);
                        }
                    }
                    for (p, h) in hide.iter_mut().enumerate().take(k + 1).skip(i + 1) {
                        if chars[p] != '\n' {
                            *h = true;
                        }
                    }
                    // A link with no text (a picture only) keeps its number visible.
                    if (start + 1..i).all(|p| chars[p] == ' ' || chars[p] == '\n' || is_mark(chars[p]) || cell_of[p] != cell) {
                        for p in j..=k {
                            hide[p] = false;
                            link_of[p] = Some(n - 1);
                        }
                    }
                    i = k;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let mut rows = Vec::new();
    let mut start = 0;
    // The style the text has at this point (it goes on from line to line).
    let mut style = 0usize;
    for l in &doc.lines {
        let n = l.chars().count();
        let range = start..start + n;
        start += n + 1;
        let indent = l.chars().take_while(|&c| c == ' ').count();
        let mut body: Vec<usize> = range.clone().skip(indent).collect();
        let (mut block, mut table) = (0, false);
        loop {
            match body.first().map(|&p| chars[p]) {
                Some(html::BLOCK) => {
                    block = body.get(1).and_then(|&p| html::style_of(chars[p])).unwrap_or(0);
                    body.drain(..body.len().min(2));
                }
                Some(html::TABLE_ROW) => {
                    table = true;
                    body.remove(0);
                }
                _ => break,
            }
        }
        let first = body.first().map(|&p| chars[p]);
        if first == Some(html::TABLE_RULE) {
            let width: String = body.iter().skip(1).map(|&p| chars[p]).collect();
            rows.push(Row { kind: RowKind::Rule(width.parse().unwrap_or(0)), indent, block: 0, table: true });
            continue;
        }
        if first == Some(html::IMAGE) {
            let rest: String = body.iter().skip(1).map(|&p| chars[p]).collect();
            let (num, alt) = rest.split_once(html::IMAGE).unwrap_or((&rest, ""));
            let n = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
            rows.push(Row { kind: RowKind::Picture(n, String::from(alt), body.first().and_then(|&p| link_of[p])), indent, block, table: false });
            continue;
        }
        let (level, skip) = if first == Some(html::HEADING) {
            (body.get(1).and_then(|&p| chars[p].to_digit(10)).unwrap_or(1) as u8, 2)
        } else {
            (0, 0)
        };
        let mut segs: Vec<Seg> = Vec::new();
        for &p in body.iter().skip(skip) {
            let c = chars[p];
            if let Some(st) = html::style_of(c) {
                style = st;
                continue;
            }
            if c == html::CELL {
                segs.push(Seg { text: String::new(), target: None, style, sep: true });
                continue;
            }
            let (c, target) = if hide[p] {
                // In a table the hidden number keeps its room, so the columns stay straight.
                if !table {
                    continue;
                }
                (' ', None)
            } else if is_mark(c) {
                continue;
            } else {
                (c, link_of[p].map(Target::Link))
            };
            match segs.last_mut() {
                Some(s) if !s.sep && s.target == target && s.style == style => s.text.push(c),
                _ => segs.push(Seg { text: c.to_string(), target, style, sep: false }),
            }
        }
        // Form pieces in plain text: "[F1.nume: valoare]" (a field) and "[F1: buton ...]" (send).
        let segs = form_pieces(segs);
        rows.push(Row { kind: if level > 0 { RowKind::Heading(level, segs) } else { RowKind::Text(segs) }, indent, block, table });
    }
    rows
}

/// Splits the plain pieces of a line at the form marks of html.rs and gives them their targets.
fn form_pieces(segs: Vec<Seg>) -> Vec<Seg> {
    let mut out = Vec::new();
    for s in segs {
        if s.target.is_some() || s.sep || !s.text.contains("[F") {
            out.push(s);
            continue;
        }
        let style = s.style;
        let mut rest = s.text.as_str();
        while let Some(a) = rest.find("[F") {
            let Some(b) = rest[a..].find(']').map(|b| a + b) else { break };
            let inner = &rest[a + 2..b];
            let digits = inner.chars().take_while(|c| c.is_ascii_digit()).count();
            let form = inner[..digits].parse::<usize>().ok().filter(|&f| f > 0);
            let after = &inner[digits..];
            let target = match (form, after.chars().next()) {
                (Some(f), Some('.')) => after[1..].split_once(':').map(|(name, _)| Target::Field(f - 1, String::from(name))),
                (Some(f), Some(':')) if after.contains("buton") => Some(Target::Submit(f - 1)),
                _ => None,
            };
            let Some(t) = target else {
                out.push(Seg { text: String::from(&rest[..b + 1]), target: None, style, sep: false });
                rest = &rest[b + 1..];
                continue;
            };
            if a > 0 {
                out.push(Seg { text: String::from(&rest[..a]), target: None, style, sep: false });
            }
            out.push(Seg { text: String::from(&rest[a..b + 1]), target: Some(t), style, sep: false });
            rest = &rest[b + 1..];
        }
        if !rest.is_empty() {
            out.push(Seg { text: String::from(rest), target: None, style, sep: false });
        }
    }
    out
}

/// A picture made small enough: at most the page's width and `PIC_MAX_H` high (every n-th pixel).
fn shrink(p: png::Picture) -> Pic {
    let max_w = W - 2 * MARGIN - SCROLLBAR;
    let step = p.width.div_ceil(max_w).max(p.height.div_ceil(PIC_MAX_H)).max(1);
    let (w, h) = (p.width.div_ceil(step), p.height.div_ceil(step));
    let mut px = alloc::vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            px[y * w + x] = p.pixels[(y * step).min(p.height - 1) * p.width + (x * step).min(p.width - 1)];
        }
    }
    Pic { w, h, px }
}

fn decode_picture(data: &[u8]) -> Result<png::Picture, String> {
    if png::is_png(data) {
        png::decode(data)
    } else if jpeg::is_jpeg(data) {
        jpeg::decode(data)
    } else if bmp::is_bmp(data) {
        bmp::decode(data)
    } else {
        Err(String::from("format de imagine necunoscut"))
    }
}

/// The file name for a download: from `Content-Disposition: attachment; filename="x"`, else the address's last part.
fn download_name(url: &str, disposition: Option<&str>) -> String {
    let from_header = disposition.and_then(|d| {
        let i = d.to_ascii_lowercase().find("filename=")?;
        let v = d[i + 9..].split(';').next()?.trim().trim_matches('"');
        Some(String::from(v))
    });
    let from_url = url.split(['?', '#']).next().unwrap_or(url).rsplit('/').next().map(String::from);
    let raw = from_header.or(from_url).unwrap_or_default();
    // Only a plain name: no folders, no hidden files, nothing odd.
    let clean: String = raw.chars().filter(|c| !"/\\:*?\"<>|".contains(*c) && !c.is_control()).collect();
    // P6-369: at most 100 characters (the extension kept).
    let clean: String = clean.trim_start_matches('.').chars().collect();
    let clean = if clean.chars().count() > 100 {
        let ext: String = clean.rsplit_once('.').map(|(_, e)| e).filter(|e| e.chars().count() <= 10).map(|e| alloc::format!(".{}", e)).unwrap_or_default();
        let stem: String = clean.chars().take(100 - ext.chars().count()).collect();
        stem + &ext
    } else {
        clean
    };
    if clean.is_empty() { String::from("descarcare") } else { clean }
}

/// Whether an answer is a file to download rather than something to show.
fn is_download(content_type: Option<&str>, disposition: Option<&str>) -> bool {
    if disposition.is_some_and(|d| d.to_ascii_lowercase().starts_with("attachment")) {
        return true;
    }
    let t = content_type.unwrap_or("text/html").to_ascii_lowercase();
    !(t.starts_with("text/") || t.starts_with("image/png") || t.starts_with("image/jpeg") || t.starts_with("image/bmp") || t.contains("html") || t.contains("xml"))
}

impl Browser {
    fn new(address: Option<String>) -> Browser {
        Browser { page: empty_page(), back: Vec::new(), forward: Vec::new(), scroll: 0, edit: Edit::None, input: String::new(), chosen: None, status: String::new(), address, spots: Vec::new(), total_h: 0, tabs: alloc::vec![None], active: 0 }
    }

    /// The page made from HTML text.
    fn page_from(url: &str, text: &str, error: bool) -> Page {
        let doc = if text.trim_start().starts_with('<') || text.contains("<html") || text.contains("<p") {
            html::render_marked(text, COLS)
        } else {
            html::Doc { title: String::new(), lines: text.lines().map(String::from).collect(), links: Vec::new(), forms: Vec::new(), images: Vec::new(), styles: Vec::new(), page_bg: None, tables: 0 }
        };
        let links = doc.links.iter().map(|l| html::resolve(url, l).unwrap_or_else(|| l.clone())).collect();
        let images: Vec<String> = doc.images.iter().map(|l| html::resolve(url, l).unwrap_or_else(|| l.clone())).collect();
        let pics = images.iter().map(|_| None).collect();
        let rows = rows_of(&doc);
        Page { url: String::from(url), title: doc.title, rows, links, images, forms: doc.forms, pics, error, styles: doc.styles, page_bg: doc.page_bg, tables: doc.tables }
    }

    /// The home page: the bookmarks, then the latest pages visited.
    fn home(&self) -> Page {
        let mut h = String::from("<html><head><title>Acasa</title></head><body><h1>Acasa</h1><h2>Semne de carte</h2><ul>");
        let marks = read_text(&format!("{}/semne.txt", config_dir()));
        let mut any = false;
        for l in marks.lines() {
            if let Some((title, url)) = l.split_once('\t') {
                h.push_str(&format!("<li><a href=\"{}\">{}</a></li>", escape(url), escape(title)));
                any = true;
            }
        }
        h.push_str("</ul>");
        if !any {
            h.push_str("<p>Niciun semn inca: pe o pagina, butonul Semn (sau Ctrl+D) o pune aici.</p>");
        }
        h.push_str("<h2>Ultimele pagini</h2><ul>");
        let hist = read_text(&format!("{}/navigator-istoric.txt", config_dir()));
        let mut seen: Vec<&str> = Vec::new();
        for l in hist.lines().rev() {
            let url = l.split('\t').nth(1).unwrap_or("");
            if url.is_empty() || seen.contains(&url) {
                continue;
            }
            seen.push(url);
            h.push_str(&format!("<li><a href=\"{}\">{}</a></li>", escape(url), escape(url)));
            if seen.len() == 10 {
                break;
            }
        }
        h.push_str("</ul><p>Scrie o adresa sus (clic pe ea sau Ctrl+L) si apasa Enter. Fara JavaScript; descarcarile merg in dosarul primite. Ctrl+T deschide o fila noua.</p></body></html>");
        Browser::page_from(HOME, &h, false)
    }

    /// Opens `url` (GET, or POST with `body`); `remember` = the current page goes on the back list.
    fn open(&mut self, url: &str, method: &str, body: &[u8], remember: bool, win: &Window, c: &mut Canvas) {
        let url = normalise(url);
        // A download leaves the page as it was: these come back then.
        let kept = (self.chosen.clone(), self.scroll, self.forward.clone());
        let pushed = remember && self.page.url != url;
        if pushed {
            let cur = self.page.url.clone();
            self.back.push(cur);
            self.forward.clear();
        }
        self.edit = Edit::None;
        self.chosen = None;
        self.scroll = 0;
        if url == HOME {
            self.page = self.home();
            self.status = String::from("pagina de pornire");
            println!("navigator: acasa ({} legaturi)", self.page.links.len());
            return;
        }
        self.status = format!("se incarca {} ...", url);
        self.draw(c, win);
        let (mut url, mut method, mut send) = (url, String::from(method), body.to_vec());
        let mut redirects = 0;
        let resp = loop {
            let accept = "text/html, text/plain;q=0.9, */*;q=0.5";
            let r = match web_get::get(&url, &method, &send, self.address.as_deref(), accept, MAX_DOWNLOAD) {
                Ok(r) => r,
                Err(e) => {
                    println!("navigator: {}: {}", url, e);
                    let msg = format!(
                        "<html><head><title>Nu se poate deschide</title></head><body><h1>Pagina nu se poate deschide</h1><p>{}</p><p>{}</p><p>Verifica adresa si reteaua. Paginile HTTPS se deschid doar cu un certificat verificat; nu exista \"continua oricum\".</p></body></html>",
                        escape(&url),
                        escape(&e)
                    );
                    self.page = Browser::page_from(&url, &msg, true);
                    self.status = e;
                    return;
                }
            };
            match (r.status, r.location.clone()) {
                (301 | 302 | 303 | 307 | 308, Some(loc)) if redirects < 5 => {
                    let Some(next) = html::resolve(&url, &loc) else { break r };
                    // P6-369: never from HTTPS down to plain HTTP behind the user's back.
                    if url.starts_with("https://") && !next.starts_with("https://") {
                        println!("navigator: redirectionare refuzata (din HTTPS spre HTTP): {}", next);
                        let msg = format!(
                            "<html><head><title>Redirectionare refuzata</title></head><body><h1>Redirectionare refuzata</h1><p>{}</p><p>Pagina sigura (HTTPS) trimitea spre o adresa nesigura: {}</p><p>Daca vrei totusi, scrie adresa sus.</p></body></html>",
                            escape(&url),
                            escape(&next)
                        );
                        self.page = Browser::page_from(&url, &msg, true);
                        self.status = String::from("redirectionare din HTTPS spre HTTP refuzata");
                        return;
                    }
                    println!("navigator: redirectionat ({}) spre {}", r.status, next);
                    url = next;
                    if r.status == 303 || method == "POST" && r.status != 307 && r.status != 308 {
                        method = String::from("GET");
                        send.clear();
                    }
                    redirects += 1;
                }
                _ => break r,
            }
        };
        let (ctype, disp) = (resp.content_type.clone(), resp.disposition.clone());
        if resp.status == 200 && is_download(ctype.as_deref(), disp.as_deref()) {
            if pushed {
                self.back.pop();
            }
            (self.chosen, self.scroll, self.forward) = kept;
            self.download(&url, disp.as_deref(), &resp.body);
            return;
        }
        let t = ctype.as_deref().unwrap_or("").to_ascii_lowercase();
        if resp.status == 200 && t.starts_with("image/") {
            // A picture by itself: a page with just it.
            let name = download_name(&url, None);
            let h = format!("<html><head><title>{}</title></head><body><img src=\"{}\" alt=\"{}\"></body></html>", escape(&name), escape(&url), escape(&name));
            self.page = Browser::page_from(&url, &h, false);
            self.page.pics[0] = Some(decode_picture(&resp.body).ok().map(shrink));
        } else {
            let text = String::from_utf8_lossy(&resp.body[..resp.body.len().min(MAX_PAGE)]).into_owned();
            let error = resp.status != 200;
            self.page = Browser::page_from(&url, &text, error);
            if error && self.page.rows.is_empty() {
                let h = format!("<html><body><h1>Serverul a raspuns {}</h1></body></html>", resp.status);
                self.page = Browser::page_from(&url, &h, true);
            }
        }
        self.status = if resp.status == 200 { String::from("gata") } else { format!("serverul a raspuns {}", resp.status) };
        println!(
            "navigator: deschis {} ({}): {} randuri, {} legaturi, {} imagini, {} formulare, {} stiluri, {} tabele pe coloane; titlu: {}",
            url,
            resp.status,
            self.page.rows.len(),
            self.page.links.len(),
            self.page.images.len(),
            self.page.forms.len(),
            self.page.styles.len().saturating_sub(1),
            self.page.tables,
            self.page.title
        );
        if resp.status == 200 {
            self.remember_visit();
        }
    }

    /// The pages visited, the latest 200, in the settings folder.
    fn remember_visit(&self) {
        let path = format!("{}/navigator-istoric.txt", config_dir());
        let old = read_text(&path);
        let mut lines: Vec<&str> = old.lines().collect();
        let line = format!("{}\t{}", self.page.title.replace('\t', " "), self.page.url);
        lines.push(&line);
        let keep = lines.len().saturating_sub(200);
        let mut out = String::new();
        for l in &lines[keep..] {
            out.push_str(l);
            out.push('\n');
        }
        let _ = write_all(&path, out.as_bytes());
    }

    /// Saves a download in the downloads folder, under a new name, and notes where it came from.
    fn download(&mut self, url: &str, disposition: Option<&str>, data: &[u8]) {
        // P6-TUF-90 (coada #95): the downloads go to the "received" folder.
        let dir = ["/usb/primite", "/disk/primite"]
            .into_iter()
            .find(|d| have_dir(d) && {
                // The stick may be mounted without writing: try a small file.
                let probe = format!("{}/.proba", d);
                let ok = cyber_user::create(&probe, false) >= 0;
                let _ = cyber_user::remove(&probe);
                ok
            })
            .unwrap_or("/tmp");
        let name = download_name(url, disposition);
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (String::from(s), format!(".{}", e)),
            _ => (name.clone(), String::new()),
        };
        let mut path = format!("{}/{}", dir, name);
        let mut n = 2;
        while cyber_user::stat(&path) != cyber_user::E_NOT_FOUND {
            path = format!("{}/{}-{}{}", dir, stem, n, ext);
            n += 1;
        }
        match write_all(&path, data) {
            Ok(()) => {
                let note = format!("{}/.de-pe-internet.txt", dir);
                let mut text = read_text(&note);
                let when = cyber_user::time().map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)).unwrap_or_default();
                text.push_str(&format!("{}\t{}\t{}\n", path.rsplit('/').next().unwrap_or(&path), url, when));
                let _ = write_all(&note, text.as_bytes());
                self.status = format!("descarcat: {} ({} KiB), de pe internet; nu se porneste singur", path, data.len().div_ceil(1024));
            }
            Err(e) => self.status = format!("descarcarea nu s-a putut salva: {}", error_text(e)),
        }
        println!("navigator: {}", self.status);
    }

    /// Loads the next picture not tried yet; false when there is none left.
    fn load_one_picture(&mut self) -> bool {
        let Some(i) = self.page.pics.iter().position(|p| p.is_none()) else { return false };
        if i >= MAX_PICTURES {
            for p in self.page.pics.iter_mut().skip(MAX_PICTURES) {
                *p = Some(None);
            }
            return false;
        }
        let url = self.page.images[i].clone();
        let result = web_get::get(&url, "GET", &[], self.address.as_deref(), "image/png, image/jpeg, image/bmp", MAX_PICTURE)
            .map_err(|e| e.to_string())
            .and_then(|r| if r.status == 200 { decode_picture(&r.body) } else { Err(format!("serverul a raspuns {}", r.status)) });
        match result {
            Ok(p) => {
                println!("navigator: imaginea {} ({}x{}) din {}", i + 1, p.width, p.height, url);
                self.page.pics[i] = Some(Some(shrink(p)));
            }
            Err(e) => {
                println!("navigator: imaginea {}: {}", i + 1, e);
                self.page.pics[i] = Some(None);
            }
        }
        true
    }

    fn go_back(&mut self, win: &Window, c: &mut Canvas) {
        if let Some(prev) = self.back.pop() {
            let cur = self.page.url.clone();
            self.forward.push(cur);
            self.open(&prev, "GET", &[], false, win, c);
        }
    }

    fn go_forward(&mut self, win: &Window, c: &mut Canvas) {
        if let Some(next) = self.forward.pop() {
            let cur = self.page.url.clone();
            self.back.push(cur);
            self.open(&next, "GET", &[], false, win, c);
        }
    }

    fn bookmark(&mut self) {
        if self.page.url == HOME || self.page.error {
            self.status = String::from("pagina aceasta nu se poate pune la semne");
            return;
        }
        let path = format!("{}/semne.txt", config_dir());
        let mut text = read_text(&path);
        if text.lines().any(|l| l.split('\t').nth(1) == Some(self.page.url.as_str())) {
            self.status = String::from("pagina e deja la semne");
            return;
        }
        let title = if self.page.title.is_empty() { self.page.url.clone() } else { self.page.title.replace('\t', " ") };
        text.push_str(&format!("{}\t{}\n", title, self.page.url));
        self.status = match write_all(&path, text.as_bytes()) {
            Ok(()) => format!("pus la semne: {}", title),
            Err(e) => format!("nu pot salva semnele: {}", error_text(e)),
        };
        println!("navigator: {}", self.status);
    }

    /// P6-TUF-90: the tab shown, put away (its pictures let go: they load again when it is shown).
    fn stash(&mut self) -> Tab {
        let mut page = core::mem::replace(&mut self.page, empty_page());
        for p in page.pics.iter_mut() {
            *p = None;
        }
        Tab { page, back: core::mem::take(&mut self.back), forward: core::mem::take(&mut self.forward), scroll: self.scroll, chosen: self.chosen.take() }
    }

    fn show(&mut self, t: Tab) {
        self.page = t.page;
        self.back = t.back;
        self.forward = t.forward;
        self.scroll = t.scroll;
        self.chosen = t.chosen;
        self.edit = Edit::None;
    }

    fn switch_tab(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() {
            return;
        }
        let t = self.stash();
        self.tabs[self.active] = Some(t);
        if let Some(n) = self.tabs[i].take() {
            self.show(n);
        }
        self.active = i;
        self.status = format!("fila {} din {}", i + 1, self.tabs.len());
        println!("navigator: {}: {}", self.status, self.page.url);
    }

    /// A new tab after the others, opened at `url`.
    fn new_tab(&mut self, url: &str, win: &Window, c: &mut Canvas) {
        if self.tabs.len() >= MAX_TABS {
            self.status = format!("cel mult {} file; inchide una cu Ctrl+W", MAX_TABS);
            return;
        }
        let t = self.stash();
        self.tabs[self.active] = Some(t);
        self.tabs.push(None);
        self.active = self.tabs.len() - 1;
        self.scroll = 0;
        self.edit = Edit::None;
        println!("navigator: fila noua ({} file)", self.tabs.len());
        self.open(url, "GET", &[], false, win, c);
    }

    fn close_tab(&mut self) {
        if self.tabs.len() == 1 {
            self.status = String::from("e singura fila; Esc inchide navigatorul");
            return;
        }
        self.tabs.remove(self.active);
        self.active = self.active.min(self.tabs.len() - 1);
        if let Some(n) = self.tabs[self.active].take() {
            self.show(n);
        }
        self.status = format!("fila inchisa; raman {}", self.tabs.len());
        println!("navigator: fila inchisa ({} file), arat {}", self.tabs.len(), self.page.url);
    }

    /// The title shown on tab `i`.
    fn tab_title(&self, i: usize) -> String {
        let page = if i == self.active { Some(&self.page) } else { self.tabs.get(i).and_then(|t| t.as_ref()).map(|t| &t.page) };
        match page {
            Some(p) if !p.title.is_empty() => p.title.clone(),
            Some(p) if p.url == HOME => String::from("Acasa"),
            Some(p) => p.url.clone(),
            None => String::new(),
        }
    }

    /// The width of a tab on the strip.
    fn tab_w(&self) -> usize {
        ((W - 50) / self.tabs.len().max(1) - 4).min(180)
    }

    /// Sends form `f` with field `name` set to `value` (the other fields keep their values).
    fn submit(&mut self, f: usize, set: Option<(&str, &str)>, win: &Window, c: &mut Canvas) {
        let Some(form) = self.page.forms.get(f).cloned() else { return };
        let mut fields = form.fields.clone();
        if let Some((name, value)) = set {
            match fields.iter_mut().find(|(n, _)| n == name) {
                Some(slot) => slot.1 = String::from(value),
                None => fields.push((String::from(name), String::from(value))),
            }
        }
        let base = self.page.url.clone();
        let Some(target) = (if form.action.is_empty() { Some(base.clone()) } else { html::resolve(&base, &form.action) }) else { return };
        let data = html::form_encode(&fields);
        println!("navigator: trimit formularul {} ({}) spre {}", f + 1, form.method, target);
        if form.method == "post" {
            self.open(&target, "POST", data.as_bytes(), true, win, c);
        } else {
            let sep = if target.contains('?') { '&' } else { '?' };
            let url = format!("{}{}{}", target.split('#').next().unwrap_or(&target), sep, data);
            self.open(&url, "GET", &[], true, win, c);
        }
    }

    /// A click on a target of the page.
    fn activate(&mut self, t: Target, win: &Window, c: &mut Canvas) {
        match t {
            Target::Link(n) => {
                if let Some(url) = self.page.links.get(n).cloned() {
                    println!("navigator: legatura {} -> {}", n + 1, url);
                    self.open(&url, "GET", &[], true, win, c);
                }
            }
            Target::Field(f, name) => {
                let value = self.page.forms.get(f).and_then(|fm| fm.fields.iter().find(|(n, _)| *n == name)).map(|(_, v)| v.clone()).unwrap_or_default();
                self.input = value;
                self.status = format!("scrie in campul {} al formularului {}; Enter = trimite, Esc = renunta", name, f + 1);
                self.edit = Edit::Field(f, name);
            }
            Target::Submit(f) => self.submit(f, None, win, c),
        }
    }

    fn scroll_by(&mut self, down: bool, amount: usize) {
        let max = self.total_h.saturating_sub(PAGE_H);
        self.scroll = if down { (self.scroll + amount).min(max) } else { self.scroll.saturating_sub(amount) };
    }

    /// False when the window should close.
    fn key(&mut self, k: char, win: &Window, c: &mut Canvas) -> bool {
        if self.edit != Edit::None {
            match k {
                '\u{1b}' => {
                    self.edit = Edit::None;
                    self.status.clear();
                }
                '\n' => match core::mem::replace(&mut self.edit, Edit::None) {
                    Edit::Address => {
                        let typed = core::mem::take(&mut self.input);
                        self.open(&typed, "GET", &[], true, win, c);
                    }
                    Edit::Field(f, name) => {
                        let value = core::mem::take(&mut self.input);
                        self.submit(f, Some((&name, &value)), win, c);
                    }
                    Edit::None => {}
                },
                '\u{8}' => {
                    self.input.pop();
                }
                c if cyber_user::text::typed(c) && self.input.chars().count() < 300 => self.input.push(c),
                _ => {}
            }
            return true;
        }
        match k {
            '\u{1b}' => return false,
            '\u{8}' => self.go_back(win, c),
            KEY_DOWN => self.scroll_by(true, 3 * LINE_H),
            KEY_UP => self.scroll_by(false, 3 * LINE_H),
            ' ' => self.scroll_by(true, PAGE_H - 2 * LINE_H),
            KEY_HOME => self.scroll = 0,
            KEY_END => self.scroll_by(true, usize::MAX / 2),
            '\t' => {
                let all = self.targets();
                if !all.is_empty() {
                    let next = self.chosen.as_ref().and_then(|t| all.iter().position(|(a, _)| a == t)).map_or(0, |i| (i + 1) % all.len());
                    let (t, y) = all[next].clone();
                    self.status = match &t {
                        Target::Link(n) => format!("legatura {}: {} (Enter = deschide)", n + 1, self.page.links.get(*n).map_or("", |s| s.as_str())),
                        Target::Field(f, name) => format!("campul {} al formularului {} (Enter = scrie in el)", name, f + 1),
                        Target::Submit(f) => format!("butonul formularului {} (Enter = trimite)", f + 1),
                    };
                    println!("navigator: ales {}", self.status);
                    self.chosen = Some(t);
                    // Bring it into sight.
                    if y < self.scroll || y + LINE_H > self.scroll + PAGE_H {
                        self.scroll = y.saturating_sub(PAGE_H / 3);
                    }
                }
            }
            '\n' => {
                if let Some(t) = self.chosen.clone() {
                    self.activate(t, win, c);
                }
            }
            _ => {}
        }
        true
    }

    /// Every link, field and button of the page in reading order (once each), with the y (in the page) of its first
    /// piece: what Tab goes through.
    fn targets(&self) -> Vec<(Target, usize)> {
        let mut out: Vec<(Target, usize)> = Vec::new();
        let mut y = 0;
        for r in &self.page.rows {
            let mut add = |t: Target| {
                if !out.iter().any(|(o, _)| *o == t) {
                    out.push((t, y));
                }
            };
            match &r.kind {
                RowKind::Text(s) | RowKind::Heading(_, s) => s.iter().filter_map(|s| s.target.clone()).for_each(&mut add),
                RowKind::Picture(_, _, Some(l)) => add(Target::Link(*l)),
                RowKind::Picture(..) | RowKind::Rule(_) => {}
            }
            y += self.row_height(r);
        }
        out
    }

    fn row_height(&self, r: &Row) -> usize {
        match &r.kind {
            RowKind::Text(s) if s.is_empty() => LINE_H / 2,
            RowKind::Text(_) => LINE_H,
            RowKind::Heading(1, _) => 36,
            RowKind::Heading(..) => 28,
            RowKind::Rule(_) => 7,
            RowKind::Picture(i, _, _) => match self.page.pics.get(*i) {
                Some(Some(Some(p))) => p.h + 8,
                _ => LINE_H,
            },
        }
    }

    fn click(&mut self, x: usize, y: usize, win: &Window, c: &mut Canvas) -> bool {
        if y < BAR_H {
            if (ADDR_X..ADDR_X + ADDR_W).contains(&x) {
                self.edit = Edit::Address;
                self.input = if self.page.url == HOME { String::new() } else { self.page.url.clone() };
                self.status = String::from("scrie adresa; Enter = deschide, Esc = renunta");
                return true;
            }
            match BUTTONS.iter().position(|&(_, bx, bw)| (bx..bx + bw).contains(&x)) {
                Some(0) => self.go_back(win, c),
                Some(1) => self.go_forward(win, c),
                Some(2) => {
                    let u = self.page.url.clone();
                    self.open(&u, "GET", &[], false, win, c);
                }
                Some(3) => self.open(HOME, "GET", &[], true, win, c),
                Some(4) => self.bookmark(),
                _ => {}
            }
            return true;
        }
        if (BAR_H..BAR_H + TAB_H).contains(&y) {
            let tw = self.tab_w();
            let i = x.saturating_sub(6) / (tw + 4);
            let tab_x = 6 + i * (tw + 4);
            if i < self.tabs.len() && x >= tab_x && x < tab_x + tw {
                self.switch_tab(i);
                if x >= tab_x + tw - 16 {
                    self.close_tab();
                }
            } else if i == self.tabs.len() && x >= tab_x && x < tab_x + 24 {
                self.new_tab(HOME, win, c);
            }
            return true;
        }
        if x >= W - SCROLLBAR && (PAGE_Y..PAGE_Y + PAGE_H).contains(&y) {
            // The scroll bar: jump there.
            let max = self.total_h.saturating_sub(PAGE_H);
            self.scroll = max * (y - PAGE_Y) / PAGE_H.max(1);
            return true;
        }
        let hit = self.spots.iter().find(|(sx, sy, sw, sh, _)| (*sx..sx + sw).contains(&x) && (*sy..sy + sh).contains(&y)).map(|s| s.4.clone());
        if let Some(t) = hit {
            self.activate(t, win, c);
        } else if self.edit == Edit::Address {
            self.edit = Edit::None;
        }
        true
    }

    /// P6-TUF-90: a right click on a link opens it in a new tab.
    fn right_click(&mut self, x: usize, y: usize, win: &Window, c: &mut Canvas) {
        let hit = self.spots.iter().find(|(sx, sy, sw, sh, _)| (*sx..sx + sw).contains(&x) && (*sy..sy + sh).contains(&y)).map(|s| s.4.clone());
        if let Some(Target::Link(n)) = hit {
            if let Some(url) = self.page.links.get(n).cloned() {
                println!("navigator: legatura {} intr-o fila noua -> {}", n + 1, url);
                self.new_tab(&url, win, c);
            }
        }
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        let page_bg = self.page.page_bg.unwrap_or(BG);
        c.fill(0, 0, W, H, page_bg);
        // The page.
        self.spots.clear();
        let mut y = 0usize;
        let rows = core::mem::take(&mut self.page.rows);
        let plain = html::Style::default();
        for r in &rows {
            let h = self.row_height(r);
            let top = y;
            y += h;
            if top + h <= self.scroll || top >= self.scroll + PAGE_H {
                continue;
            }
            let wy = PAGE_Y + top - self.scroll;
            let x0 = MARGIN + r.indent * 12;
            let inside = wy >= PAGE_Y && wy + h <= PAGE_Y + PAGE_H;
            let block = self.page.styles.get(r.block).unwrap_or(&plain);
            // The block's background, the whole width of the page.
            let row_bg = block.bg.unwrap_or(page_bg);
            if block.bg.is_some() && inside {
                c.fill(MARGIN / 2, wy, W - SCROLLBAR - MARGIN, h, row_bg);
            }
            match &r.kind {
                RowKind::Rule(width) => {
                    if inside {
                        c.fill(x0, wy + h / 2, (width * 12).min(W - SCROLLBAR - x0), 1, GRID);
                    }
                }
                RowKind::Text(segs) | RowKind::Heading(_, segs) => {
                    let (scale, colour, heading_bold) = match &r.kind {
                        RowKind::Heading(1, _) => (3, BLUE, false),
                        RowKind::Heading(2, _) => (2, BLUE, true),
                        RowKind::Heading(..) => (2, TEXT, true),
                        _ => (2, if self.page.error { WARN } else { TEXT }, false),
                    };
                    let heading = matches!(r.kind, RowKind::Heading(..));
                    let seg_w = |s: &Seg| if s.sep { html::CELL_GAP * 6 * scale } else { s.text.chars().count() * 6 * scale };
                    let mut x = x0;
                    // Centred or to the right: the line's width moved inside the room left.
                    if block.align != 0 && !r.table {
                        let used: usize = segs.iter().map(seg_w).sum();
                        let room = (W - SCROLLBAR - MARGIN).saturating_sub(x0);
                        x += if block.align == 1 { room.saturating_sub(used) / 2 } else { room.saturating_sub(used) };
                    }
                    let ty = wy + (h - 8 * scale) / 2;
                    for s in segs {
                        let w = seg_w(s);
                        if s.sep {
                            if inside {
                                c.fill(x + w / 2, wy, 1, h, GRID);
                            }
                            x += w;
                            continue;
                        }
                        let st = self.page.styles.get(s.style).unwrap_or(&plain);
                        let back = st.bg.unwrap_or(row_bg);
                        if st.bg.is_some() && inside {
                            c.fill(x, wy, w, h, back);
                        }
                        let fg = match &s.target {
                            Some(Target::Link(n)) => {
                                if self.chosen == Some(Target::Link(*n)) {
                                    c.fill(x, wy + 1, w, h - 2, FOCUS);
                                }
                                readable(st.color.unwrap_or(LINK), back)
                            }
                            Some(t @ Target::Field(..)) => {
                                c.fill(x, wy + 1, w, h - 2, if self.chosen.as_ref() == Some(t) { FOCUS } else { FIELD });
                                TEXT
                            }
                            Some(Target::Submit(_)) => {
                                c.fill(x, wy + 1, w, h - 2, BUTTON);
                                WHITE
                            }
                            None => readable(if self.page.error { colour } else { st.color.unwrap_or(colour) }, back),
                        };
                        if inside {
                            if st.italic && !heading {
                                c.text_italic(x, ty, &s.text, fg, scale);
                            } else {
                                c.text(x, ty, &s.text, fg, scale);
                            }
                            if heading_bold || (st.bold && !heading) {
                                c.text(x + 1, ty, &s.text, fg, scale);
                            }
                            if matches!(s.target, Some(Target::Link(_))) || st.underline {
                                c.fill(x, ty + 8 * scale, w, 1, fg);
                            }
                            if st.strike {
                                c.fill(x, ty + 4 * scale, w, 1, fg);
                            }
                        }
                        if let Some(t) = &s.target {
                            self.spots.push((x, wy, w, h, t.clone()));
                        }
                        x += w;
                    }
                }
                RowKind::Picture(i, alt, link) => match self.page.pics.get(*i) {
                    Some(Some(Some(p))) => {
                        for py in 0..p.h {
                            let sy = wy + 4 + py;
                            if sy < PAGE_Y || sy >= PAGE_Y + PAGE_H {
                                continue;
                            }
                            let row = &p.px[py * p.w..(py + 1) * p.w];
                            let w = p.w.min(W - SCROLLBAR - x0);
                            c.pixels[sy * W + x0..sy * W + x0 + w].copy_from_slice(&row[..w]);
                        }
                        if let Some(n) = link {
                            self.spots.push((x0, wy + 4, p.w, p.h, Target::Link(*n)));
                        }
                    }
                    state => {
                        let label = match state {
                            Some(Some(None)) => format!("[imagine: {}]", if alt.is_empty() { "fara descriere" } else { alt }),
                            _ => format!("[imagine: {} ...]", if alt.is_empty() { "se incarca" } else { alt }),
                        };
                        if inside {
                            c.text(x0, wy + 3, &label, if link.is_some() { LINK } else { readable(DIM, page_bg) }, 2);
                        }
                        if let Some(n) = link {
                            self.spots.push((x0, wy, label.chars().count() * 12, h, Target::Link(*n)));
                        }
                    }
                },
            }
        }
        self.page.rows = rows;
        self.total_h = y;
        // The scroll bar.
        if self.total_h > PAGE_H {
            let bar_h = (PAGE_H * PAGE_H / self.total_h).max(20);
            let bar_y = PAGE_Y + (PAGE_H - bar_h) * self.scroll / self.total_h.saturating_sub(PAGE_H).max(1);
            c.fill(W - SCROLLBAR, PAGE_Y, SCROLLBAR, PAGE_H, BAR);
            c.fill(W - SCROLLBAR + 2, bar_y, SCROLLBAR - 4, bar_h, DIM);
        }
        // The bar on top (drawn last: it covers what is scrolled under it).
        c.fill(0, 0, W, PAGE_Y, BAR);
        for &(label, x, w) in &BUTTONS {
            let off = (label == "<" && self.back.is_empty()) || (label == ">" && self.forward.is_empty());
            c.fill(x, 6, w, BAR_H - 12, if off { 0x00_E2_E7_EC } else { BUTTON });
            c.text(x + (w - label.len() * 6) / 2, 6 + (BAR_H - 12 - 7) / 2, label, if off { DIM } else { WHITE }, 1);
        }
        let (label, shown, active) = match &self.edit {
            Edit::Address => (String::new(), format!("{}_", self.input), true),
            Edit::Field(f, name) => (format!("F{}.{} = ", f + 1, name), format!("{}_", self.input), true),
            Edit::None => (String::new(), if self.page.url == HOME { String::from("Acasa (scrie o adresa aici)") } else { self.page.url.clone() }, false),
        };
        c.fill(ADDR_X, 6, ADDR_W, BAR_H - 12, if active { WHITE } else { 0x00_FA_FB_FC });
        c.fill(ADDR_X, BAR_H - 7, ADDR_W, 1, if active { BUTTON } else { 0x00_D0_D8_E0 });
        let text = format!("{}{}", label, shown);
        let cols = (ADDR_W - 16) / 6;
        let n = text.chars().count();
        let visible: String = text.chars().skip(n.saturating_sub(cols)).collect();
        c.text(ADDR_X + 8, 6 + (BAR_H - 12 - 7) / 2, &visible, if self.page.error && !active { WARN } else { TEXT }, 1);
        // P6-TUF-90: the tabs.
        c.fill(0, BAR_H, W, TAB_H + 6, BAR);
        let tw = self.tab_w();
        for i in 0..self.tabs.len() {
            let tx = 6 + i * (tw + 4);
            let on = i == self.active;
            c.fill(tx, BAR_H, tw, TAB_H, if on { WHITE } else { 0x00_E2_E7_EC });
            if on {
                c.fill(tx, BAR_H, tw, 2, BUTTON);
            }
            let title: String = self.tab_title(i).chars().take((tw.saturating_sub(26)) / 6).collect();
            c.text(tx + 6, BAR_H + (TAB_H - 7) / 2, &title, if on { TEXT } else { DIM }, 1);
            c.text(tx + tw - 12, BAR_H + (TAB_H - 7) / 2, "x", DIM, 1);
        }
        if self.tabs.len() < MAX_TABS {
            let tx = 6 + self.tabs.len() * (tw + 4);
            c.fill(tx, BAR_H + 2, 24, TAB_H - 4, BUTTON);
            c.text(tx + 9, BAR_H + (TAB_H - 7) / 2, "+", WHITE, 1);
        }
        // The status line.
        c.fill(0, H - STATUS_H, W, STATUS_H, BAR);
        let title = if self.page.title.is_empty() { String::new() } else { format!("{}  |  ", self.page.title) };
        let line = format!("{}{}", title, self.status);
        let line: String = line.chars().take((W - 16) / 6).collect();
        c.text(8, H - STATUS_H + 6, &line, DIM, 1);
        win.present_all(c);
    }
}

/// P6-TUF-90: a text colour that can be read on `bg`: when the page's colour is too close to the background (white
/// text meant for a picture we do not draw, say), black or white instead, whichever stands out.
fn readable(fg: u32, bg: u32) -> u32 {
    let light = |c: u32| ((c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114) / 1000;
    let (a, b) = (light(fg), light(bg));
    if a.abs_diff(b) >= 70 {
        fg
    } else if b > 128 {
        TEXT
    } else {
        WHITE
    }
}

/// Text made safe to put in the HTML of the home and error pages.
fn escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn main() -> i64 {
    let mut start: Option<String> = None;
    let mut address = None;
    let mut args = cyber_user::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--adresa" {
            address = args.next().map(String::from);
        } else {
            start = Some(String::from(a));
        }
    }
    let win = match Window::open("Navigator", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("navigator: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut b = Browser::new(address);
    let first = start.unwrap_or_else(|| String::from(HOME));
    b.open(&first, "GET", &[], false, &win, &mut c);
    b.draw(&mut c, &win);
    loop {
        // Pictures load one at a time while nothing else happens.
        let wait = if b.page.pics.iter().any(|p| p.is_none()) { 1 } else { 0 };
        let event = if wait == 1 {
            match win.wait_event_for(1) {
                Ok(e) => e,
                Err(()) => break,
            }
        } else {
            match win.wait_event() {
                Some(e) => Some(e),
                None => break,
            }
        };
        match event {
            None => {
                if b.load_one_picture() {
                    b.draw(&mut c, &win);
                }
                continue;
            }
            Some(Event::Key(k)) => {
                if !b.key(k, &win, &mut c) {
                    break;
                }
            }
            Some(Event::Ctrl('l')) => {
                b.edit = Edit::Address;
                b.input = if b.page.url == HOME { String::new() } else { b.page.url.clone() };
            }
            Some(Event::Ctrl('d')) => b.bookmark(),
            Some(Event::Ctrl('t')) => b.new_tab(HOME, &win, &mut c),
            Some(Event::Ctrl('w')) => b.close_tab(),
            Some(Event::Ctrl('j')) => {
                let n = (b.active + 1) % b.tabs.len();
                b.switch_tab(n);
            }
            Some(Event::Ctrl('k')) => {
                let n = (b.active + b.tabs.len() - 1) % b.tabs.len();
                b.switch_tab(n);
            }
            Some(Event::Click { x, y, buttons }) if buttons & 1 != 0 => {
                b.click(x, y, &win, &mut c);
            }
            Some(Event::Click { x, y, buttons }) if buttons & 2 != 0 => b.right_click(x, y, &win, &mut c),
            _ => {}
        }
        b.draw(&mut c, &win);
    }
    println!("navigator: inchis");
    0
}
