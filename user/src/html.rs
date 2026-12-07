//! A tolerant HTML-to-text renderer (P6-53, C-68 F6a), written for Cyber Universe from the public WHATWG HTML
//! specification (only as a reference for tag and entity names; no code from other browsers). It understands
//! enough for simple pages and documentation: the title, headings, paragraphs, lists, quotes, preformatted text,
//! simple tables, images (their `alt` text), links, which are numbered `[N]` in the text, and (F6b, P6-61) forms:
//! `[formular F1]`, fields `[F1.nume: valoare]`, buttons `[F1: buton "..."]`. Scripts, styles and
//! the rest of `<head>` are skipped; broken markup never stops it (it just becomes text or is ignored).
//! Basic CSS (F6b, P6-61): what the page hides does not show — the `hidden` attribute, `style="display:none"` /
//! `visibility:hidden`, and rules in `<style>` with simple selectors (`tag`, `.clasa`, `#id`, `tag.clasa`, lists with
//! commas; rules inside `@media` and selectors with spaces or `:` are ignored, so nothing is hidden by mistake).
//! Form fields in hidden parts are still sent, as browsers do (CSS spec: `display` only changes the rendering).
//! Included with `#[path]` by /bin/web; it only needs `alloc`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// A page turned into text lines no wider than the width asked for.
pub struct Doc {
    pub title: String,
    pub lines: Vec<String>,
    /// The `href` of every numbered link, in order (link N is `links[N - 1]`), as written in the page.
    pub links: Vec<String>,
    /// F6b (P6-61 step 6): the page's forms, numbered `F1`, `F2`... in the text.
    pub forms: Vec<Form>,
    /// F6b: the `src` of every image shown (not hidden), in order, as written in the page (`web --imagine N`).
    pub images: Vec<String>,
    /// P6-TUF-90 (navigator v2): the styles the marks of `render_marked` point to; `styles[0]` is the plain one.
    /// Empty for `render` (no marks).
    #[allow(dead_code)] // read by /bin/navigator, not by /bin/web
    pub styles: Vec<Style>,
    /// The page's own background (`body` / `html`), if it sets one.
    #[allow(dead_code)]
    pub page_bg: Option<u32>,
    /// How many tables were laid out in columns (the others are one cell after another).
    #[allow(dead_code)]
    pub tables: usize,
}

/// P6-TUF-90: what basic CSS can say about a piece of text (CSS 2.1: colours, weight, style, decoration, alignment).
/// The colours are 0x00RRGGBB; None = not set (the window's own colours).
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Style {
    pub color: Option<u32>,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// 0 = left, 1 = centre, 2 = right.
    pub align: u8,
}

/// A form: where it goes, how (`get` or `post`), and its fields with the values they have at the start
/// (hidden ones included; a checkbox or radio only when checked; a select with its selected or first option).
#[derive(Clone)]
pub struct Form {
    pub action: String,
    pub method: String,
    pub fields: Vec<(String, String)>,
}

/// P6-TUF-51 (the window browser): `render_marked` puts these private-use characters in the lines, so a window can
/// draw links, images and headings; they take no room when lines are wrapped. A link's text is between `LINK_START`
/// and `LINK_END`, followed by its ` [N]`; an image is a line of its own, `IMAGE` + its number in `images` (from 1) +
/// `IMAGE` + its `alt` text; a heading line starts with `HEADING` and the level digit.
pub const LINK_START: char = '\u{E000}';
pub const LINK_END: char = '\u{E001}';
pub const IMAGE: char = '\u{E002}';
pub const HEADING: char = '\u{E003}';
/// P6-TUF-90: a line of a block with a background or an alignment starts with `BLOCK` + the style mark of the block.
pub const BLOCK: char = '\u{E004}';
/// P6-TUF-90: a line of a table laid out in columns starts with `TABLE_ROW`; `CELL` stands between two cells (the window
/// draws a line there, `CELL_GAP` letters wide); a line `TABLE_RULE` + the table's width in letters is a ruled line.
pub const TABLE_ROW: char = '\u{E005}';
pub const CELL: char = '\u{E006}';
pub const TABLE_RULE: char = '\u{E007}';
pub const CELL_GAP: usize = 3;
/// P6-TUF-90: from here on the text has style N: the character `STYLE_BASE + N` (N < `MAX_STYLES`).
pub const STYLE_BASE: u32 = 0xE010;
pub const MAX_STYLES: usize = 0xF0;

/// The style number of a style mark, if `c` is one.
pub fn style_of(c: char) -> Option<usize> {
    let v = c as u32;
    (STYLE_BASE..STYLE_BASE + MAX_STYLES as u32).contains(&v).then(|| (v - STYLE_BASE) as usize)
}

fn style_char(id: usize) -> char {
    char::from_u32(STYLE_BASE + id.min(MAX_STYLES - 1) as u32).unwrap_or(' ')
}

/// Elements whose content is never shown.
const HIDDEN: [&str; 7] = ["script", "style", "head", "template", "svg", "iframe", "object"];
/// Elements that start and end a block of text.
const BLOCKS: [&str; 33] = [
    "p", "div", "section", "article", "header", "footer", "nav", "main", "aside", "h1", "h2", "h3", "h4", "h5", "h6",
    "ul", "ol", "li", "table", "tr", "blockquote", "pre", "hr", "form", "dl", "dt", "dd", "figure", "figcaption",
    "address", "body", "html", "details",
];

struct Builder {
    width: usize,
    /// P6-TUF-51: the marks for the window browser are written.
    marks: bool,
    lines: Vec<String>,
    /// The text of the block being built (spaces already collapsed, except in `<pre>`).
    text: String,
    links: Vec<String>,
    /// The `href` of the open `<a>`, if it gets a number.
    open_link: Option<String>,
    /// Open lists: true = numbered (`<ol>`), with its counter.
    lists: Vec<(bool, u32)>,
    /// The prefix of the first line of the current block (list bullet), the following lines get spaces.
    bullet: String,
    heading: u8,
    quote: usize,
    pre: usize,
    hidden: usize,
    /// Cells already written in the current table row.
    cells: usize,
    title: String,
    in_title: bool,
    forms: Vec<Form>,
    /// The open `<form>` (index in `forms`).
    form: Option<usize>,
    /// The open `<select>`: its field index and whether an option was marked `selected`.
    select: Option<(usize, bool)>,
    /// Inside a `<select>` (also one without a name): its options' text is not shown.
    in_select: bool,
    images: Vec<String>,
    /// Simple selectors whose rules say `display:none` / `visibility:hidden`.
    css: Vec<Selector>,
    /// The element hidden by CSS we are inside: its name, how many elements of the same name and how many other
    /// elements are open inside it.
    off: Option<(String, usize, usize)>,
    /// P6-TUF-90 (marks only): the open elements, with their style number and whether they are blocks.
    stack: Vec<(String, usize, bool)>,
    styles: Vec<Style>,
    /// The `<style>` rules with simple selectors, in the order of the page.
    rules: Vec<(Selector, String)>,
    /// The style number last written in the text (`usize::MAX` = write one before the next letter).
    emitted: usize,
    /// The tables being read (the innermost last).
    tables: Vec<Table>,
    page_bg: Option<u32>,
    /// How many tables were laid out in columns.
    tables_laid: usize,
}

/// P6-TUF-90: a table being read, to be laid out in columns at its end.
struct Table {
    rows: Vec<Vec<Cell>>,
    /// The open cell: the line it started at, whether it is a header cell, its style number.
    open: Option<(usize, bool, usize)>,
    /// Laid out one cell after another (a table inside it).
    linear: bool,
    indent: String,
}

struct Cell {
    lines: Vec<String>,
    th: bool,
    style: usize,
}

/// The words of a cell's lines by paragraph (an empty line ends one); the marks of block lines and headings dropped,
/// a word that is only marks joined to the next one (it takes no room).
fn cell_words(lines: &[String]) -> Vec<Vec<String>> {
    let mut paras: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut pending = String::new();
    for l in lines {
        let mut clean = String::new();
        let mut skip = false;
        for c in l.chars() {
            if skip {
                skip = false;
            } else if c == BLOCK || c == HEADING {
                skip = true;
            } else {
                clean.push(c);
            }
        }
        if chars(clean.trim()) == 0 {
            pending.push_str(clean.trim());
            if !cur.is_empty() {
                paras.push(core::mem::take(&mut cur));
            }
            continue;
        }
        for w in clean.split(' ').filter(|w| !w.is_empty()) {
            pending.push_str(w);
            if chars(w) > 0 {
                cur.push(core::mem::take(&mut pending));
            }
        }
    }
    if !pending.is_empty() {
        match cur.last_mut() {
            Some(w) => w.push_str(&pending),
            None => cur.push(pending),
        }
    }
    if !cur.is_empty() {
        paras.push(cur);
    }
    paras
}

/// A cell's paragraphs wrapped at `width` letters; each line with the style it starts with (`start` for the first).
fn wrap_cell(paras: &[Vec<String>], width: usize, start: usize) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut cur = start;
    for (pi, p) in paras.iter().enumerate() {
        if pi > 0 {
            out.push((String::new(), cur));
        }
        let mut line = String::new();
        let mut line_start = cur;
        for w in p {
            if !line.is_empty() && chars(&line) + 1 + chars(w) > width {
                out.push((core::mem::take(&mut line), line_start));
                line_start = cur;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(w);
            for ch in w.chars() {
                if let Some(st) = style_of(ch) {
                    cur = st;
                }
            }
        }
        if !line.is_empty() {
            out.push((line, line_start));
        }
    }
    out
}

/// A compound selector: an optional tag name, classes and an id that must all match.
struct Selector {
    tag: Option<String>,
    classes: Vec<String>,
    id: Option<String>,
}

impl Selector {
    /// `div`, `.a`, `#b`, `p.a.c`, `span#b`; None for anything else (descendants, `:hover`, `[attr]`, `*`...).
    fn parse(s: &str) -> Option<Selector> {
        let s = s.trim();
        if s.is_empty() || s.contains(|c: char| c.is_whitespace() || ":[]>+~*()".contains(c)) {
            return None;
        }
        let mut sel = Selector { tag: None, classes: Vec::new(), id: None };
        let mut rest = s;
        let first = rest.find(['.', '#']).unwrap_or(rest.len());
        if first > 0 {
            sel.tag = Some(rest[..first].to_ascii_lowercase());
        }
        rest = &rest[first..];
        while !rest.is_empty() {
            let kind = rest.as_bytes()[0];
            let body = &rest[1..];
            let n = body.find(['.', '#']).unwrap_or(body.len());
            if n == 0 {
                return None;
            }
            if kind == b'.' {
                sel.classes.push(body[..n].to_string());
            } else if sel.id.replace(body[..n].to_string()).is_some() {
                return None;
            }
            rest = &body[n..];
        }
        Some(sel)
    }

    fn matches(&self, name: &str, attrs: &str) -> bool {
        if self.tag.as_deref().is_some_and(|t| t != name) {
            return false;
        }
        if let Some(id) = &self.id {
            if attr(attrs, "id").map(|v| v.trim()) != Some(id.as_str()) {
                return false;
            }
        }
        let class = attr(attrs, "class").unwrap_or("");
        self.classes.iter().all(|c| class.split_ascii_whitespace().any(|w| w == c))
    }
}

/// Whether CSS declarations hide the element (`display: none`, `visibility: hidden`).
fn hides(decls: &str) -> bool {
    let d: String = decls.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    d.split(';').any(|x| {
        let x = x.trim_end_matches("!important");
        x == "display:none" || x == "visibility:hidden"
    })
}

/// The selectors hidden by the `<style>` sheets of the page.
fn hidden_selectors(html: &str) -> Vec<Selector> {
    let mut out = Vec::new();
    style_sheets(html, &mut |sels, decls| {
        if hides(decls) {
            out.extend(sels.split(',').filter_map(Selector::parse));
        }
    });
    out
}

/// P6-TUF-90: every rule of the page's `<style>` sheets with a simple selector, with its declarations.
fn style_rules(html: &str) -> Vec<(Selector, String)> {
    let mut out = Vec::new();
    style_sheets(html, &mut |sels, decls| {
        for sel in sels.split(',').filter_map(Selector::parse) {
            out.push((sel, String::from(decls)));
        }
    });
    out
}

/// Calls `rule(selectors, declarations)` for each rule of the `<style>` sheets meant for the screen.
fn style_sheets(html: &str, rule: &mut dyn FnMut(&str, &str)) {
    let mut rest = html;
    while let Some(p) = find_ci(rest, "<style") {
        rest = &rest[p..];
        let Some(gt) = tag_end(rest) else { break };
        let media = attr(&rest[6..gt], "media").map(|m| m.trim().to_ascii_lowercase());
        rest = &rest[gt + 1..];
        let end = find_ci(rest, "</style").unwrap_or(rest.len());
        if media.as_deref().is_none_or(|m| m.is_empty() || m == "all" || m == "screen") {
            sheet_rules(&rest[..end], rule);
        }
        rest = &rest[end..];
    }
}

/// Reads a style sheet: comments dropped, `@` blocks skipped whole, each rule given to `rule`.
fn sheet_rules(css: &str, rule: &mut dyn FnMut(&str, &str)) {
    let mut clean = String::new();
    let mut rest = css;
    while let Some(p) = rest.find("/*") {
        clean.push_str(&rest[..p]);
        rest = rest[p + 2..].find("*/").map_or("", |e| &rest[p + 2 + e + 2..]);
    }
    clean.push_str(rest);
    let mut rest = clean.as_str();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        if rest.starts_with('@') {
            // `@import ...;` or `@media ... { ... }`: skipped (nested braces counted).
            let semi = rest.find(';').unwrap_or(rest.len());
            let brace = rest.find('{').unwrap_or(rest.len());
            if semi < brace {
                rest = &rest[(semi + 1).min(rest.len())..];
                continue;
            }
            let mut depth = 0;
            let mut cut = rest.len();
            for (i, c) in rest.char_indices().skip(brace) {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            cut = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            rest = &rest[cut..];
            continue;
        }
        let Some(open) = rest.find('{') else { break };
        let close = rest[open..].find('}').map_or(rest.len(), |c| open + c);
        rule(&rest[..open], &rest[open + 1..close]);
        rest = &rest[(close + 1).min(rest.len())..];
    }
}

/// P6-TUF-90: the colour names most pages use (CSS Color, basic and a few extended ones).
const COLOURS: [(&str, u32); 30] = [
    ("black", 0x000000), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF),
    ("yellow", 0xFFFF00), ("gray", 0x808080), ("grey", 0x808080), ("silver", 0xC0C0C0), ("maroon", 0x800000),
    ("navy", 0x000080), ("purple", 0x800080), ("teal", 0x008080), ("olive", 0x808000), ("orange", 0xFFA500),
    ("lime", 0x00FF00), ("aqua", 0x00FFFF), ("fuchsia", 0xFF00FF), ("brown", 0xA52A2A), ("pink", 0xFFC0CB),
    ("darkred", 0x8B0000), ("darkgreen", 0x006400), ("darkblue", 0x00008B), ("lightgray", 0xD3D3D3),
    ("lightgrey", 0xD3D3D3), ("whitesmoke", 0xF5F5F5), ("gainsboro", 0xDCDCDC), ("darkgray", 0xA9A9A9),
    ("lightyellow", 0xFFFFE0), ("lightblue", 0xADD8E6),
];

/// A CSS colour (`#abc`, `#aabbcc`, `rgb(1, 2, 3)`, `rgba(...)`, a name) as 0x00RRGGBB; None for anything else and for
/// fully transparent ones.
pub fn parse_color(v: &str) -> Option<u32> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        let d: Vec<u32> = h.chars().map(|c| c.to_digit(16)).collect::<Option<Vec<u32>>>()?;
        return match d.len() {
            3 | 4 => Some(d[0] * 0x11_0000 + d[1] * 0x1100 + d[2] * 0x11),
            6 | 8 => Some(d[0] << 20 | d[1] << 16 | d[2] << 12 | d[3] << 8 | d[4] << 4 | d[5]),
            _ => None,
        };
    }
    if let Some(inner) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let parts: Vec<&str> = inner.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let mut out = 0u32;
        for p in &parts[..3] {
            let n = match p.strip_suffix('%') {
                Some(pc) => pc.parse::<f32>().ok()? * 2.55,
                None => p.parse::<f32>().ok()?,
            };
            out = out << 8 | n.clamp(0.0, 255.0) as u32;
        }
        if parts.get(3).and_then(|a| a.trim_end_matches('%').parse::<f32>().ok()) == Some(0.0) {
            return None;
        }
        return Some(out);
    }
    COLOURS.iter().find(|(n, _)| *n == v).map(|&(_, c)| c)
}

/// The colour in a `background` value (`url(x) no-repeat #fff`): the first part that is one.
fn background_color(v: &str) -> Option<u32> {
    if let Some(i) = v.find("rgb") {
        return parse_color(&v[i..v[i..].find(')').map_or(v.len(), |e| i + e + 1)]);
    }
    v.split_whitespace().find_map(parse_color)
}

/// Applies CSS declarations (`color: red; font-weight: bold`) to a style (only the properties the browser draws).
fn apply(s: &mut Style, decls: &str) {
    for d in decls.split(';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.to_ascii_lowercase();
        let v = v.trim().trim_end_matches("important").trim_end().trim_end_matches('!').trim();
        match k.as_str() {
            "color" => {
                if let Some(c) = parse_color(v) {
                    s.color = Some(c);
                }
            }
            "background-color" | "background" => {
                if v == "none" || v.starts_with("transparent") {
                    s.bg = None;
                } else if let Some(c) = background_color(v) {
                    s.bg = Some(c);
                }
            }
            "font-weight" => s.bold = v.starts_with("bold") || v.parse::<u32>().is_ok_and(|n| n >= 600),
            "font-style" => s.italic = v.starts_with("italic") || v.starts_with("oblique"),
            "text-decoration" | "text-decoration-line" => {
                s.underline = v.contains("underline");
                s.strike = v.contains("line-through");
            }
            "text-align" => {
                s.align = match v {
                    "center" => 1,
                    "right" | "end" => 2,
                    _ => 0,
                }
            }
            _ => {}
        }
    }
}

/// The link colour the browser gives `<a href>` (a page's own rules may change it).
pub const LINK_COLOR: u32 = 0x1A_5F_B4;
/// The background of code (`code`, `kbd`, `pre`...) and of marked text (`mark`).
const CODE_BG: u32 = 0xEE_F0_F2;
const MARK_BG: u32 = 0xFF_F3_A0;
const HEADER_BG: u32 = 0xE8_EE_F4;

/// Elements whose end tag may be left out (WHATWG "optional tags"), so a hidden one also ends where it would close.
const OPTIONAL_END: [&str; 8] = ["p", "li", "dt", "dd", "tr", "td", "th", "option"];

/// Elements that have no end tag.
const VOID: [&str; 13] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

impl Builder {
    /// The current form, or a form of its own for a field outside any `<form>` (it still shows, with a number).
    fn form_index(&mut self) -> usize {
        match self.form {
            Some(i) => i,
            None => {
                self.forms.push(Form { action: String::new(), method: String::from("get"), fields: Vec::new() });
                self.forms.len() - 1
            }
        }
    }

    fn field_label(&mut self, f: usize, name: &str, shown: &str) {
        let mut s = String::from(" [F");
        s.push_str(&(f + 1).to_string());
        if !name.is_empty() {
            s.push('.');
            s.push_str(name);
        }
        s.push_str(": ");
        s.push_str(shown);
        s.push_str("] ");
        self.push_text(&s);
    }

    /// `<input>`, `<button>`, `<textarea>` (with its text), `<select>` / `<option>`.
    fn form_tag(&mut self, name: &str, attrs: &str, text: Option<&str>) {
        let field = attr(attrs, "name").map(decode).unwrap_or_default();
        let value = attr(attrs, "value").map(decode).unwrap_or_default();
        match name {
            "input" | "button" => {
                let kind = attr(attrs, "type").map(|t| t.to_ascii_lowercase()).unwrap_or_else(|| {
                    String::from(if name == "button" { "submit" } else { "text" })
                });
                let f = self.form_index();
                match kind.as_str() {
                    "hidden" => {
                        if !field.is_empty() {
                            self.forms[f].fields.push((field, value));
                        }
                    }
                    "submit" | "button" | "image" | "reset" => {
                        let inner = text.map(|t| decode(t).split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
                        let label = if !value.is_empty() { value } else if !inner.is_empty() { inner } else { String::from("Trimite") };
                        let mut s = String::from("buton \"");
                        s.push_str(label.trim());
                        s.push('"');
                        self.field_label(f, "", &s);
                    }
                    "checkbox" | "radio" => {
                        let on = has_attr(attrs, "checked");
                        let v = if value.is_empty() { String::from("on") } else { value };
                        let mut s = String::from(if on { "(x) " } else { "( ) " });
                        s.push_str(&v);
                        self.field_label(f, &field, &s);
                        if on && !field.is_empty() {
                            self.forms[f].fields.push((field, v));
                        }
                    }
                    _ => {
                        let shown = if kind == "password" { "*".repeat(value.chars().count()) } else { value.clone() };
                        let shown = if shown.is_empty() { String::from("___") } else { shown };
                        self.field_label(f, &field, &shown);
                        if !field.is_empty() {
                            self.forms[f].fields.push((field, value));
                        }
                    }
                }
            }
            "textarea" => {
                let f = self.form_index();
                let v = decode(text.unwrap_or("")).trim().to_string();
                let shown = if v.is_empty() { String::from("___") } else { v.clone() };
                self.field_label(f, &field, &shown);
                if !field.is_empty() {
                    self.forms[f].fields.push((field, v));
                }
            }
            "select" => {
                let f = self.form_index();
                self.field_label(f, &field, "alegere");
                self.in_select = true;
                if field.is_empty() {
                    self.select = None;
                } else {
                    self.forms[f].fields.push((field, String::new()));
                    self.select = Some((self.forms[f].fields.len() - 1, false));
                }
            }
            "option" => {
                if let (Some((i, chosen)), Some(f)) = (self.select, self.form.or(self.forms.len().checked_sub(1))) {
                    let selected = has_attr(attrs, "selected");
                    let first = self.forms[f].fields[i].1.is_empty() && !chosen;
                    if selected || first {
                        self.forms[f].fields[i].1 = value;
                        self.select = Some((i, chosen || selected));
                    }
                }
            }
            _ => {}
        }
    }

    fn indent(&self) -> String {
        let mut s = String::new();
        for _ in 0..self.quote {
            s.push_str("> ");
        }
        for _ in 0..self.lists.len().saturating_sub(1) {
            s.push_str("  ");
        }
        s
    }

    fn blank(&mut self) {
        if self.lines.last().is_some_and(|l| !l.is_empty()) {
            self.lines.push(String::new());
        }
    }

    /// Ends the current block: its text becomes wrapped lines.
    fn flush(&mut self) {
        let text = core::mem::take(&mut self.text);
        let bullet = core::mem::take(&mut self.bullet);
        if self.pre > 0 {
            let mut ind = self.indent();
            ind.push_str(&self.block_mark());
            for l in text.trim_matches('\n').split('\n') {
                let mut line = ind.clone();
                line.push_str(l.trim_end());
                self.lines.push(line);
            }
            return;
        }
        let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            return;
        }
        let mut ind = self.indent();
        ind.push_str(&self.block_mark());
        let mut first = ind.clone();
        let mut rest = ind;
        let mut width = self.width;
        if self.heading > 0 && self.marks {
            first.push(HEADING);
            first.push((b'0' + self.heading.min(9)) as char);
            // Big letters: the first two levels are drawn larger, so their lines are shorter.
            if self.heading <= 2 {
                width = width * 2 / 3;
            }
            self.blank();
        } else if self.heading > 0 {
            for _ in 0..self.heading {
                first.push('#');
            }
            first.push(' ');
            self.blank();
        } else if !bullet.is_empty() {
            first.push_str(&bullet);
            for _ in 0..chars(&bullet) {
                rest.push(' ');
            }
        }
        let mut line = first;
        let mut empty = true;
        for w in words {
            if !empty && chars(&line) + 1 + chars(w) > width {
                self.lines.push(core::mem::replace(&mut line, rest.clone()));
                empty = true;
            }
            if !empty {
                line.push(' ');
            }
            line.push_str(w);
            empty = false;
        }
        self.lines.push(line);
        if self.heading > 0 {
            self.blank();
        }
    }

    fn push_text(&mut self, s: &str) {
        if self.select.is_some() || self.in_select {
            return; // the options of a <select> show as one field, not as text
        }
        if self.in_title {
            for c in s.chars() {
                if c.is_whitespace() {
                    if !self.title.ends_with(' ') && !self.title.is_empty() {
                        self.title.push(' ');
                    }
                } else {
                    self.title.push(c);
                }
            }
            return;
        }
        if self.hidden > 0 || self.off.is_some() {
            return;
        }
        if self.pre > 0 {
            for c in s.chars() {
                if !c.is_whitespace() {
                    self.mark_style();
                }
                self.text.push(c);
            }
            return;
        }
        for c in s.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !self.text.is_empty() && !self.text.ends_with(' ') {
                    self.text.push(' ');
                }
            } else {
                self.mark_style();
                self.text.push(if c == '\u{a0}' { ' ' } else { c });
            }
        }
    }

    /// P6-TUF-90: the style of the open elements, written into the text when it changed (marks only).
    fn mark_style(&mut self) {
        if !self.marks {
            return;
        }
        let cur = self.stack.last().map_or(0, |e| e.1);
        if cur != self.emitted {
            // A space between two styles goes with the plainer one, so a background or a line under the text does
            // not run past the last letter ("<code>x</code> y", "<a>x</a> y").
            let plain = |id: usize| self.styles.get(id).is_none_or(|st| st.bg.is_none() && !st.underline && !st.strike);
            if self.text.ends_with(' ') && plain(cur) && !plain(self.emitted) {
                self.text.pop();
                self.text.push(style_char(cur));
                self.text.push(' ');
            } else {
                self.text.push(style_char(cur));
            }
            self.emitted = cur;
        }
    }

    /// P6-TUF-90: `BLOCK` + the style of the innermost block, when it has a background or an alignment.
    fn block_mark(&self) -> String {
        let mut out = String::new();
        if let Some(&(_, id, _)) = self.stack.iter().rev().find(|e| e.2) {
            let st = &self.styles[id];
            if self.marks && (st.bg.is_some() || st.align != 0) {
                out.push(BLOCK);
                out.push(style_char(id));
            }
        }
        out
    }

    /// P6-TUF-90: the style an element gets: its parent's, then the tag's own (as browsers draw them), the old HTML
    /// attributes, the page's `<style>` rules in order, and its `style` attribute last (CSS 2.1 cascade, simplified:
    /// no specificity, later rules win).
    fn compute(&self, name: &str, attrs: &str) -> Style {
        let mut s = self.stack.last().map(|e| self.styles[e.1].clone()).unwrap_or_default();
        match name {
            "b" | "strong" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => s.bold = true,
            "th" => {
                s.bold = true;
                if s.bg.is_none() {
                    s.bg = Some(HEADER_BG);
                }
            }
            "i" | "em" | "cite" | "var" | "dfn" => s.italic = true,
            "u" | "ins" => s.underline = true,
            "s" | "strike" | "del" => s.strike = true,
            "code" | "kbd" | "samp" | "tt" | "pre" => s.bg = Some(CODE_BG),
            "mark" => {
                s.bg = Some(MARK_BG);
                s.color = Some(0x10_18_20);
            }
            "center" => s.align = 1,
            "a" if attr(attrs, "href").is_some() => s.color = Some(LINK_COLOR),
            _ => {}
        }
        if name == "font" {
            if let Some(c) = attr(attrs, "color").and_then(parse_color) {
                s.color = Some(c);
            }
        }
        if let Some(c) = attr(attrs, "bgcolor").and_then(parse_color) {
            s.bg = Some(c);
        }
        if matches!(name, "p" | "div" | "td" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            match attr(attrs, "align").map(|a| a.trim().to_ascii_lowercase()).as_deref() {
                Some("center") => s.align = 1,
                Some("right") => s.align = 2,
                Some("left") => s.align = 0,
                _ => {}
            }
        }
        for (sel, decls) in &self.rules {
            if sel.matches(name, attrs) {
                apply(&mut s, decls);
            }
        }
        if let Some(inline) = attr(attrs, "style") {
            apply(&mut s, &decode(inline));
        }
        s
    }

    fn style_id(&mut self, s: Style) -> usize {
        if let Some(i) = self.styles.iter().position(|x| *x == s) {
            return i;
        }
        if self.styles.len() >= MAX_STYLES {
            return 0;
        }
        self.styles.push(s);
        self.styles.len() - 1
    }

    /// P6-TUF-90: keeps the stack of open elements after a tag (marks only). An end tag closes up to its element (an
    /// end tag with nothing to close is ignored); a start tag first closes what it ends by itself (WHATWG optional end
    /// tags: a new `<li>` ends the last one, a block ends a `<p>`), then opens with its style.
    fn track(&mut self, name: &str, end: bool, attrs: &str) {
        if end {
            if let Some(i) = self.stack.iter().rposition(|e| e.0 == name) {
                self.stack.truncate(i);
            }
            return;
        }
        if VOID.contains(&name) || attrs.trim_end().ends_with('/') || matches!(name, "title" | "br") {
            return;
        }
        let closes: &[&str] = match name {
            "li" => &["p", "li"],
            "dt" | "dd" => &["p", "dt", "dd"],
            "td" | "th" => &["p", "td", "th"],
            "tr" => &["p", "td", "th", "tr"],
            "option" => &["option"],
            n if BLOCKS.contains(&n) => &["p"],
            _ => &[],
        };
        while self.stack.last().is_some_and(|e| closes.contains(&e.0.as_str())) {
            self.stack.pop();
        }
        if self.stack.len() >= 200 {
            return;
        }
        let st = self.compute(name, attrs);
        if matches!(name, "body" | "html") && st.bg.is_some() {
            self.page_bg = st.bg;
        }
        let id = self.style_id(st);
        let block = BLOCKS.contains(&name) || matches!(name, "td" | "th" | "center");
        self.stack.push((name.to_string(), id, block));
        if matches!(name, "td" | "th") {
            if let Some(o) = self.tables.last_mut().and_then(|t| t.open.as_mut()) {
                o.2 = id;
            }
        }
    }

    /// P6-TUF-90: ends the open cell of the innermost table: its lines are taken out of the page.
    fn close_cell(&mut self) {
        let Some(open) = self.tables.last().and_then(|t| t.open) else { return };
        self.flush();
        let from = open.0.min(self.lines.len());
        let mut lines: Vec<String> = self.lines.drain(from..).collect();
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        while lines.first().is_some_and(|l| l.trim().is_empty()) {
            lines.remove(0);
        }
        if let Some(t) = self.tables.last_mut() {
            t.open = None;
            if t.rows.is_empty() {
                t.rows.push(Vec::new());
            }
            if let Some(r) = t.rows.last_mut() {
                r.push(Cell { lines, th: open.1, style: open.2 });
            }
        }
        // The next cell writes its style again (its lines move when the table is laid out).
        self.emitted = usize::MAX;
    }

    /// P6-TUF-90: the end of the innermost table: laid out in columns when it can be, else one cell after another.
    fn end_table(&mut self) {
        self.close_cell();
        let Some(t) = self.tables.pop() else { return };
        let ncols = t.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let complex = t.linear
            || !(2..=8).contains(&ncols)
            || t.rows.iter().flatten().flat_map(|c| c.lines.iter()).any(|l| l.contains([IMAGE, TABLE_ROW, TABLE_RULE]));
        let grid = if complex { None } else { self.grid(&t, ncols) };
        match grid {
            Some(lines) => {
                self.tables_laid += 1;
                self.lines.extend(lines);
            }
            None => {
                for cell in t.rows.into_iter().flatten() {
                    self.lines.extend(cell.lines);
                }
            }
        }
        self.emitted = usize::MAX;
        self.blank();
    }

    /// The lines of a table in columns, or None when it does not fit even with its columns as narrow as their
    /// longest words.
    fn grid(&self, t: &Table, ncols: usize) -> Option<Vec<String>> {
        // Each cell: its paragraphs of words, and its own style.
        let mut cells: Vec<Vec<(Vec<Vec<String>>, usize)>> = Vec::new();
        let mut header: Vec<bool> = Vec::new();
        for row in t.rows.iter().filter(|r| !r.is_empty()) {
            let mut r = Vec::new();
            for c in row {
                r.push((cell_words(&c.lines), c.style));
            }
            while r.len() < ncols {
                r.push((Vec::new(), 0));
            }
            cells.push(r);
            header.push(row.iter().all(|c| c.th));
        }
        let avail = self.width.checked_sub(chars(&t.indent) + CELL_GAP * (ncols - 1))?;
        let mut natural = alloc::vec![1usize; ncols];
        let mut least = alloc::vec![1usize; ncols];
        for r in &cells {
            for (c, (paras, _)) in r.iter().enumerate() {
                for p in paras {
                    let n = p.iter().map(|w| chars(w)).sum::<usize>() + p.len().saturating_sub(1);
                    natural[c] = natural[c].max(n);
                    for w in p {
                        least[c] = least[c].max(chars(w));
                    }
                }
            }
        }
        let widths: Vec<usize> = if natural.iter().sum::<usize>() <= avail {
            natural
        } else {
            let lsum: usize = least.iter().sum();
            if lsum > avail {
                return None;
            }
            let flex: usize = natural.iter().zip(&least).map(|(n, l)| n - l).sum();
            let extra = avail - lsum;
            natural.iter().zip(&least).map(|(n, l)| l + if flex == 0 { 0 } else { extra * (n - l) / flex }).collect()
        };
        let total = widths.iter().sum::<usize>() + CELL_GAP * (ncols - 1);
        let mut rule = t.indent.clone();
        rule.push(TABLE_RULE);
        rule.push_str(&total.to_string());
        let mut out = alloc::vec![rule.clone()];
        for (ri, r) in cells.iter().enumerate() {
            let laid: Vec<Vec<(String, usize)>> = r.iter().enumerate().map(|(c, (paras, st))| wrap_cell(paras, widths[c], *st)).collect();
            let h = laid.iter().map(|l| l.len()).max().unwrap_or(0).max(1);
            for j in 0..h {
                let mut line = t.indent.clone();
                line.push(TABLE_ROW);
                for c in 0..ncols {
                    if c > 0 {
                        line.push(CELL);
                    }
                    let (txt, st) = laid[c].get(j).cloned().unwrap_or_else(|| (String::new(), r[c].1));
                    line.push(style_char(st));
                    line.push_str(&txt);
                    for _ in chars(&txt)..widths[c] {
                        line.push(' ');
                    }
                }
                out.push(line);
            }
            if header[ri] && ri + 1 < cells.len() {
                out.push(rule.clone());
            }
        }
        out.push(rule);
        Some(out)
    }

    fn start_block(&mut self, paragraph: bool) {
        self.flush();
        if paragraph && self.lists.is_empty() {
            self.blank();
        }
    }

    /// Whether the page hides this element: the `hidden` attribute, an inline style, or a `<style>` rule.
    fn css_hidden(&self, name: &str, attrs: &str) -> bool {
        if matches!(name, "html" | "body") {
            return false;
        }
        attr(attrs, "hidden").is_some()
            || attr(attrs, "style").is_some_and(hides)
            || self.css.iter().any(|sel| sel.matches(name, attrs))
    }

    fn tag(&mut self, name: &str, end: bool, attrs: &str) {
        if name == "body" && !end {
            // Pages that never close <head> (allowed by HTML) still show their body.
            self.hidden = 0;
        }
        if HIDDEN.contains(&name) {
            if end {
                self.hidden = self.hidden.saturating_sub(1);
            } else {
                self.hidden += 1;
            }
            return;
        }
        if name == "title" {
            // The title lives in <head>, which is hidden: it is read on its own.
            self.in_title = !end && self.title.is_empty();
            return;
        }
        if self.hidden > 0 {
            return;
        }
        if let Some((h, same, inner)) = self.off.as_mut() {
            let optional_end = OPTIONAL_END.contains(&h.as_str());
            let void = VOID.contains(&name) || attrs.trim_end().ends_with('/');
            let mut own_end = false;
            if !end && h == name {
                if optional_end && *same == 0 {
                    // `<li hidden>a<li>b`: the next one closes the hidden one (its end tag may be left out).
                    self.off = None;
                } else {
                    *same += 1;
                }
            } else if !end && optional_end && h == "p" && *inner == 0 && BLOCKS.contains(&name) {
                // A new block closes a paragraph.
                self.off = None;
            } else if !end && !void {
                *inner += 1;
            } else if end && h == name {
                if *same > 0 {
                    *same -= 1;
                } else {
                    self.off = None;
                    own_end = true;
                }
            } else if end && *inner > 0 {
                *inner -= 1;
            } else if end && optional_end {
                // The end of its parent (`</ul>` after a hidden `<li>`) ends it too; that tag is handled normally.
                self.off = None;
            }
            // Its own end tag is done here (a form or select still needs theirs, for the fields).
            if own_end && !matches!(name, "form" | "select") {
                return;
            }
            // Hidden by CSS: nothing shows, but the form fields still count (they are sent).
            if self.off.is_some() && !matches!(name, "form" | "input" | "select" | "option") {
                return;
            }
        }
        if self.off.is_none() && !end && self.css_hidden(name, attrs) {
            if VOID.contains(&name) || attrs.trim_end().ends_with('/') {
                if name == "input" {
                    self.off = Some((String::new(), 0, 0));
                    self.form_tag(name, attrs, None);
                    self.off = None;
                }
                return;
            }
            self.off = Some((name.to_string(), 0, 0));
            if !matches!(name, "form" | "select") {
                return;
            }
        }
        match (name, end) {
            ("br", _) => {
                if self.pre > 0 {
                    self.text.push('\n');
                } else {
                    self.flush();
                }
            }
            ("a", false) => {
                let href = attr(attrs, "href").map(|h| decode(h.trim()));
                self.open_link = href.filter(|h| {
                    let l = h.to_ascii_lowercase();
                    !h.is_empty() && !h.starts_with('#') && !l.starts_with("javascript:") && !l.starts_with("mailto:")
                });
                if self.marks && self.open_link.is_some() {
                    let mut m = [0u8; 4];
                    self.push_text(LINK_START.encode_utf8(&mut m));
                }
            }
            ("a", true) => {
                if let Some(h) = self.open_link.take() {
                    self.links.push(h);
                    let n = self.links.len();
                    let mut s = String::from("[");
                    s.push_str(&n.to_string());
                    s.push(']');
                    if self.marks {
                        if self.text.ends_with(' ') {
                            self.text.pop();
                        }
                        // P6-TUF-90: the number stays with the link's last word (it never wraps away from it).
                        self.text.push(LINK_END);
                    } else if !self.text.ends_with(' ') && self.pre == 0 && !self.text.is_empty() {
                        self.text.push(' ');
                    }
                    self.text.push_str(&s);
                }
            }
            ("img", _) => {
                let shown = self.hidden == 0 && self.off.is_none();
                if let Some(src) = attr(attrs, "src").map(|v| decode(v.trim())).filter(|v| !v.is_empty() && !v.starts_with("data:")) {
                    self.images.push(src);
                    if self.marks && shown {
                        // A line of its own: the window draws the picture there.
                        self.flush();
                        let mut line = self.indent();
                        line.push(IMAGE);
                        line.push_str(&self.images.len().to_string());
                        line.push(IMAGE);
                        line.push_str(attr(attrs, "alt").map(decode).unwrap_or_default().trim());
                        self.lines.push(line);
                        return;
                    }
                }
                if let Some(alt) = attr(attrs, "alt").map(decode).filter(|a| !a.trim().is_empty()) {
                    self.push_text(" [imagine: ");
                    self.push_text(alt.trim());
                    self.push_text("] ");
                }
            }
            ("ul" | "ol", false) => {
                self.start_block(true);
                self.lists.push((name == "ol", 0));
            }
            ("ul" | "ol", true) => {
                self.flush();
                self.lists.pop();
                if self.lists.is_empty() {
                    self.blank();
                }
            }
            ("li", false) => {
                self.flush();
                let bullet = match self.lists.last_mut() {
                    Some((true, n)) => {
                        *n += 1;
                        let mut b = n.to_string();
                        b.push_str(". ");
                        b
                    }
                    _ => "* ".to_string(),
                };
                self.bullet = bullet;
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                self.start_block(true);
                self.heading = name.as_bytes()[1] - b'0';
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                self.flush();
                self.heading = 0;
            }
            ("blockquote", false) => {
                self.start_block(true);
                self.quote += 1;
            }
            ("blockquote", true) => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
                self.blank();
            }
            ("pre", false) => {
                self.start_block(true);
                self.pre += 1;
            }
            ("pre", true) => {
                self.flush();
                self.pre = self.pre.saturating_sub(1);
                self.blank();
            }
            ("hr", _) => {
                self.flush();
                let mut l = self.indent();
                for _ in 0..self.width.min(40) {
                    l.push('-');
                }
                self.lines.push(l);
            }
            ("table", false) if self.marks => {
                self.start_block(true);
                // A table inside a table: the outer ones go one cell after another.
                for t in self.tables.iter_mut() {
                    t.linear = true;
                }
                let indent = self.indent();
                self.tables.push(Table { rows: Vec::new(), open: None, linear: false, indent });
            }
            ("table", true) if self.marks && !self.tables.is_empty() => self.end_table(),
            ("tr", _) if self.marks && !self.tables.is_empty() => {
                self.close_cell();
                self.flush();
                if !end {
                    if let Some(t) = self.tables.last_mut() {
                        t.rows.push(Vec::new());
                    }
                }
            }
            ("td" | "th", false) if self.marks && !self.tables.is_empty() => {
                self.close_cell();
                self.flush();
                let at = self.lines.len();
                if let Some(t) = self.tables.last_mut() {
                    if t.rows.is_empty() {
                        t.rows.push(Vec::new());
                    }
                    t.open = Some((at, name == "th", 0));
                }
                self.emitted = usize::MAX;
            }
            ("td" | "th", true) if self.marks && !self.tables.is_empty() => self.close_cell(),
            ("tr", _) => {
                self.flush();
                self.cells = 0;
            }
            ("td" | "th", false) => {
                if self.cells > 0 {
                    self.text.push_str(" | ");
                }
                self.cells += 1;
            }
            ("form", false) => {
                self.start_block(true);
                let action = attr(attrs, "action").map(|a| decode(a.trim())).unwrap_or_default();
                let method = attr(attrs, "method").map(|m| m.trim().to_ascii_lowercase()).filter(|m| m == "post").unwrap_or_else(|| String::from("get"));
                self.forms.push(Form { action, method, fields: Vec::new() });
                self.form = Some(self.forms.len() - 1);
                let mut s = String::from("[formular F");
                s.push_str(&self.forms.len().to_string());
                s.push(']');
                self.push_text(&s);
                self.flush();
            }
            ("form", true) => {
                self.start_block(true);
                self.form = None;
                self.select = None;
            }
            ("input" | "select" | "option", false) => self.form_tag(name, attrs, None),
            ("select", true) => {
                self.select = None;
                self.in_select = false;
            }
            ("p" | "div" | "table" | "dl" | "figure" | "section" | "article" | "address", _) => {
                self.start_block(true);
            }
            ("dd", false) => {
                self.flush();
                self.bullet = "    ".to_string();
            }
            _ if BLOCKS.contains(&name) => self.flush(),
            _ => {}
        }
        if self.marks {
            self.track(name, end, attrs);
        }
    }
}

/// Whether a boolean attribute (`checked`, `selected`) is present.
fn has_attr(attrs: &str, name: &str) -> bool {
    let low = attrs.to_ascii_lowercase();
    low.split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '"' || c == '\'')
        .any(|w| w == name || w.strip_prefix(name).is_some_and(|r| r.starts_with('=')))
}

/// `application/x-www-form-urlencoded` (WHATWG URL standard): letters, digits and `*-._` stay, space is `+`.
pub fn form_encode(fields: &[(String, String)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        for (j, part) in [k, v].iter().enumerate() {
            if j == 1 {
                out.push('=');
            }
            for b in part.bytes() {
                match b {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
                    b' ' => out.push('+'),
                    _ => {
                        const H: &[u8; 16] = b"0123456789ABCDEF";
                        out.push('%');
                        out.push(H[(b >> 4) as usize] as char);
                        out.push(H[(b & 15) as usize] as char);
                    }
                }
            }
        }
    }
    out
}

/// The room `s` takes on a line (the marks of `render_marked` take none).
fn chars(s: &str) -> usize {
    s.chars().filter(|c| !('\u{E000}'..='\u{E0FF}').contains(c)).count()
}

/// The value of attribute `name` in the inside of a tag (`href="x" class=y`), quoted or not.
fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let b = attrs.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'>' {
            i += 1;
        }
        let key = &attrs[start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = "";
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = &attrs[vs..i];
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = &attrs[vs..i];
            }
        }
        if key.eq_ignore_ascii_case(name) {
            return Some(value);
        }
        if i == start {
            i += 1;
        }
    }
    None
}

/// The named character references most pages use (WHATWG list, a small part of it), Romanian letters included.
const ENTITIES: [(&str, char); 40] = [
    ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", '\u{a0}'), ("copy", '©'),
    ("reg", '®'), ("trade", '™'), ("hellip", '…'), ("mdash", '—'), ("ndash", '–'), ("laquo", '«'), ("raquo", '»'),
    ("lsquo", '‘'), ("rsquo", '’'), ("ldquo", '“'), ("rdquo", '”'), ("bdquo", '„'), ("bull", '•'), ("middot", '·'),
    ("euro", '€'), ("deg", '°'), ("times", '×'), ("larr", '←'), ("rarr", '→'), ("para", '¶'), ("sect", '§'),
    ("Acirc", 'Â'), ("acirc", 'â'), ("Icirc", 'Î'), ("icirc", 'î'), ("Abreve", 'Ă'), ("abreve", 'ă'),
    ("Scedil", 'Ş'), ("scedil", 'ş'), ("Tcedil", 'Ţ'), ("tcedil", 'ţ'), ("shy", '\u{ad}'), ("ensp", ' '),
];

/// Replaces character references (`&amp;`, `&#259;`, `&#x219;`); unknown ones stay as written.
pub fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(|c: char| c == ';' || c == '&' || c.is_whitespace() || c == '<').map(|e| e + 1);
        let semi = end.filter(|&e| rest.as_bytes()[e] == b';');
        let Some(e) = semi.filter(|&e| e <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..e];
        let c = if let Some(num) = name.strip_prefix('#') {
            let v = match num.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => num.parse::<u32>().ok(),
            };
            v.map(|v| char::from_u32(v).filter(|&c| c != '\0').unwrap_or('\u{fffd}'))
        } else {
            ENTITIES.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
        };
        match c {
            Some('\u{ad}') => {}
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=e]),
        }
        rest = &rest[e + 1..];
    }
    out.push_str(rest);
    out
}

/// Turns an HTML page into text lines at most `width` characters wide (longer words stay whole).
pub fn render(html: &str, width: usize) -> Doc {
    render_with(html, width, false)
}

/// P6-TUF-51: as `render`, with the marks for the window browser (`LINK_START`...).
#[allow(dead_code)] // used by /bin/navigator, not by /bin/web
pub fn render_marked(html: &str, width: usize) -> Doc {
    render_with(html, width, true)
}

fn render_with(html: &str, width: usize, marks: bool) -> Doc {
    let mut b = Builder {
        width: width.max(20),
        marks,
        lines: Vec::new(),
        text: String::new(),
        links: Vec::new(),
        open_link: None,
        lists: Vec::new(),
        bullet: String::new(),
        heading: 0,
        quote: 0,
        pre: 0,
        hidden: 0,
        cells: 0,
        title: String::new(),
        in_title: false,
        forms: Vec::new(),
        form: None,
        select: None,
        in_select: false,
        images: Vec::new(),
        css: hidden_selectors(html),
        off: None,
        stack: Vec::new(),
        styles: alloc::vec![Style::default()],
        rules: if marks { style_rules(html) } else { Vec::new() },
        emitted: 0,
        tables: Vec::new(),
        page_bg: None,
        tables_laid: 0,
    };
    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            b.push_text(&decode(rest));
            break;
        };
        if lt > 0 {
            b.push_text(&decode(&rest[..lt]));
        }
        rest = &rest[lt..];
        if let Some(c) = rest.strip_prefix("<!--") {
            rest = c.find("-->").map_or("", |e| &c[e + 3..]);
            continue;
        }
        let next = rest.as_bytes().get(1).copied().unwrap_or(0);
        if next == b'!' || next == b'?' {
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        let end = next == b'/';
        let start = if end { 2 } else { 1 };
        if !rest.as_bytes().get(start).is_some_and(|c| c.is_ascii_alphabetic()) {
            // A lone "<" (as in "a < b"): text.
            b.push_text("<");
            rest = &rest[1..];
            continue;
        }
        let close = tag_end(rest).unwrap_or(rest.len());
        let inner = &rest[start..close.min(rest.len())];
        let name_len = inner.find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>').unwrap_or(inner.len());
        let name = inner[..name_len].to_ascii_lowercase();
        let attrs = &inner[name_len..];
        rest = if close < rest.len() { &rest[close + 1..] } else { "" };
        // Raw text elements: their content is not markup, jump to their end tag.
        if !end && (name == "script" || name == "style") {
            let pat = if name == "script" { "</script" } else { "</style" };
            let pos = find_ci(rest, pat);
            rest = pos.map_or("", |p| &rest[p..]);
            continue;
        }
        if !end && name == "button" {
            // The button's text is its label (tags inside it dropped).
            let pos = find_ci(rest, "</button").unwrap_or(rest.len());
            let mut inner = String::new();
            let mut in_tag = false;
            for c in rest[..pos].chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    _ if !in_tag => inner.push(c),
                    _ => {}
                }
            }
            b.form_tag("button", attrs, Some(&inner));
            rest = &rest[pos..];
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        if !end && name == "textarea" {
            let pos = find_ci(rest, "</textarea").unwrap_or(rest.len());
            b.form_tag("textarea", attrs, Some(&rest[..pos]));
            rest = &rest[pos..];
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        if !end && name == "title" {
            let pos = find_ci(rest, "</title").unwrap_or(rest.len());
            b.tag("title", false, "");
            b.push_text(&decode(&rest[..pos]));
            b.tag("title", true, "");
            rest = &rest[pos..];
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        b.tag(&name, end, attrs);
    }
    while !b.tables.is_empty() {
        b.end_table();
    }
    b.flush();
    while b.lines.last().is_some_and(|l| l.is_empty()) {
        b.lines.pop();
    }
    while b.lines.first().is_some_and(|l| l.is_empty()) {
        b.lines.remove(0);
    }
    let styles = if marks { b.styles } else { Vec::new() };
    Doc { title: b.title.trim().to_string(), lines: b.lines, links: b.links, forms: b.forms, images: b.images, styles, page_bg: b.page_bg, tables: b.tables_laid }
}

/// The position of the `>` that ends the tag starting at `s[0]`, skipping `>` inside quoted attribute values.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = 0u8;
    for (i, &c) in s.as_bytes().iter().enumerate().skip(1) {
        match (quote, c) {
            (0, b'"' | b'\'') => quote = c,
            (0, b'>') => return Some(i),
            (q, c) if q == c => quote = 0,
            _ => {}
        }
    }
    None
}

/// Case-insensitive search for an ASCII pattern.
fn find_ci(s: &str, pat: &str) -> Option<usize> {
    let (h, p) = (s.as_bytes(), pat.as_bytes());
    (0..h.len().saturating_sub(p.len() - 1)).find(|&i| h[i..i + p.len()].eq_ignore_ascii_case(p))
}

/// The address `href` points to, seen from the page at `base` ("http(s)://host[:port]/path"): absolute addresses
/// stay, "//host/x" takes the scheme, "/x" the host, "?q" the path, the rest is relative to the page's folder
/// ("./" and "../" removed). The "#part" is dropped. None for schemes other than http and https.
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.split('#').next().unwrap_or("").trim();
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(href.to_string());
    }
    if let Some(colon) = href.find(':')
        && href[..colon].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'-' || c == b'.')
        && !href[..colon].contains('/')
        && colon > 0
    {
        return None; // mailto:, ftp:, data: ...
    }
    let scheme_end = base.find("://")? + 3;
    let path_start = base[scheme_end..].find('/').map_or(base.len(), |p| p + scheme_end);
    let origin = &base[..path_start];
    let base_path = base[path_start..].split('#').next().unwrap_or("");
    let base_path = if base_path.is_empty() { "/" } else { base_path };
    if let Some(rest) = href.strip_prefix("//") {
        let mut s = base[..scheme_end].to_string();
        s.push_str(rest);
        return Some(s);
    }
    let without_query = base_path.split('?').next().unwrap_or("/");
    let joined = if href.is_empty() {
        base_path.to_string()
    } else if href.starts_with('?') {
        let mut s = without_query.to_string();
        s.push_str(href);
        s
    } else if href.starts_with('/') {
        href.to_string()
    } else {
        let dir = &without_query[..without_query.rfind('/').map_or(0, |i| i + 1)];
        let mut s = if dir.is_empty() { "/".to_string() } else { dir.to_string() };
        s.push_str(href);
        s
    };
    let (path, query) = match joined.find('?') {
        Some(q) => (&joined[..q], &joined[q..]),
        None => (joined.as_str(), ""),
    };
    let mut parts: Vec<&str> = Vec::new();
    let segs: Vec<&str> = path.split('/').skip(1).collect();
    for (i, seg) in segs.iter().enumerate() {
        let last = i + 1 == segs.len();
        match *seg {
            "." => {
                if last {
                    parts.push("");
                }
            }
            ".." => {
                parts.pop();
                if last {
                    parts.push("");
                }
            }
            s => parts.push(s),
        }
    }
    let mut out = origin.to_string();
    for p in &parts {
        out.push('/');
        out.push_str(p);
    }
    if parts.is_empty() {
        out.push('/');
    }
    out.push_str(query);
    Some(out)
}
