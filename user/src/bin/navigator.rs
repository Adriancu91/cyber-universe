//! The window browser (P6-TUF-51, coada #49 of the TUF lab = O4 a; P6-TUF-92 = treapta N1 of coada #95): pages in a
//! window, without JavaScript, drawn by our own web engine (`web/`, the crate `cyber_web`): HTML5 as the WHATWG
//! standard parses it, the page's CSS (its `<style>` elements, `style` attributes and the stylesheets it links to),
//! the cascade, CSS 2.1 layout (blocks, lines, floats, positioning, tables, lists) and text in the Go fonts of
//! /fonts. The page comes over HTTPS only with a checked certificate (http_client.rs, web_get.rs); pictures (PNG,
//! JPEG, GIF, WebP, BMP) take their place in the page as they arrive.
//!   navigator [adresa]          without an address: the home page (bookmarks and the latest pages visited)
//! Bar: Inapoi, Inainte, Reincarca, Acasa, the address (a click or Ctrl+L to write; Enter opens), Semn (bookmark).
//! Keys on the page: Up/Down, Home/End, Space = one screen down, Backspace = back, Tab = next link or field, Enter =
//! open it (in a field: write in it, Enter sends the form), Ctrl+D = bookmark, Esc = close. A click on a link opens
//! it, on a field writes in it, on a button sends the form. A link to a file that is not a page (or sent as an
//! attachment) is downloaded to /usb/primite/ (/disk/primite/ when the stick cannot be written), never over another
//! file, never started; each one is noted in `.de-pe-internet.txt` of that folder ("downloaded from the internet").
//! Tabs: a strip under the bar, at most 6; Ctrl+T = a new tab, Ctrl+W = close it, Ctrl+J / Ctrl+K = next / previous,
//! a right click on a link opens it in a new tab.
//! P6-TUF-129: Ctrl+F = find in the page (as you type; Enter = the next one, Esc = done), + / - / 0 on the page = zoom
//! in / out / back to 100 % (the page is laid out again for the narrower or wider view, then drawn larger or smaller),
//! Ctrl+H = the whole history (the latest 200 pages, newest first).
//! Cookies are not kept at all (none sent, none saved); passwords are never saved.
//! Test option: --adresa A (connect to A instead of resolving the name), as /bin/web.
//! Inspiration (ideas only): WHATWG HTML, CSS 2.1 and RFC 9110 / 6266 as references; the engine's sources are listed
//! in web/README.md.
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
#[path = "../gif.rs"]
#[allow(dead_code)]
mod gif;
#[path = "../webp.rs"]
#[allow(dead_code)]
mod webp;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_UP, Window};
use cyber_user::{error_text, println};
use cyber_web::css::media::{self, Device};
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::dom::{Document, NodeId};
use cyber_web::font::{FontSet, Generic, Slot};
use cyber_web::layout::{Layout, Rect, Resources};
use cyber_web::paint::{self, DisplayList, Images, Item};
use cyber_web::style::{Styles, style_document};

cyber_user::entry!(main);
// Small blocks in a 48 MiB heap that grows by 16 MiB areas; pages, pictures and window buffers (1 MiB and more) in
// regions of their own, so several tabs with big pages fit (one thread only, as `heap_mare` needs).
cyber_user::heap_mare!(48 * 1024 * 1024);

const W: usize = 960;
const H: usize = 660;
const BAR_H: usize = 40;
const STATUS_H: usize = 20;
/// P6-TUF-90: the strip of tabs under the bar.
const TAB_H: usize = 24;
const MAX_TABS: usize = 6;
const PAGE_Y: usize = BAR_H + TAB_H + 6;
const PAGE_H: usize = H - PAGE_Y - STATUS_H;
const SCROLLBAR: usize = 10;
/// The width the page is laid out in.
const PAGE_W: usize = W - SCROLLBAR;
const LINE_H: usize = 22;
const HOME: &str = "acasa:";
/// P6-TUF-129: the history page.
const HISTORY: &str = "istoric:";
/// P6-TUF-129: the zoom steps.
const ZOOMS: [f32; 11] = [0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5];
/// The largest page, stylesheet and picture read, and the largest download (all kept in memory).
const MAX_PAGE: usize = 4 * 1024 * 1024;
const MAX_CSS: usize = 1024 * 1024;
const MAX_SHEETS: usize = 12;
const MAX_PICTURE: usize = 4 * 1024 * 1024;
const MAX_DOWNLOAD: usize = 16 * 1024 * 1024;
const MAX_PICTURES: usize = 40;
/// A picture larger than this is made smaller (memory); its place in the page keeps the size the page asks for.
const PIC_MAX_W: usize = PAGE_W;
const PIC_MAX_H: usize = 1600;

const BG: u32 = 0x00_FF_FF_FF;
const BAR: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const WARN: u32 = 0x00_B0_30_20;

/// The buttons of the bar: label, x, width; the address box is between them.
const BUTTONS: [(&str, usize, usize); 5] = [("<", 6, 30), (">", 40, 30), ("Reincarca", 74, 66), ("Acasa", 144, 48), ("Semn", W - 54, 48)];
const ADDR_X: usize = 198;
const ADDR_W: usize = W - 54 - 6 - ADDR_X;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// What a part of the page does when clicked.
#[derive(Clone, PartialEq, Debug)]
enum Target {
    Link(usize),
    Field(usize, String),
    Submit(usize),
}

/// A decoded picture, made small enough to keep.
struct Pic {
    w: usize,
    h: usize,
    px: Vec<u32>,
    /// A background that is an SVG document: drawn by paint at its tile's size (`px` is then empty).
    svg: Option<cyber_web::svg::Svg>,
}

/// The page as the engine sees it: the DOM, its styles, the laid-out boxes and what to draw.
struct Engine {
    doc: Document,
    styles: Styles,
    lay: Layout,
    list: DisplayList,
}

struct Page {
    url: String,
    title: String,
    /// A warning page (certificate, network...): the address is drawn in red.
    error: bool,
    engine: Option<Engine>,
    /// Every link (`a href`), resolved, in page order; `targets` points into it.
    links: Vec<String>,
    /// The pictures (`img src`), resolved, with their elements; not tried yet (None), failed (Some(None)), decoded.
    images: Vec<String>,
    img_nodes: Vec<NodeId>,
    /// The background pictures (`background-image: url()`), after the `img` ones in `images` / `pics`: each
    /// address as the styles hold it (the key paint asks for).
    bg_keys: Vec<String>,
    pics: Vec<Option<Option<Pic>>>,
    forms: Vec<html::Form>,
    /// Links, fields and buttons in page order, with their elements: what Tab goes through and clicks find.
    targets: Vec<(Target, NodeId)>,
    /// The page's stylesheets (its `<style>` elements and the linked ones that loaded).
    sheets: usize,
    /// P6-TUF-129: the zoom it is laid out and drawn at.
    zoom: f32,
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
    Page {
        url: String::from(HOME),
        title: String::new(),
        error: false,
        engine: None,
        links: Vec::new(),
        images: Vec::new(),
        img_nodes: Vec::new(),
        bg_keys: Vec::new(),
        pics: Vec::new(),
        forms: Vec::new(),
        targets: Vec::new(),
        sheets: 0,
        zoom: 1.0,
    }
}

/// Where the bar's text box is used: the address, or a form field (form, field name).
#[derive(PartialEq)]
enum Edit {
    None,
    Address,
    Field(usize, String),
    /// P6-TUF-129: the words looked for in the page.
    Find,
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
    /// P6-TUF-90: the tabs; the one shown (`active`) is None there, its state is in the fields above.
    tabs: Vec<Option<Tab>>,
    active: usize,
    fonts: FontSet,
    /// P6-TUF-129: the zoom of every tab, and the words found in the page (shown until Esc) with the one chosen.
    zoom: f32,
    find: String,
    find_at: usize,
}

/// The pictures of a page, for layout (their sizes) and painting (their pixels).
struct PicSet<'a> {
    nodes: &'a [NodeId],
    bg_keys: &'a [String],
    pics: &'a [Option<Option<Pic>>],
}

impl<'a> PicSet<'a> {
    fn of(page: &'a Page) -> PicSet<'a> {
        PicSet { nodes: &page.img_nodes, bg_keys: &page.bg_keys, pics: &page.pics }
    }

    fn at(&self, i: usize) -> Option<&Pic> {
        match self.pics.get(i) {
            Some(Some(Some(p))) => Some(p),
            _ => None,
        }
    }

    fn get(&self, node: NodeId) -> Option<&Pic> {
        self.at(self.nodes.iter().position(|&n| n == node)?)
    }
}

impl Resources for PicSet<'_> {
    fn image_size(&self, node: NodeId) -> Option<(f32, f32)> {
        self.get(node).filter(|p| p.w > 0).map(|p| (p.w as f32, p.h as f32))
    }

    fn url_size(&self, url: &str) -> Option<(f32, f32)> {
        self.url_picture(url).map(|p| (p.1 as f32, p.2 as f32))
    }
}

impl Images for PicSet<'_> {
    fn picture(&self, node: NodeId) -> Option<(&[u32], usize, usize)> {
        self.get(node).filter(|p| p.w > 0).map(|p| (&p.px[..], p.w, p.h))
    }

    fn url_picture(&self, url: &str) -> Option<(&[u32], usize, usize)> {
        let i = self.bg_keys.iter().position(|k| k == url)?;
        self.at(self.nodes.len() + i).filter(|p| p.w > 0).map(|p| (&p.px[..], p.w, p.h))
    }

    fn url_vector(&self, url: &str) -> Option<&cyber_web::svg::Svg> {
        let i = self.bg_keys.iter().position(|k| k == url)?;
        self.at(self.nodes.len() + i).and_then(|p| p.svg.as_ref())
    }
}

/// Milliseconds since the machine started (for the timing lines).
fn now_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

/// The view the page is laid out for: the window's page area, wider or narrower at a zoom (as `@media` sees it).
fn device(zoom: f32) -> Device {
    Device { width: PAGE_W as f32 / zoom, height: PAGE_H as f32 / zoom, print: false }
}

/// The page laid out at `zoom`: in a view 1 / `zoom` as wide, then everything drawn `zoom` times larger.
fn lay_out(doc: &Document, styles: &Styles, fonts: &FontSet, pics: &PicSet, zoom: f32) -> (Layout, DisplayList) {
    let lay = cyber_web::layout::layout(doc, styles, fonts, pics, PAGE_W as f32 / zoom, PAGE_H as f32 / zoom);
    let mut list = paint::build(&lay);
    list.zoom(zoom);
    (lay, list)
}

/// The Go fonts from /fonts (read once; they stay for the program's life).
fn load_fonts() -> FontSet {
    let mut s = FontSet::new();
    let all: [(&str, &[Generic], Slot); 6] = [
        ("Go-Regular.ttf", &[Generic::Sans, Generic::Serif], Slot::Regular),
        ("Go-Bold.ttf", &[Generic::Sans, Generic::Serif], Slot::Bold),
        ("Go-Italic.ttf", &[Generic::Sans, Generic::Serif], Slot::Italic),
        ("Go-Bold-Italic.ttf", &[Generic::Sans, Generic::Serif], Slot::BoldItalic),
        ("Go-Mono.ttf", &[Generic::Mono], Slot::Regular),
        ("Go-Mono-Bold.ttf", &[Generic::Mono], Slot::Bold),
    ];
    for (name, g, slot) in all {
        match read_all(&format!("/fonts/{}", name), 1024 * 1024) {
            Some(d) => {
                let d: &'static [u8] = d.leak();
                if s.add(d, g, slot).is_err() {
                    println!("navigator: fontul {} nu se poate citi", name);
                }
            }
            None => println!("navigator: lipseste fontul /fonts/{}", name),
        }
    }
    s
}

/// A picture made small enough to keep (at most `PIC_MAX_W` x `PIC_MAX_H`, proportions kept).
fn shrink(p: png::Picture) -> Pic {
    let step = p.width.div_ceil(PIC_MAX_W).max(p.height.div_ceil(PIC_MAX_H)).max(1);
    if step == 1 {
        return Pic { w: p.width, h: p.height, px: p.pixels, svg: None };
    }
    let (w, h) = (p.width.div_ceil(step), p.height.div_ceil(step));
    let mut px = alloc::vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            px[y * w + x] = p.pixels[(y * step).min(p.height - 1) * p.width + (x * step).min(p.width - 1)];
        }
    }
    Pic { w, h, px, svg: None }
}

/// An SVG picture: a background keeps the document (paint draws it at the size it gets), an `<img>` is drawn
/// once at its default size.
fn svg_picture(data: &[u8], bg: bool) -> Result<Pic, String> {
    let svg = cyber_web::svg::Svg::from_bytes(data).ok_or_else(|| String::from("SVG necitit"))?;
    if bg {
        return Ok(Pic { w: 0, h: 0, px: Vec::new(), svg: Some(svg) });
    }
    let (w, h) = svg.default_size();
    let (w, h) = (((w + 0.5) as usize).clamp(1, PIC_MAX_W), ((h + 0.5) as usize).clamp(1, PIC_MAX_H));
    Ok(Pic { w, h, px: svg.render(w, h), svg: None })
}

/// White space collapsed (for titles).
fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_text_field(kind: &str) -> bool {
    matches!(kind, "" | "text" | "search" | "email" | "url" | "tel" | "number" | "password")
}

/// Adds the stylesheet `text` found at `url`: first the sheets it @imports (when their media match, up to
/// MAX_SHEETS fetches and four levels deep), then the sheet itself, its url() addresses made absolute.
fn add_sheet(text: &str, url: &str, dev: &Device, fetch: &mut dyn FnMut(&str) -> Option<String>, fetched: &mut usize, out: &mut Vec<Sheet>, depth: usize) {
    let mut sheet = Sheet::parse(text, Origin::Author);
    sheet.resolve_urls(&|v| html::resolve(url, v).unwrap_or_else(|| String::from(v)));
    for (imp, m) in &sheet.imports {
        if depth >= 4 || *fetched >= MAX_SHEETS || !media::eval(m, dev) {
            continue;
        }
        *fetched += 1;
        if let Some(iu) = html::resolve(url, imp)
            && let Some(t) = fetch(&iu)
        {
            add_sheet(&t, &iu, dev, fetch, fetched, out, depth + 1);
        }
    }
    out.push(sheet);
}

/// One stylesheet of the page, in page order.
enum SheetSrc {
    Inline(String),
    Link(String),
}

/// The page made from HTML (or plain) text. `fetch` brings the linked stylesheets (None when there is no network).
fn build_page(url: &str, text: &str, error: bool, fonts: &FontSet, zoom: f32, fetch: &mut dyn FnMut(&str) -> Option<String>) -> Page {
    let looks_html = text.trim_start().starts_with('<') || text.contains("<html") || text.contains("<p") || text.contains("<body");
    let doc = if looks_html {
        cyber_web::html::parse(text, cyber_web::html::Options::default())
    } else {
        cyber_web::html::parse(&format!("<pre>{}</pre>", escape(text)), cyber_web::html::Options::default())
    };
    let dev = device(zoom);
    let mut page = empty_page();
    page.url = String::from(url);
    page.zoom = zoom;
    page.error = error;
    let mut base = String::from(url);
    let mut sources: Vec<SheetSrc> = Vec::new();
    let mut form_of: BTreeMap<NodeId, usize> = BTreeMap::new();
    // The elements in page order.
    let mut order = Vec::new();
    let mut stack = alloc::vec![Document::ROOT];
    while let Some(n) = stack.pop() {
        order.push(n);
        stack.extend(doc.children(n).iter().rev());
    }
    for &n in &order {
        let Some(e) = doc.element(n) else { continue };
        if e.ns != cyber_web::dom::Ns::Html {
            continue;
        }
        let attr = |a: &str| e.attr(a).map(|v| v.trim());
        match e.name.as_str() {
            "title" if page.title.is_empty() => page.title = collapse(&doc.text_content(n)),
            "base" => {
                if let Some(h) = attr("href").and_then(|h| html::resolve(url, h)) {
                    base = h;
                }
            }
            "style" => {
                if attr("media").is_none_or(|m| media::eval_str(m, &dev)) {
                    sources.push(SheetSrc::Inline(doc.text_content(n)));
                }
            }
            "link" => {
                let rel = attr("rel").unwrap_or("").to_ascii_lowercase();
                let stylesheet = rel.split_ascii_whitespace().any(|r| r == "stylesheet") && !rel.contains("alternate");
                if stylesheet && attr("media").is_none_or(|m| media::eval_str(m, &dev)) {
                    if let Some(h) = attr("href").and_then(|h| html::resolve(&base, h)) {
                        sources.push(SheetSrc::Link(h));
                    }
                }
            }
            "a" => {
                if let Some(h) = attr("href") {
                    if !h.to_ascii_lowercase().starts_with("javascript:") {
                        let full = html::resolve(&base, h).unwrap_or_else(|| String::from(h));
                        page.targets.push((Target::Link(page.links.len()), n));
                        page.links.push(full);
                    }
                }
            }
            "img" => {
                // (Inside <picture> the chosen <source>, else srcset or src.)
                if let Some(s) = cyber_web::html::image_url(&doc, n) {
                    page.images.push(html::resolve(&base, s).unwrap_or_else(|| String::from(s)));
                    page.img_nodes.push(n);
                }
            }
            "form" => {
                form_of.insert(n, page.forms.len());
                let method = attr("method").unwrap_or("get").to_ascii_lowercase();
                page.forms.push(html::Form { action: String::from(attr("action").unwrap_or("")), method, fields: Vec::new() });
            }
            "input" | "textarea" | "select" | "button" => {
                // The form it belongs to: the nearest form element around it.
                let mut p = doc.parent(n);
                let f = loop {
                    match p {
                        Some(q) if form_of.contains_key(&q) => break Some(form_of[&q]),
                        Some(q) => p = doc.parent(q),
                        None => break None,
                    }
                };
                let Some(f) = f else { continue };
                let name = String::from(attr("name").unwrap_or(""));
                let kind = if e.name == "input" { attr("type").unwrap_or("").to_ascii_lowercase() } else { e.name.clone() };
                let disabled = e.attr("disabled").is_some();
                let submit = match e.name.as_str() {
                    "button" => attr("type").is_none_or(|t| t.eq_ignore_ascii_case("submit")),
                    "input" => kind == "submit" || kind == "image",
                    _ => false,
                };
                if submit {
                    page.targets.push((Target::Submit(f), n));
                    continue;
                }
                match kind.as_str() {
                    "button" | "reset" | "file" | "submit" | "image" => {}
                    "checkbox" | "radio" => {
                        if e.attr("checked").is_some() && !name.is_empty() && !disabled {
                            page.forms[f].fields.push((name, String::from(attr("value").unwrap_or("on"))));
                        }
                    }
                    "hidden" => {
                        if !name.is_empty() {
                            page.forms[f].fields.push((name, String::from(e.attr("value").unwrap_or(""))));
                        }
                    }
                    "select" => {
                        // The selected option, else the first.
                        let mut opts = Vec::new();
                        let mut st = alloc::vec![n];
                        while let Some(k) = st.pop() {
                            if doc.is_html(k, &["option"]) {
                                opts.push(k);
                            }
                            st.extend(doc.children(k).iter().rev());
                        }
                        let pick = opts.iter().find(|&&o| doc.element(o).is_some_and(|e| e.attr("selected").is_some())).or(opts.first());
                        if let (Some(&o), false) = (pick, name.is_empty()) {
                            let oe = doc.element(o).unwrap();
                            let v = oe.attr("value").map(String::from).unwrap_or_else(|| collapse(&doc.text_content(o)));
                            page.forms[f].fields.push((name, v));
                        }
                    }
                    "textarea" => {
                        if !name.is_empty() {
                            page.forms[f].fields.push((name.clone(), doc.text_content(n)));
                            page.targets.push((Target::Field(f, name), n));
                        }
                    }
                    k if is_text_field(k) => {
                        if !name.is_empty() && !disabled {
                            page.forms[f].fields.push((name.clone(), String::from(e.attr("value").unwrap_or(""))));
                            page.targets.push((Target::Field(f, name), n));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // The stylesheets, in page order (each one's @import sheets before it).
    let mut sheets = Vec::new();
    let mut fetched = 0;
    for s in sources {
        match s {
            SheetSrc::Inline(t) => add_sheet(&t, &base, &dev, fetch, &mut fetched, &mut sheets, 0),
            SheetSrc::Link(u) => {
                if fetched >= MAX_SHEETS {
                    continue;
                }
                fetched += 1;
                if let Some(t) = fetch(&u) {
                    add_sheet(&t, &u, &dev, fetch, &mut fetched, &mut sheets, 0);
                }
            }
        }
    }
    page.sheets = sheets.len();
    let styles = style_document(&doc, &sheets, dev);
    // The background pictures the styles ask for (each address once; inline ones are relative to the page).
    for &n in &order {
        let Some(s) = styles.get(n) else { continue };
        // The images of ::before / ::after content too.
        let generated = [styles.before(n), styles.after(n)].into_iter().flatten().flat_map(|g| g.content.iter().flat_map(|c| c.iter()));
        let generated: Vec<alloc::rc::Rc<str>> = generated.filter_map(|it| if let cyber_web::css::props::ContentItem::Url(u) = it { Some(alloc::rc::Rc::from(u.as_str())) } else { None }).collect();
        for u in s.background_layers().into_iter().filter_map(|l| l.url).chain(generated) {
            if u.is_empty() || page.bg_keys.iter().any(|k| **k == *u) {
                continue;
            }
            page.images.push(html::resolve(&base, &u).unwrap_or_else(|| String::from(&*u)));
            page.bg_keys.push(String::from(&*u));
        }
    }
    page.pics = page.images.iter().map(|_| None).collect();
    let pics = PicSet::of(&page);
    let (lay, list) = lay_out(&doc, &styles, fonts, &pics, zoom);
    page.engine = Some(Engine { doc, styles, lay, list });
    page
}

impl Page {
    /// Lays the page out again (a picture arrived and has its size now).
    fn relayout(&mut self, fonts: &FontSet) {
        let Some(e) = self.engine.as_mut() else { return };
        let pics = PicSet { nodes: &self.img_nodes, bg_keys: &self.bg_keys, pics: &self.pics };
        (e.lay, e.list) = lay_out(&e.doc, &e.styles, fonts, &pics, self.zoom);
    }

    /// The page's height as drawn (at its zoom).
    fn height(&self) -> usize {
        self.engine.as_ref().map_or(0, |e| (e.lay.height.max(0.0) * self.zoom + 0.5) as usize)
    }

    /// P6-TUF-129: where `words` are drawn in the page (case not minded), in page order: one place per time found
    /// inside a run of text (words split over two runs, e.g. two lines, are not found).
    fn found(&self, words: &str, fonts: &FontSet) -> Vec<Rect> {
        let mut out = Vec::new();
        let Some(e) = self.engine.as_ref() else { return out };
        let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
        let want: Vec<char> = words.chars().map(fold).collect();
        if want.is_empty() {
            return out;
        }
        for it in &e.list.items {
            let Item::Text { x, y, text, style, .. } = it else { continue };
            let have: Vec<char> = text.chars().map(fold).collect();
            if have.len() < want.len() {
                continue;
            }
            let face = fonts.pick(style);
            let (asc, desc, _) = fonts.vmetrics(face, style.font_size);
            let mut i = 0;
            while i + want.len() <= have.len() {
                if have[i..i + want.len()] == want[..] {
                    let before: String = text.chars().take(i).collect();
                    let hit: String = text.chars().skip(i).take(want.len()).collect();
                    let x0 = x + fonts.measure(&before, face, style.font_size);
                    out.push(Rect { x: x0, y: y - asc, w: fonts.measure(&hit, face, style.font_size), h: asc + desc });
                    i += want.len();
                } else {
                    i += 1;
                }
            }
        }
        out.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(core::cmp::Ordering::Equal).then(a.x.partial_cmp(&b.x).unwrap_or(core::cmp::Ordering::Equal)));
        out
    }

    fn boxes(&self) -> usize {
        self.engine.as_ref().map_or(0, |e| e.lay.boxes.len())
    }

    /// True when the page shows no text at all.
    fn blank(&self) -> bool {
        self.engine.as_ref().is_none_or(|e| e.doc.text_content(Document::ROOT).trim().is_empty())
    }

    /// The link, field or button at page point (x, y): the element hit, or the nearest one around it.
    fn target_at(&self, x: f32, y: f32) -> Option<Target> {
        let e = self.engine.as_ref()?;
        let mut n = e.list.hit(x, y);
        while let Some(k) = n {
            if let Some((t, _)) = self.targets.iter().find(|(_, tn)| *tn == k) {
                return Some(t.clone());
            }
            n = e.doc.parent(k);
        }
        None
    }

    fn node_of(&self, t: &Target) -> Option<NodeId> {
        self.targets.iter().find(|(o, _)| o == t).map(|(_, n)| *n)
    }

    /// Where `node` is drawn: the places painted for it or for what is inside it.
    fn rects_of(&self, node: NodeId) -> Vec<Rect> {
        let Some(e) = self.engine.as_ref() else { return Vec::new() };
        e.list
            .regions
            .iter()
            .filter(|g| {
                let mut k = Some(g.node);
                while let Some(q) = k {
                    if q == node {
                        return true;
                    }
                    k = e.doc.parent(q);
                }
                false
            })
            .map(|g| g.r)
            .collect()
    }

    /// The top of a target in the page (for bringing it into sight).
    fn target_y(&self, node: NodeId) -> usize {
        self.rects_of(node).iter().map(|r| r.y).fold(f32::MAX, |a, b| if b < a { b } else { a }).max(0.0) as usize
    }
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
    if t == HOME || t == HISTORY || t.starts_with("http://") || t.starts_with("https://") {
        return String::from(t);
    }
    let mut s = String::from("https://");
    s.push_str(t);
    if !t.contains('/') {
        s.push('/');
    }
    s
}

/// A PNG with its transparency kept, in the form paint takes: 0xTTRRGGBB, TT = 255 - alpha, the color not
/// premultiplied (`png::decode_alpha` gives it composited over white).
fn decode_with_alpha(data: &[u8]) -> Result<png::Picture, String> {
    let (mut p, alpha) = png::decode_alpha(data)?;
    if !alpha.is_empty() {
        for (v, &a) in p.pixels.iter_mut().zip(alpha.iter()) {
            let a = a as u32;
            // Over white: shown = c * a / 255 + (255 - a), so c = (shown - (255 - a)) * 255 / a.
            let back = |c: u32| if a == 0 { 0 } else { ((c + a).saturating_sub(255) * 255 / a).min(255) };
            *v = (255 - a) << 24 | back(*v >> 16 & 0xFF) << 16 | back(*v >> 8 & 0xFF) << 8 | back(*v & 0xFF);
        }
    }
    Ok(p)
}

/// A picture in the form paint takes; PNG and GIF keep their transparency (what is under them shows through).
fn decode_picture(data: &[u8]) -> Result<png::Picture, String> {
    if png::is_png(data) {
        decode_with_alpha(data)
    } else if jpeg::is_jpeg(data) {
        jpeg::decode(data)
    } else if bmp::is_bmp(data) {
        bmp::decode(data)
    } else if gif::is_gif(data) {
        let (mut p, alpha) = gif::decode_alpha(data)?;
        for (v, &a) in p.pixels.iter_mut().zip(alpha.iter()) {
            *v |= (255 - a as u32) << 24;
        }
        Ok(p)
    } else if webp::is_webp(data) {
        webp::decode(data)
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
    !(t.starts_with("text/") || t.starts_with("image/png") || t.starts_with("image/jpeg") || t.starts_with("image/bmp") || t.starts_with("image/gif") || t.starts_with("image/webp") || t.contains("html") || t.contains("xml"))
}


impl Browser {
    fn new(address: Option<String>, fonts: FontSet) -> Browser {
        Browser { page: empty_page(), back: Vec::new(), forward: Vec::new(), scroll: 0, edit: Edit::None, input: String::new(), chosen: None, status: String::new(), address, tabs: alloc::vec![None], active: 0, fonts, zoom: 1.0, find: String::new(), find_at: 0 }
    }

    /// A page made here (home, warnings): no stylesheets to bring.
    fn local_page(&self, url: &str, text: &str, error: bool) -> Page {
        build_page(url, text, error, &self.fonts, self.zoom, &mut |_| None)
    }

    /// The home page: the bookmarks, then the latest pages visited.
    fn home(&self) -> Page {
        let mut h = String::from(
            "<html><head><title>Acasa</title><style>body{font-family:sans-serif;margin:24px 32px;color:#102030} h1{color:#1a5fb4} li{margin:4px 0}</style></head><body><h1>Acasa</h1><h2>Semne de carte</h2><ul>",
        );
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
        h.push_str("</ul><p>Scrie o adresa sus (clic pe ea sau Ctrl+L) si apasa Enter. Fara JavaScript; descarcarile merg in dosarul primite. Ctrl+T deschide o fila noua; Ctrl+H arata tot istoricul, Ctrl+F cauta in pagina, + si - maresc sau micsoreaza.</p></body></html>");
        self.local_page(HOME, &h, false)
    }

    /// P6-TUF-129: the whole history, newest first (the visits as they were noted: one line per visit).
    fn history(&self) -> Page {
        let hist = read_text(&format!("{}/navigator-istoric.txt", config_dir()));
        let lines: Vec<(&str, &str)> = hist.lines().filter_map(|l| l.split_once('\t')).filter(|(_, u)| !u.is_empty()).collect();
        let mut h = format!(
            "<html><head><title>Istoric</title><style>body{{font-family:sans-serif;margin:24px 32px;color:#102030}} h1{{color:#1a5fb4}} li{{margin:4px 0}} small{{color:#607080}}</style></head><body><h1>Istoric</h1><p>{} pagini vizitate, cele mai noi primele (se pastreaza ultimele 200).</p><ol>",
            lines.len()
        );
        for (title, url) in lines.iter().rev() {
            let name = if title.trim().is_empty() { *url } else { *title };
            h.push_str(&format!("<li><a href=\"{}\">{}</a> <small>{}</small></li>", escape(url), escape(name), escape(url)));
        }
        h.push_str("</ol>");
        if lines.is_empty() {
            h.push_str("<p>Nicio pagina vizitata inca.</p>");
        }
        h.push_str("</body></html>");
        self.local_page(HISTORY, &h, false)
    }

    /// P6-TUF-129: the next zoom step up (`up`) or down, or 100 % (None); the place read stays in sight.
    fn set_zoom(&mut self, up: Option<bool>) {
        let i = ZOOMS.iter().position(|&z| z >= self.zoom - 0.001).unwrap_or(4);
        let z = match up {
            None => 1.0,
            Some(true) => ZOOMS[(i + 1).min(ZOOMS.len() - 1)],
            Some(false) => ZOOMS[i.saturating_sub(1)],
        };
        let before = self.page.height().max(1);
        let at = self.scroll;
        self.zoom = z;
        self.page.zoom = z;
        self.page.relayout(&self.fonts);
        self.scroll = (at * self.page.height() / before).min(self.max_scroll());
        self.status = format!("marime {} % (+ / - / 0)", (z * 100.0 + 0.5) as usize);
        println!("navigator: marime {} %, pagina {} px", (z * 100.0 + 0.5) as usize, self.page.height());
    }

    /// P6-TUF-129: looks for `self.find` again and brings the chosen place into sight.
    fn find_show(&mut self) {
        let all = self.page.found(&self.find, &self.fonts);
        if all.is_empty() {
            self.status = if self.find.is_empty() { String::from("scrie ce cauti; Enter = urmatorul, Esc = gata") } else { format!("\"{}\" nu e in pagina", self.find) };
            if !self.find.is_empty() {
                println!("navigator: cautat \"{}\": nimic", self.find);
            }
            return;
        }
        self.find_at %= all.len();
        let r = all[self.find_at];
        let y = r.y.max(0.0) as usize;
        if y < self.scroll || y + LINE_H > self.scroll + PAGE_H {
            self.scroll = y.saturating_sub(PAGE_H / 3).min(self.max_scroll());
        }
        self.status = format!("\"{}\": {} din {} (Enter = urmatorul, Esc = gata)", self.find, self.find_at + 1, all.len());
        println!("navigator: cautat \"{}\": {} din {}, la y {}", self.find, self.find_at + 1, all.len(), y);
    }

    /// A warning page in red.
    fn warning(&self, url: &str, title: &str, paras: &[&str]) -> Page {
        let mut h = format!("<html><head><title>{0}</title></head><body style=\"font-family:sans-serif;margin:24px 32px;color:#b03020\"><h1>{0}</h1>", escape(title));
        for p in paras {
            h.push_str(&format!("<p>{}</p>", p));
        }
        h.push_str("</body></html>");
        self.local_page(url, &h, true)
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
        self.find.clear();
        if url == HOME {
            self.page = self.home();
            self.status = String::from("pagina de pornire");
            println!("navigator: acasa ({} legaturi)", self.page.links.len());
            return;
        }
        if url == HISTORY {
            self.page = self.history();
            self.status = String::from("istoricul");
            println!("navigator: istoric ({} legaturi)", self.page.links.len());
            return;
        }
        self.status = format!("se incarca {} ...", url);
        self.draw(c, win);
        let (mut url, mut method, mut send) = (url, String::from(method), body.to_vec());
        let mut redirects = 0;
        let t0 = now_ms();
        let resp = loop {
            let accept = "text/html, text/plain;q=0.9, */*;q=0.5";
            let r = match web_get::get(&url, &method, &send, self.address.as_deref(), accept, MAX_DOWNLOAD) {
                Ok(r) => r,
                Err(e) => {
                    println!("navigator: {}: {}", url, e);
                    self.page = self.warning(
                        &url,
                        "Pagina nu se poate deschide",
                        &[&escape(&url), &escape(&e), "Verifica adresa si reteaua. Paginile HTTPS se deschid doar cu un certificat verificat; nu exista \"continua oricum\"."],
                    );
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
                        let why = format!("Pagina sigura (HTTPS) trimitea spre o adresa nesigura: {}", escape(&next));
                        self.page = self.warning(&url, "Redirectionare refuzata", &[&escape(&url), &why, "Daca vrei totusi, scrie adresa sus."]);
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
            let h = format!("<html><head><title>{}</title></head><body style=\"margin:8px\"><img src=\"{}\" alt=\"{}\"></body></html>", escape(&name), escape(&url), escape(&name));
            self.page = self.local_page(&url, &h, false);
            if let Some(p) = self.page.pics.first_mut() {
                *p = Some(if cyber_web::svg::is_svg(&resp.body) {
                    svg_picture(&resp.body, false).ok()
                } else {
                    decode_picture(&resp.body).ok().map(shrink)
                });
            }
            self.page.relayout(&self.fonts);
        } else {
            let t_page = now_ms();
            let text = String::from_utf8_lossy(&resp.body[..resp.body.len().min(MAX_PAGE)]).into_owned();
            let error = resp.status != 200;
            let address = self.address.clone();
            let mut sheets_ms = 0;
            let mut fetch = |u: &str| -> Option<String> {
                let t = now_ms();
                let got = web_get::get(u, "GET", &[], address.as_deref(), "text/css,*/*;q=0.1", MAX_CSS);
                sheets_ms += now_ms() - t;
                match got {
                    Ok(r) if r.status == 200 => {
                        println!("navigator: foaia de stil {} ({} octeti)", u, r.body.len());
                        Some(String::from_utf8_lossy(&r.body).into_owned())
                    }
                    Ok(r) => {
                        println!("navigator: foaia de stil {}: serverul a raspuns {}", u, r.status);
                        None
                    }
                    Err(e) => {
                        println!("navigator: foaia de stil {}: {}", u, e);
                        None
                    }
                }
            };
            self.page = build_page(&url, &text, error, &self.fonts, self.zoom, &mut fetch);
            // Where the time went (the page's own download, its stylesheets, the engine: parse, styles, layout).
            println!(
                "navigator: timpi: pagina {} ms ({} octeti), foile de stil {} ms, motorul {} ms; memorie: {} MiB, libera {} KiB (cel mai mare bloc {} KiB)",
                t_page - t0,
                resp.body.len(),
                sheets_ms,
                (now_ms() - t_page).saturating_sub(sheets_ms),
                HEAP.size() >> 20,
                HEAP.free() / 1024,
                HEAP.largest() / 1024
            );
            if error && self.page.blank() {
                self.page = self.warning(&url, &format!("Serverul a raspuns {}", resp.status), &[]);
            }
        }
        self.status = if resp.status == 200 { String::from("gata") } else { format!("serverul a raspuns {}", resp.status) };
        println!(
            "navigator: deschis {} ({}): {} cutii, {} legaturi, {} imagini, {} formulare, {} foi de stil; titlu: {}",
            url,
            resp.status,
            self.page.boxes(),
            self.page.links.len(),
            self.page.images.len(),
            self.page.forms.len(),
            self.page.sheets,
            self.page.title
        );
        if resp.status == 200 {
            self.remember_visit();
        }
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
        let bg = i >= self.page.img_nodes.len();
        // A data: URL carries the picture itself; anything else is fetched.
        let body = match cyber_web::dataurl::parse(&url) {
            Some((_, bytes)) => Ok(bytes),
            None => web_get::get(&url, "GET", &[], self.address.as_deref(), "image/png, image/jpeg, image/gif, image/webp, image/bmp, image/svg+xml", MAX_PICTURE)
                .map_err(|e| e.to_string())
                .and_then(|r| if r.status != 200 { Err(format!("serverul a raspuns {}", r.status)) } else { Ok(r.body) }),
        };
        let result = body.and_then(|body| if cyber_web::svg::is_svg(&body) { svg_picture(&body, bg) } else { decode_picture(&body).map(shrink) });
        // A data: URL is shown by its start only.
        let url = if url.len() > 40 && url.starts_with("data:") { format!("{}…", url.chars().take(30).collect::<String>()) } else { url };
        match result {
            Ok(p) => {
                let kind = if bg { "imaginea de fundal" } else { "imaginea" };
                if p.svg.is_some() {
                    println!("navigator: {} {} (SVG) din {}", kind, i + 1, url);
                } else {
                    println!("navigator: {} {} ({}x{}) din {}", kind, i + 1, p.w, p.h, url);
                }
                self.page.pics[i] = Some(Some(p));
                // A background does not change the layout: drawing again is enough.
                if !bg {
                    self.page.relayout(&self.fonts);
                }
            }
            Err(e) => {
                println!("navigator: imaginea {}: {}", i + 1, e);
                self.page.pics[i] = Some(None);
            }
        }
        true
    }

    /// P6-TUF-90: the tab shown, put away (its pictures let go: they load again when it is shown).
    fn stash(&mut self) -> Tab {
        let mut page = core::mem::replace(&mut self.page, empty_page());
        let had = page.pics.iter().any(|p| matches!(p, Some(Some(_))));
        for p in page.pics.iter_mut() {
            *p = None;
        }
        if had {
            page.relayout(&self.fonts);
        }
        Tab { page, back: core::mem::take(&mut self.back), forward: core::mem::take(&mut self.forward), scroll: self.scroll, chosen: self.chosen.take() }
    }

    /// The current value of a form's field.
    fn field_value(&self, f: usize, name: &str) -> String {
        self.page.forms.get(f).and_then(|fm| fm.fields.iter().find(|(n, _)| n == name)).map(|(_, v)| v.clone()).unwrap_or_default()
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
                self.input = self.field_value(f, &name);
                self.status = format!("scrie in campul {} al formularului {}; Enter = trimite, Esc = renunta", name, f + 1);
                self.chosen = Some(Target::Field(f, name.clone()));
                self.edit = Edit::Field(f, name);
            }
            Target::Submit(f) => self.submit(f, None, win, c),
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

    fn show(&mut self, t: Tab) {
        self.page = t.page;
        self.back = t.back;
        self.forward = t.forward;
        self.scroll = t.scroll;
        self.chosen = t.chosen;
        self.edit = Edit::None;
        self.find.clear();
        if self.page.zoom != self.zoom {
            self.page.zoom = self.zoom;
            self.page.relayout(&self.fonts);
        }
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

    fn scroll_by(&mut self, down: bool, amount: usize) {
        let max = self.max_scroll();
        self.scroll = if down { (self.scroll + amount).min(max) } else { self.scroll.saturating_sub(amount) };
    }

    /// False when the window should close.
    fn key(&mut self, k: char, win: &Window, c: &mut Canvas) -> bool {
        if self.edit != Edit::None {
            if self.edit == Edit::Find {
                match k {
                    '\u{1b}' => {
                        self.edit = Edit::None;
                        self.find.clear();
                        self.status.clear();
                    }
                    '\n' => {
                        self.find_at += 1;
                        self.find_show();
                    }
                    '\u{8}' => {
                        self.find.pop();
                        self.find_at = 0;
                        self.find_show();
                    }
                    c if cyber_user::text::typed(c) && self.find.chars().count() < 100 => {
                        self.find.push(c);
                        self.find_at = 0;
                        self.find_show();
                    }
                    _ => {}
                }
                return true;
            }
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
                    Edit::None | Edit::Find => {}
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
            '+' | '=' => self.set_zoom(Some(true)),
            '-' => self.set_zoom(Some(false)),
            '0' => self.set_zoom(None),
            '\t' => {
                let all = &self.page.targets;
                if !all.is_empty() {
                    let next = self.chosen.as_ref().and_then(|t| all.iter().position(|(a, _)| a == t)).map_or(0, |i| (i + 1) % all.len());
                    let (t, node) = all[next].clone();
                    self.status = match &t {
                        Target::Link(n) => format!("legatura {}: {} (Enter = deschide)", n + 1, self.page.links.get(*n).map_or("", |s| s.as_str())),
                        Target::Field(f, name) => format!("campul {} al formularului {} (Enter = scrie in el)", name, f + 1),
                        Target::Submit(f) => format!("butonul formularului {} (Enter = trimite)", f + 1),
                    };
                    println!("navigator: ales {}", self.status);
                    self.chosen = Some(t);
                    // Bring it into sight.
                    let y = self.page.target_y(node);
                    if y < self.scroll || y + LINE_H > self.scroll + PAGE_H {
                        self.scroll = y.saturating_sub(PAGE_H / 3).min(self.max_scroll());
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

    fn max_scroll(&self) -> usize {
        self.page.height().saturating_sub(PAGE_H)
    }

    /// The target under window point (x, y), if it is on the page.
    fn target_at(&self, x: usize, y: usize) -> Option<Target> {
        if x >= PAGE_W || !(PAGE_Y..PAGE_Y + PAGE_H).contains(&y) {
            return None;
        }
        self.page.target_at(x as f32, (y - PAGE_Y + self.scroll) as f32)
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
            self.scroll = self.max_scroll() * (y - PAGE_Y) / PAGE_H.max(1);
            return true;
        }
        if let Some(t) = self.target_at(x, y) {
            self.activate(t, win, c);
        } else if self.edit != Edit::None {
            self.edit = Edit::None;
            self.status.clear();
        }
        true
    }

    /// P6-TUF-90: a right click on a link opens it in a new tab.
    fn right_click(&mut self, x: usize, y: usize, win: &Window, c: &mut Canvas) {
        if let Some(Target::Link(n)) = self.target_at(x, y) {
            if let Some(url) = self.page.links.get(n).cloned() {
                println!("navigator: legatura {} intr-o fila noua -> {}", n + 1, url);
                self.new_tab(&url, win, c);
            }
        }
    }

    /// What the page cannot draw by itself: the values in the fields and buttons, and the frame of the chosen target.
    fn overlay(&self) -> DisplayList {
        let mut out = DisplayList::default();
        let Some(e) = self.page.engine.as_ref() else { return out };
        for (t, node) in &self.page.targets {
            let (text, hint) = match t {
                Target::Field(f, name) => {
                    let editing = self.edit == Edit::Field(*f, name.clone());
                    let v = if editing { format!("{}_", self.input) } else { self.field_value(*f, name) };
                    let el = e.doc.element(*node);
                    if el.is_some_and(|el| el.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("password"))) {
                        (v.chars().map(|ch| if ch == '_' && editing { '_' } else { '\u{2022}' }).collect(), false)
                    } else if v.is_empty() {
                        (String::from(el.and_then(|el| el.attr("placeholder")).unwrap_or("")), true)
                    } else {
                        (v, false)
                    }
                }
                Target::Submit(_) if e.doc.is_html(*node, &["input"]) => {
                    (String::from(e.doc.element(*node).and_then(|el| el.attr("value")).unwrap_or("Trimite")), false)
                }
                _ => continue,
            };
            let Some(&b) = e.lay.of_node.get(*node).and_then(|v| v.first()) else { continue };
            let bx = &e.lay.boxes[b];
            let r = bx.frame.content;
            if text.is_empty() || r.w <= 0.0 {
                continue;
            }
            let s = bx.style.clone();
            let face = self.fonts.pick(&s);
            let (asc, desc, _) = self.fonts.vmetrics(face, s.font_size);
            let y = r.y + (r.h - asc - desc) / 2.0 + asc;
            let x = if matches!(t, Target::Submit(_)) { r.x + ((r.w - self.fonts.measure(&text, face, s.font_size)) / 2.0).max(0.0) } else { r.x + 1.0 };
            let mut color = s.color;
            if hint {
                color.a *= 0.5;
            }
            out.items.push(Item::PushClip(bx.frame.padding_box()));
            out.items.push(Item::Text { x, y, text, style: s, color });
            out.items.push(Item::PopClip);
        }
        // Those came from the layout: drawn at the page's zoom like the page (what follows is already zoomed).
        out.zoom(self.page.zoom);
        // P6-TUF-129: the words found, in yellow; the chosen one in orange.
        if !self.find.is_empty() {
            for (i, r) in self.page.found(&self.find, &self.fonts).into_iter().enumerate() {
                let (g, a) = if i == self.find_at { (0x90 as f64, 0.55) } else { (0xD8 as f64, 0.4) };
                out.items.push(Item::Rect { r, color: cyber_web::css::color::Rgba { r: 0xFF as f64, g, b: 0x00 as f64, a } });
            }
        }
        // The chosen link, field or button: a frame around each place it is drawn.
        if let Some(node) = self.chosen.as_ref().and_then(|t| self.page.node_of(t)) {
            let blue = cyber_web::css::color::Rgba { r: 0x20 as f64, g: 0x70 as f64, b: 0xC0 as f64, a: 1.0 };
            for r in self.page.rects_of(node) {
                let (x, y, w, h) = (r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
                for side in [Rect { x, y, w, h: 2.0 }, Rect { x, y: y + h - 2.0, w, h: 2.0 }, Rect { x, y, w: 2.0, h }, Rect { x: x + w - 2.0, y, w: 2.0, h }] {
                    out.items.push(Item::Rect { r: side, color: blue });
                }
            }
        }
        out
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        // The page, scrolled, in its part of the window.
        self.scroll = self.scroll.min(self.max_scroll());
        if let Some(e) = self.page.engine.as_ref() {
            let extra = self.overlay();
            let pics = PicSet::of(&self.page);
            let mut t = paint::Target { pixels: &mut c.pixels[PAGE_Y * W..(PAGE_Y + PAGE_H) * W], width: PAGE_W, height: PAGE_H, stride: W, scroll_x: 0.0, scroll_y: self.scroll as f32 };
            paint::draw(&e.list, &mut t, &self.fonts, &pics);
            paint::draw(&extra, &mut t, &self.fonts, &pics);
        }
        // The scroll bar.
        let total = self.page.height();
        if total > PAGE_H {
            let bar_h = (PAGE_H * PAGE_H / total).max(20);
            let bar_y = PAGE_Y + (PAGE_H - bar_h) * self.scroll / self.max_scroll().max(1);
            c.fill(W - SCROLLBAR, PAGE_Y, SCROLLBAR, PAGE_H, BAR);
            c.fill(W - SCROLLBAR + 2, bar_y, SCROLLBAR - 4, bar_h, DIM);
        }
        // The bar on top.
        c.fill(0, 0, W, PAGE_Y, BAR);
        for &(label, x, w) in &BUTTONS {
            let off = (label == "<" && self.back.is_empty()) || (label == ">" && self.forward.is_empty());
            c.fill(x, 6, w, BAR_H - 12, if off { 0x00_E2_E7_EC } else { BUTTON });
            c.text(x + (w - label.len() * 6) / 2, 6 + (BAR_H - 12 - 7) / 2, label, if off { DIM } else { WHITE }, 1);
        }
        let (label, shown, active) = match &self.edit {
            Edit::Address => (String::new(), format!("{}_", self.input), true),
            Edit::Field(f, name) => (format!("F{}.{} = ", f + 1, name), format!("{}_", self.input), true),
            Edit::Find => (String::from("Cauta in pagina: "), format!("{}_", self.find), true),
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
    let mut b = Browser::new(address, load_fonts());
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
            Some(Event::Ctrl('f')) => {
                b.edit = Edit::Find;
                b.find_at = 0;
                b.find_show();
            }
            Some(Event::Ctrl('h')) => b.open(HISTORY, "GET", &[], true, &win, &mut c),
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
