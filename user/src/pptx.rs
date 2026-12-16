//! PowerPoint presentations (.pptx) read for viewing (P6-TUF-96, row 7 of the TUF lab queue, plan step 5.3 "vedere").
//! A .pptx is a ZIP (`arhiva.rs`) of XML parts (ECMA-376 Office Open XML, parts 1 and 2: PresentationML for the slides,
//! DrawingML for shapes, text, colours and tables, OPC for the relationships between the parts). This module reads:
//! - the slide size and order (`ppt/presentation.xml` + its relationships);
//! - each slide with its layout and master: backgrounds, the master's and layout's own shapes (not their placeholder
//!   prompts), placeholders that take their place and text style from the layout / master;
//! - shapes (rectangle, rounded rectangle, ellipse, triangle, line; other preset shapes are drawn as rectangles),
//!   solid and gradient fills (the gradient as its first colour), outlines, groups (with their child coordinates),
//!   pictures (PNG / JPEG / BMP), tables (with the "first row" / "banded rows" look of the default table style),
//!   charts shown as a labelled box;
//! - text: paragraphs with level, alignment and bullet, runs with size, bold, italic, underline, strike and colour,
//!   line breaks, fields, the "shrink text" scale of the body, the anchor (top / middle / bottom) and insets;
//! - colours: RGB, theme colours through the master's colour map, system colours, and the modifiers lumMod / lumOff /
//!   tint / shade.
//! Not read (drawn without them): rotation, 3-D, shadows, effects, animations, transitions, embedded fonts, media
//! other than pictures, SmartArt drawings. `render` draws a slide into 0x00RRGGBB pixels with the built-in font
//! (`crate::font`, scaled to any size).
//! Written from the public ECMA-376 specification (5th edition); no code from LibreOffice, Apache POI, python-pptx or
//! other programs. Included with `#[path]` together with `arhiva.rs`, `png.rs`, `jpeg.rs`, `bmp.rs`, `poze.rs` and
//! the font (`mod font`).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

// ---------------------------------------------------------------------------------------------------------------
// A small XML reader: elements (local names), attributes (full names), text. No DTDs; entities: the five predefined
// ones and character references. Built without recursion (an explicit stack), so deep files do not use the stack.
// ---------------------------------------------------------------------------------------------------------------

pub struct Node {
    /// The local name (`sp` for `p:sp`).
    pub name: String,
    /// Attributes with their full names (`r:embed`).
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Node>,
    /// The text directly inside (concatenated).
    pub text: String,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    /// An attribute with any prefix (`r:id`, `rel:id`) and the given local name; never the plain `id`.
    pub fn attr_ns(&self, local: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.split_once(':').is_some_and(|(_, l)| l == local)).map(|(_, v)| v.as_str())
    }
    pub fn num(&self, name: &str) -> Option<i64> {
        self.attr(name).and_then(|v| v.trim().parse().ok())
    }
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name).map(|v| v == "1" || v == "true" || v == "on")
    }
    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    pub fn kids_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.kids.iter().filter(move |k| k.name == name)
    }
    /// The first element at the end of a path of child names.
    pub fn path(&self, names: &[&str]) -> Option<&Node> {
        let mut n = self;
        for name in names {
            n = n.kid(name)?;
        }
        Some(n)
    }
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

fn unescape(s: &str, out: &mut String) {
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|&e| e <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let c = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

/// Parses a whole XML document into its root element.
pub fn parse_xml(data: &[u8]) -> Result<Node, String> {
    let text = core::str::from_utf8(data).map_err(|_| String::from("XML: nu e UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let b = text.as_bytes();
    let mut stack: Vec<Node> = vec![Node { name: String::new(), attrs: Vec::new(), kids: Vec::new(), text: String::new() }];
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            let end = text[i..].find('<').map_or(b.len(), |e| i + e);
            if let Some(top) = stack.last_mut() {
                unescape(&text[i..end], &mut top.text);
            }
            i = end;
            continue;
        }
        let rest = &text[i..];
        if rest.starts_with("<?") {
            i += rest.find("?>").ok_or("XML: <? neinchis")? + 2;
        } else if rest.starts_with("<!--") {
            i += rest.find("-->").ok_or("XML: comentariu neinchis")? + 3;
        } else if rest.starts_with("<![CDATA[") {
            let end = rest.find("]]>").ok_or("XML: CDATA neinchis")?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&rest[9..end]);
            }
            i += end + 3;
        } else if rest.starts_with("<!") {
            i += rest.find('>').ok_or("XML: <! neinchis")? + 1;
        } else if rest.starts_with("</") {
            let end = rest.find('>').ok_or("XML: eticheta neinchisa")?;
            if stack.len() < 2 {
                return Err(String::from("XML: inchidere fara deschidere"));
            }
            let done = stack.pop().unwrap();
            stack.last_mut().unwrap().kids.push(done);
            i += end + 1;
        } else {
            // A start tag: the name, attributes (values in ' or "), maybe "/>".
            let mut j = i + 1;
            while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                j += 1;
            }
            let name = local(&text[i + 1..j]).to_string();
            let mut attrs = Vec::new();
            let mut closed = false;
            loop {
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= b.len() {
                    return Err(String::from("XML: eticheta neterminata"));
                }
                if b[j] == b'>' {
                    j += 1;
                    break;
                }
                if b[j] == b'/' {
                    closed = true;
                    j = text[j..].find('>').map(|e| j + e + 1).ok_or("XML: />")?;
                    break;
                }
                let k0 = j;
                while j < b.len() && b[j] != b'=' && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                    j += 1;
                }
                let key = text[k0..j].to_string();
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < b.len() && b[j] == b'=' {
                    j += 1;
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let q = *b.get(j).ok_or("XML: valoare lipsa")?;
                    if q != b'"' && q != b'\'' {
                        return Err(String::from("XML: valoare fara ghilimele"));
                    }
                    let end = text[j + 1..].find(q as char).ok_or("XML: valoare neinchisa")? + j + 1;
                    let mut v = String::new();
                    unescape(&text[j + 1..end], &mut v);
                    attrs.push((key, v));
                    j = end + 1;
                } else {
                    attrs.push((key, String::new()));
                }
            }
            let node = Node { name, attrs, kids: Vec::new(), text: String::new() };
            if closed {
                stack.last_mut().unwrap().kids.push(node);
            } else {
                stack.push(node);
            }
            i = j;
        }
    }
    // Tolerate unclosed elements at the end (they are closed here).
    while stack.len() > 1 {
        let done = stack.pop().unwrap();
        stack.last_mut().unwrap().kids.push(done);
    }
    let mut root = stack.pop().unwrap();
    root.kids.pop().ok_or_else(|| String::from("XML: document gol"))
}

// ---------------------------------------------------------------------------------------------------------------
// The package: parts by name, relationships.
// ---------------------------------------------------------------------------------------------------------------

struct Package {
    parts: BTreeMap<String, Vec<u8>>,
}

/// The folder of a part ("ppt/slides" for "ppt/slides/slide1.xml").
fn dir_of(part: &str) -> &str {
    part.rsplit_once('/').map_or("", |(d, _)| d)
}

/// A relationship target, relative to the part's folder, made a part name ("../media/a.png" → "ppt/media/a.png").
fn resolve(base_dir: &str, target: &str) -> String {
    let mut segs: Vec<&str> = if target.starts_with('/') { Vec::new() } else { base_dir.split('/').filter(|s| !s.is_empty()).collect() };
    for s in target.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    segs.join("/")
}

impl Package {
    fn xml(&self, part: &str) -> Option<Node> {
        self.parts.get(part).and_then(|d| parse_xml(d).ok())
    }
    /// The relationships of a part: id → (type ending, target part).
    fn rels(&self, part: &str) -> BTreeMap<String, (String, String)> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let rels_name = if dir.is_empty() { format!("_rels/{}.rels", file) } else { format!("{}/_rels/{}.rels", dir, file) };
        let mut out = BTreeMap::new();
        if let Some(root) = self.xml(&rels_name) {
            for r in root.kids_named("Relationship") {
                if r.attr("TargetMode") == Some("External") {
                    continue;
                }
                let (Some(id), Some(target)) = (r.attr("Id"), r.attr("Target")) else { continue };
                let kind = r.attr("Type").unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
                out.insert(id.to_string(), (kind, resolve(dir, target)));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Colours.
// ---------------------------------------------------------------------------------------------------------------

/// The theme colours (dk1, lt1, dk2, lt2, accent1..6, hlink, folHlink) and the master's map (bg1 → lt1 ...).
#[derive(Clone)]
pub struct Theme {
    colors: Vec<(String, u32)>,
    map: Vec<(String, String)>,
    /// The fonts of the theme (major = titles, minor = the rest), only reported.
    pub fonts: (String, String),
}

impl Theme {
    fn default_theme() -> Theme {
        let c = [
            ("dk1", 0x000000),
            ("lt1", 0xFFFFFF),
            ("dk2", 0x44546A),
            ("lt2", 0xE7E6E6),
            ("accent1", 0x4472C4),
            ("accent2", 0xED7D31),
            ("accent3", 0xA5A5A5),
            ("accent4", 0xFFC000),
            ("accent5", 0x5B9BD5),
            ("accent6", 0x70AD47),
            ("hlink", 0x0563C1),
            ("folHlink", 0x954F72),
        ];
        Theme { colors: c.iter().map(|(n, v)| (n.to_string(), *v)).collect(), map: default_map(), fonts: (String::new(), String::new()) }
    }

    fn scheme(&self, name: &str) -> u32 {
        let name = self.map.iter().find(|(k, _)| k == name).map_or(name, |(_, v)| v.as_str());
        self.colors.iter().find(|(k, _)| k == name).map_or(0, |(_, v)| *v)
    }
}

fn default_map() -> Vec<(String, String)> {
    [("bg1", "lt1"), ("tx1", "dk1"), ("bg2", "lt2"), ("tx2", "dk2")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn read_theme(root: &Node) -> Theme {
    let mut t = Theme::default_theme();
    if let Some(scheme) = root.path(&["themeElements", "clrScheme"]) {
        for k in &scheme.kids {
            let v = k.kid("srgbClr").and_then(|c| c.attr("val")).or_else(|| k.kid("sysClr").and_then(|c| c.attr("lastClr")));
            if let Some(v) = v.and_then(|v| u32::from_str_radix(v, 16).ok()) {
                match t.colors.iter_mut().find(|(n, _)| *n == k.name) {
                    Some(slot) => slot.1 = v,
                    None => t.colors.push((k.name.clone(), v)),
                }
            }
        }
    }
    if let Some(fs) = root.path(&["themeElements", "fontScheme"]) {
        let face = |n: &str| fs.path(&[n, "latin"]).and_then(|l| l.attr("typeface")).unwrap_or("").to_string();
        t.fonts = (face("majorFont"), face("minorFont"));
    }
    t
}

fn rgb(c: u32) -> (f32, f32, f32) {
    (((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0)
}

fn pack(r: f32, g: f32, b: f32) -> u32 {
    let q = |v: f32| ((v.clamp(0.0, 1.0) * 255.0) + 0.5) as u32;
    (q(r) << 16) | (q(g) << 8) | q(b)
}

fn to_hsl(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = rgb(c);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
    if s == 0.0 {
        return pack(l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    pack(f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

/// A colour element (`srgbClr`, `schemeClr`, `sysClr`, `prstClr`, `scrgbClr`, `hslClr`) with its modifiers.
/// `ph` is the colour of `phClr` (the placeholder colour of style references).
fn color_of(n: &Node, theme: &Theme, ph: Option<u32>) -> Option<u32> {
    let mut c = match n.name.as_str() {
        "srgbClr" => u32::from_str_radix(n.attr("val")?, 16).ok()?,
        "schemeClr" => match n.attr("val")? {
            "phClr" => ph.unwrap_or(0),
            v => theme.scheme(v),
        },
        "sysClr" => u32::from_str_radix(n.attr("lastClr").unwrap_or("000000"), 16).ok()?,
        "scrgbClr" => {
            let p = |k: &str| n.num(k).unwrap_or(0) as f32 / 100_000.0;
            pack(p("r"), p("g"), p("b"))
        }
        "hslClr" => from_hsl(n.num("hue").unwrap_or(0) as f32 / 21_600_000.0, n.num("sat").unwrap_or(0) as f32 / 100_000.0, n.num("lum").unwrap_or(0) as f32 / 100_000.0),
        "prstClr" => match n.attr("val")? {
            "black" => 0x000000,
            "white" => 0xFFFFFF,
            "red" => 0xFF0000,
            "green" => 0x008000,
            "blue" => 0x0000FF,
            "yellow" => 0xFFFF00,
            "gray" | "grey" => 0x808080,
            "orange" => 0xFFA500,
            _ => 0x808080,
        },
        _ => return None,
    };
    for m in &n.kids {
        let v = m.num("val").unwrap_or(100_000) as f32 / 100_000.0;
        match m.name.as_str() {
            "lumMod" | "lumOff" => {
                let (h, s, mut l) = to_hsl(c);
                if m.name == "lumMod" {
                    l *= v;
                } else {
                    l += v;
                }
                c = from_hsl(h, s, l.clamp(0.0, 1.0));
            }
            "tint" => {
                let (r, g, b) = rgb(c);
                c = pack(1.0 - (1.0 - r) * v, 1.0 - (1.0 - g) * v, 1.0 - (1.0 - b) * v);
            }
            "shade" => {
                let (r, g, b) = rgb(c);
                c = pack(r * v, g * v, b * v);
            }
            _ => {}
        }
    }
    Some(c)
}

/// The colour inside a fill-like element (`solidFill`, `fgClr`, a style reference...): its first colour child.
fn first_color(n: &Node, theme: &Theme, ph: Option<u32>) -> Option<u32> {
    n.kids.iter().find_map(|k| color_of(k, theme, ph))
}

// ---------------------------------------------------------------------------------------------------------------
// The model: what a slide holds, already placed (EMU, 914 400 a inch, 12 700 a point).
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Geom {
    Rect,
    RoundRect,
    Ellipse,
    Triangle,
    Line,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug)]
pub enum Fill {
    Solid(u32),
    /// A picture (its part name), stretched.
    Picture(String),
}

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    /// Hundredths of a point.
    pub size: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: u32,
}

#[derive(Clone, Debug)]
pub struct Para {
    pub runs: Vec<Run>,
    pub align: Align,
    pub level: u8,
    /// The bullet text ("•", "1.") or none.
    pub bullet: Option<String>,
    /// Left margin (EMU) of the text, the bullet hangs before it.
    pub margin: i64,
    /// The height of an empty paragraph (hundredths of a point).
    pub empty_size: u32,
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub paras: Vec<Para>,
    pub fill: Option<u32>,
    /// Columns / rows it covers (1 = itself); 0 = covered by another cell.
    pub span: (usize, usize),
}

#[derive(Clone, Debug)]
pub struct Table {
    pub cols: Vec<i64>,
    pub rows: Vec<(i64, Vec<Cell>)>,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub geom: Geom,
    pub flip: (bool, bool),
    pub fill: Option<Fill>,
    /// Outline colour and width (EMU).
    pub line: Option<(u32, i64)>,
    pub paras: Vec<Para>,
    pub anchor: Anchor,
    /// Insets left, top, right, bottom (EMU).
    pub insets: [i64; 4],
    pub table: Option<Table>,
    /// A chart, SmartArt or other object shown as a labelled box.
    pub label: Option<String>,
    /// True for title placeholders (the title of the slide).
    pub is_title: bool,
}

pub struct Slide {
    pub background: Fill,
    pub shapes: Vec<Shape>,
    pub hidden: bool,
    /// The speaker notes, as plain text.
    pub notes: String,
}

pub struct Deck {
    /// The slide size (EMU).
    pub cx: i64,
    pub cy: i64,
    pub slides: Vec<Slide>,
    /// Pictures by part name (the raw bytes).
    pub media: BTreeMap<String, Vec<u8>>,
    pub theme_fonts: (String, String),
}

impl Slide {
    /// The title: the text of the first title placeholder, else of the first shape with text.
    pub fn title(&self) -> String {
        let text = |s: &Shape| -> String {
            let mut t = String::new();
            for p in &s.paras {
                for r in &p.runs {
                    t.push_str(&r.text.replace('\n', " "));
                }
                if !t.is_empty() && !t.ends_with(' ') {
                    t.push(' ');
                }
            }
            t.trim().to_string()
        };
        self.shapes.iter().filter(|s| s.is_title).map(text).find(|t| !t.is_empty()).or_else(|| self.shapes.iter().map(text).find(|t| !t.is_empty())).unwrap_or_default()
    }

    /// All the text, a line per paragraph (tables: cells separated by " | ").
    pub fn text(&self) -> String {
        let mut out = String::new();
        let para_text = |p: &Para| -> String {
            let mut t = String::new();
            if let Some(b) = &p.bullet {
                for _ in 0..p.level {
                    t.push_str("  ");
                }
                t.push_str(b);
                t.push(' ');
            }
            for r in &p.runs {
                t.push_str(&r.text);
            }
            t
        };
        for s in &self.shapes {
            for p in &s.paras {
                let t = para_text(p);
                if !t.trim().is_empty() {
                    out.push_str(&t);
                    out.push('\n');
                }
            }
            if let Some(tb) = &s.table {
                for (_, row) in &tb.rows {
                    let cells: Vec<String> = row.iter().filter(|c| c.span.0 > 0 && c.span.1 > 0).map(|c| c.paras.iter().map(para_text).collect::<Vec<_>>().join(" ")).collect();
                    out.push_str(&cells.join(" | "));
                    out.push('\n');
                }
            }
            if let Some(l) = &s.label {
                out.push('[');
                out.push_str(l);
                out.push_str("]\n");
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Text styles: what a paragraph level inherits (own lstStyle → layout → master → master text styles → defaults).
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Style {
    size: Option<u32>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color: Option<u32>,
    align: Option<Align>,
    /// Some(None) = no bullet (buNone); Some(Some(c)) = a bullet character; "#" = automatic numbering.
    bullet: Option<Option<String>>,
    margin: Option<i64>,
}

impl Style {
    /// Fills what is missing in `self` from `under`.
    fn over(mut self, under: &Style) -> Style {
        self.size = self.size.or(under.size);
        self.bold = self.bold.or(under.bold);
        self.italic = self.italic.or(under.italic);
        self.underline = self.underline.or(under.underline);
        self.strike = self.strike.or(under.strike);
        self.color = self.color.or(under.color);
        self.align = self.align.or(under.align);
        if self.bullet.is_none() {
            self.bullet = under.bullet.clone();
        }
        self.margin = self.margin.or(under.margin);
        self
    }
}

/// Run properties (`rPr`, `defRPr`, `endParaRPr`).
fn run_style(n: &Node, theme: &Theme) -> Style {
    let mut s = Style { size: n.num("sz").map(|v| v as u32), bold: n.flag("b"), italic: n.flag("i"), ..Style::default() };
    s.underline = n.attr("u").map(|u| u != "none");
    s.strike = n.attr("strike").map(|u| u != "noStrike");
    if let Some(f) = n.kid("solidFill") {
        s.color = first_color(f, theme, None);
    } else if let Some(f) = n.kid("gradFill") {
        s.color = f.path(&["gsLst", "gs"]).and_then(|g| first_color(g, theme, None));
    }
    s
}

/// Paragraph properties (`pPr`, `lvlNpPr`), with their `defRPr`.
fn para_style(n: &Node, theme: &Theme) -> Style {
    let mut s = n.kid("defRPr").map(|d| run_style(d, theme)).unwrap_or_default();
    s.align = n.attr("algn").map(|a| match a {
        "ctr" => Align::Center,
        "r" => Align::Right,
        _ => Align::Left,
    });
    if n.kid("buNone").is_some() {
        s.bullet = Some(None);
    } else if let Some(c) = n.kid("buChar") {
        let ch = c.attr("char").unwrap_or("•");
        // Symbol-font bullets (private-use code points) are shown as a dot.
        let ch = if ch.chars().next().is_some_and(|c| ('\u{f000}'..='\u{f0ff}').contains(&c)) || ch == "§" || ch == "Ø" || ch == "q" || ch == "ü" { "•" } else { ch };
        s.bullet = Some(Some(ch.to_string()));
    } else if n.kid("buAutoNum").is_some() {
        s.bullet = Some(Some(String::from("#")));
    }
    s.margin = n.num("marL");
    s
}

/// The nine levels of a list style (`lstStyle`, `titleStyle`, `bodyStyle`, `otherStyle`, `defaultTextStyle`).
fn levels(n: Option<&Node>, theme: &Theme) -> Vec<Style> {
    let mut out = vec![Style::default(); 9];
    if let Some(n) = n {
        for (i, slot) in out.iter_mut().enumerate() {
            if let Some(l) = n.kid(&format!("lvl{}pPr", i + 1)) {
                *slot = para_style(l, theme);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Reading slides.
// ---------------------------------------------------------------------------------------------------------------

/// The placeholder of a shape: (type, idx).
fn placeholder(n: &Node) -> Option<(String, Option<i64>)> {
    let nv = n.kids.iter().find(|k| k.name.starts_with("nv"))?;
    let ph = nv.path(&["nvPr", "ph"])?;
    Some((ph.attr("type").unwrap_or("body").to_string(), ph.num("idx")))
}

fn ph_family(t: &str) -> &str {
    match t {
        "title" | "ctrTitle" => "title",
        "body" | "subTitle" | "obj" | "tbl" | "chart" | "pic" | "clipArt" | "dgm" | "media" => "body",
        t => t,
    }
}

/// One layer of a slide (master, layout or the slide) with what its shapes need.
struct Layer {
    root: Node,
    rels: BTreeMap<String, (String, String)>,
}

impl Layer {
    fn tree(&self) -> Option<&Node> {
        self.root.path(&["cSld", "spTree"])
    }
    /// The placeholder shape matching `ph`: by idx first, then by type family.
    fn find_ph(&self, ph: &(String, Option<i64>)) -> Option<&Node> {
        let tree = self.tree()?;
        let all: Vec<(&Node, (String, Option<i64>))> = tree.kids.iter().filter_map(|k| placeholder(k).map(|p| (k, p))).collect();
        if let Some(idx) = ph.1.filter(|&i| i > 0) {
            if let Some((n, _)) = all.iter().find(|(_, p)| p.1 == Some(idx)) {
                return Some(n);
            }
        }
        all.iter().find(|(_, p)| p.0 == ph.0).or_else(|| all.iter().find(|(_, p)| ph_family(&p.0) == ph_family(&ph.0))).map(|(n, _)| *n)
    }
    fn background(&self, theme: &Theme, pkg_dir: &str) -> Option<Fill> {
        let bg = self.root.path(&["cSld", "bg"])?;
        if let Some(pr) = bg.kid("bgPr") {
            if let Some(f) = pr.kid("solidFill") {
                return first_color(f, theme, None).map(Fill::Solid);
            }
            if let Some(f) = pr.kid("gradFill") {
                return f.path(&["gsLst", "gs"]).and_then(|g| first_color(g, theme, None)).map(Fill::Solid);
            }
            if let Some(b) = pr.path(&["blipFill", "blip"]) {
                return b.attr_ns("embed").and_then(|id| self.rels.get(id)).map(|(_, t)| Fill::Picture(t.clone()));
            }
            if let Some(f) = pr.kid("pattFill") {
                return f.kid("fgClr").and_then(|c| first_color(c, theme, None)).map(Fill::Solid);
            }
        }
        if let Some(r) = bg.kid("bgRef") {
            // A style reference: its colour (the theme's background fill list is not read).
            return first_color(r, theme, None).map(Fill::Solid);
        }
        let _ = pkg_dir;
        None
    }
}

struct Ctx<'a> {
    theme: &'a Theme,
    /// master, layout (inheritance sources); the current layer's relationships.
    master: Option<&'a Layer>,
    layout: Option<&'a Layer>,
    master_styles: (Vec<Style>, Vec<Style>, Vec<Style>),
    default_style: &'a [Style],
}

/// A transform from a group's child coordinates to the slide.
#[derive(Clone, Copy)]
struct Xf {
    ox: i64,
    oy: i64,
    cx: i64,
    cy: i64,
    // scale = num / den
    nx: i64,
    dx: i64,
    ny: i64,
    dy: i64,
}

impl Xf {
    fn id() -> Xf {
        Xf { ox: 0, oy: 0, cx: 0, cy: 0, nx: 1, dx: 1, ny: 1, dy: 1 }
    }
    fn apply(&self, x: i64, y: i64, w: i64, h: i64) -> (i64, i64, i64, i64) {
        (self.ox + (x - self.cx) * self.nx / self.dx, self.oy + (y - self.cy) * self.ny / self.dy, w * self.nx / self.dx, h * self.ny / self.dy)
    }
}

fn xfrm_of(x: &Node) -> Option<(i64, i64, i64, i64)> {
    let off = x.kid("off")?;
    let ext = x.kid("ext")?;
    Some((off.num("x").unwrap_or(0), off.num("y").unwrap_or(0), ext.num("cx").unwrap_or(0), ext.num("cy").unwrap_or(0)))
}

/// The `xfrm` of a shape node (`spPr/xfrm`, or `xfrm` directly for graphic frames).
fn shape_xfrm(n: &Node) -> Option<&Node> {
    n.path(&["spPr", "xfrm"]).or_else(|| n.kid("xfrm"))
}

impl Ctx<'_> {
    /// The style of paragraph level `lvl` in a shape, before its own runs: own lstStyle → layout ph → master ph →
    /// master text styles → defaults. `font_ref` is the shape style's font colour.
    fn base_style(&self, own: Option<&Node>, ph: Option<&(String, Option<i64>)>, lvl: usize, font_ref: Option<u32>) -> Style {
        let mut s = levels(own.and_then(|b| b.kid("lstStyle")), self.theme)[lvl].clone();
        s.color = s.color.or(font_ref);
        if let Some(ph) = ph {
            for layer in [self.layout, self.master].into_iter().flatten() {
                if let Some(n) = layer.find_ph(ph) {
                    let l = levels(n.path(&["txBody", "lstStyle"]), self.theme);
                    s = s.over(&l[lvl]);
                }
            }
            let fam = ph_family(&ph.0);
            let ms = if fam == "title" {
                &self.master_styles.0
            } else if fam == "body" {
                &self.master_styles.1
            } else {
                &self.master_styles.2
            };
            s = s.over(&ms[lvl]);
        } else {
            s = s.over(&self.master_styles.2[lvl]);
        }
        let s = s.over(&self.default_style[lvl]);
        s.over(&Style {
            size: Some(1800),
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strike: Some(false),
            color: Some(self.theme.scheme("tx1")),
            align: Some(Align::Left),
            bullet: Some(None),
            margin: Some(0),
        })
    }

    fn paras(&self, body: &Node, ph: Option<&(String, Option<i64>)>, font_ref: Option<u32>, scale: u32) -> Vec<Para> {
        let mut out = Vec::new();
        let mut numbers = [0u32; 9];
        for p in body.kids_named("p") {
            let ppr = p.kid("pPr");
            let lvl = ppr.and_then(|n| n.num("lvl")).unwrap_or(0).clamp(0, 8) as usize;
            let base = self.base_style(Some(body), ph, lvl, font_ref);
            let pst = ppr.map(|n| para_style(n, self.theme)).unwrap_or_default().over(&base);
            let fix = |sz: u32| (sz * scale / 100_000).max(100);
            let mut runs = Vec::new();
            for r in &p.kids {
                let text = match r.name.as_str() {
                    "r" | "fld" => r.kid("t").map(|t| t.text.clone()).unwrap_or_default(),
                    "br" => String::from("\n"),
                    _ => continue,
                };
                let rs = r.kid("rPr").map(|n| run_style(n, self.theme)).unwrap_or_default().over(&pst);
                runs.push(Run {
                    text,
                    size: fix(rs.size.unwrap_or(1800)),
                    bold: rs.bold.unwrap_or(false),
                    italic: rs.italic.unwrap_or(false),
                    underline: rs.underline.unwrap_or(false),
                    strike: rs.strike.unwrap_or(false),
                    color: rs.color.unwrap_or(0),
                });
            }
            let has_text = runs.iter().any(|r| !r.text.trim().is_empty());
            let end = p.kid("endParaRPr").map(|n| run_style(n, self.theme)).unwrap_or_default().over(&pst);
            let bullet = match pst.bullet.clone().flatten() {
                Some(b) if has_text => {
                    if b == "#" {
                        numbers[lvl] += 1;
                        Some(format!("{}.", numbers[lvl]))
                    } else {
                        Some(b)
                    }
                }
                _ => None,
            };
            // Numbering restarts after a paragraph that is not numbered, and below a higher level.
            if !bullet.as_deref().is_some_and(|b| b.ends_with('.')) && has_text {
                numbers[lvl] = 0;
            }
            for l in lvl + 1..9 {
                numbers[l] = 0;
            }
            out.push(Para { runs, align: pst.align.unwrap_or(Align::Left), level: lvl as u8, bullet, margin: pst.margin.unwrap_or(0), empty_size: fix(end.size.unwrap_or(1800)) });
        }
        out
    }

    /// The shapes of a tree, placed with `xf`, appended to `out`. `with_ph` = false skips placeholders (master and
    /// layout prompts); `owner` is the layer whose relationships the pictures use.
    fn shapes(&self, tree: &Node, xf: Xf, with_ph: bool, owner: &BTreeMap<String, (String, String)>, out: &mut Vec<Shape>) {
        // Groups are walked with an explicit stack of (children, next index, transform): no recursion.
        let mut stack: Vec<(&Node, usize, Xf)> = vec![(tree, 0, xf)];
        while let Some(top) = stack.last_mut() {
            let (t, i, xf) = (top.0, top.1, top.2);
            if i >= t.kids.len() {
                stack.pop();
                continue;
            }
            top.1 += 1;
            let k = &t.kids[i];
            match k.name.as_str() {
                "grpSp" => {
                    let mut g = xf;
                    if let Some(x) = k.path(&["grpSpPr", "xfrm"]) {
                        if let (Some((x0, y0, w, h)), Some(co), Some(ce)) = (xfrm_of(x), x.kid("chOff"), x.kid("chExt")) {
                            let (px, py, pw, ph) = xf.apply(x0, y0, w, h);
                            let (cw, ch) = (ce.num("cx").unwrap_or(w).max(1), ce.num("cy").unwrap_or(h).max(1));
                            g = Xf { ox: px, oy: py, cx: co.num("x").unwrap_or(0), cy: co.num("y").unwrap_or(0), nx: pw.max(0), dx: cw, ny: ph.max(0), dy: ch };
                        }
                    }
                    stack.push((k, 0, g));
                }
                "sp" | "cxnSp" | "pic" | "graphicFrame" => {
                    if let Some(s) = self.shape(k, xf, with_ph, owner) {
                        out.push(s);
                    }
                }
                "AlternateContent" => {
                    // Markup compatibility: the fallback is the plain DrawingML version.
                    if let Some(f) = k.kid("Fallback") {
                        stack.push((f, 0, xf));
                    }
                }
                _ => {}
            }
        }
    }

    fn shape(&self, n: &Node, xf: Xf, with_ph: bool, owner: &BTreeMap<String, (String, String)>) -> Option<Shape> {
        let ph = placeholder(n);
        if ph.is_some() && !with_ph {
            return None;
        }
        let inherited: Vec<&Node> = match &ph {
            Some(p) => [self.layout, self.master].into_iter().flatten().filter_map(|l| l.find_ph(p)).collect(),
            None => Vec::new(),
        };
        let xfrm = shape_xfrm(n).or_else(|| inherited.iter().find_map(|i| shape_xfrm(i)));
        let (x, y, w, h) = xf.apply(xfrm.and_then(xfrm_of).unwrap_or((0, 0, 0, 0)).0, xfrm.and_then(xfrm_of).map_or(0, |v| v.1), xfrm.and_then(xfrm_of).map_or(0, |v| v.2), xfrm.and_then(xfrm_of).map_or(0, |v| v.3));
        let flip = xfrm.map_or((false, false), |x| (x.flag("flipH").unwrap_or(false), x.flag("flipV").unwrap_or(false)));
        let sp_pr = n.kid("spPr");
        let style = n.kid("style");
        let theme = self.theme;
        let geom = match sp_pr.and_then(|s| s.kid("prstGeom")).and_then(|g| g.attr("prst")).unwrap_or(if n.name == "cxnSp" { "line" } else { "rect" }) {
            "roundRect" | "snipRoundRect" | "round2SameRect" | "flowChartAlternateProcess" => Geom::RoundRect,
            "ellipse" | "flowChartConnector" | "donut" => Geom::Ellipse,
            "triangle" | "rtTriangle" => Geom::Triangle,
            "line" | "straightConnector1" | "bentConnector2" | "bentConnector3" | "curvedConnector3" => Geom::Line,
            _ => Geom::Rect,
        };
        // Fill: own spPr, else the style reference (idx 0 = none).
        let ref_color = |name: &str| style.and_then(|s| s.kid(name)).filter(|r| r.num("idx").unwrap_or(0) > 0).and_then(|r| first_color(r, theme, None));
        let fill_of = |pr: &Node| -> Option<Option<Fill>> {
            if pr.kid("noFill").is_some() {
                return Some(None);
            }
            if let Some(f) = pr.kid("solidFill") {
                return Some(first_color(f, theme, None).map(Fill::Solid));
            }
            if let Some(f) = pr.kid("gradFill") {
                return Some(f.path(&["gsLst", "gs"]).and_then(|g| first_color(g, theme, None)).map(Fill::Solid));
            }
            if let Some(f) = pr.kid("pattFill") {
                return Some(f.kid("fgClr").and_then(|c| first_color(c, theme, None)).map(Fill::Solid));
            }
            if let Some(b) = pr.path(&["blipFill", "blip"]) {
                return Some(b.attr_ns("embed").and_then(|id| owner.get(id)).map(|(_, t)| Fill::Picture(t.clone())));
            }
            None
        };
        let mut fill = sp_pr.and_then(fill_of);
        if fill.is_none() {
            fill = inherited.iter().find_map(|i| i.kid("spPr").and_then(fill_of));
        }
        let mut fill = fill.unwrap_or_else(|| ref_color("fillRef").map(Fill::Solid));
        if n.name == "pic" {
            if let Some(b) = n.path(&["blipFill", "blip"]) {
                fill = b.attr_ns("embed").and_then(|id| owner.get(id)).map(|(_, t)| Fill::Picture(t.clone()));
            }
        }
        let line_of = |pr: &Node| -> Option<Option<(u32, i64)>> {
            let ln = pr.kid("ln")?;
            if ln.kid("noFill").is_some() {
                return Some(None);
            }
            let width = ln.num("w").unwrap_or(12_700);
            let c = ln.kid("solidFill").and_then(|f| first_color(f, theme, None)).or_else(|| ln.path(&["gradFill", "gsLst", "gs"]).and_then(|g| first_color(g, theme, None)));
            match c {
                Some(c) => Some(Some((c, width))),
                None => ref_color("lnRef").map(|c| Some((c, width))),
            }
        };
        let line = sp_pr.and_then(line_of).or_else(|| inherited.iter().find_map(|i| i.kid("spPr").and_then(line_of))).unwrap_or_else(|| {
            let w = style.and_then(|s| s.kid("lnRef")).and_then(|r| r.num("idx")).map_or(12_700, |i| 9_525 * i.max(1));
            ref_color("lnRef").map(|c| (c, w))
        });
        let font_ref = style.and_then(|s| s.kid("fontRef")).and_then(|r| first_color(r, theme, None));

        // Text body and its properties (own bodyPr over the inherited ones).
        let body = n.kid("txBody");
        let body_prs: Vec<&Node> = body.and_then(|b| b.kid("bodyPr")).into_iter().chain(inherited.iter().filter_map(|i| i.path(&["txBody", "bodyPr"]))).collect();
        let battr = |k: &str| body_prs.iter().find_map(|b| b.attr(k));
        let bnum = |k: &str, d: i64| battr(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        let anchor = match battr("anchor") {
            Some("ctr") => Anchor::Middle,
            Some("b") => Anchor::Bottom,
            _ => Anchor::Top,
        };
        let insets = [bnum("lIns", 91_440), bnum("tIns", 45_720), bnum("rIns", 91_440), bnum("bIns", 45_720)];
        let scale = body_prs.iter().find_map(|b| b.kid("normAutofit")).and_then(|a| a.num("fontScale")).unwrap_or(100_000).clamp(10_000, 100_000) as u32;
        let paras = body.map(|b| self.paras(b, ph.as_ref(), font_ref, scale)).unwrap_or_default();

        let mut table = None;
        let mut label = None;
        if n.name == "graphicFrame" {
            let data = n.path(&["graphic", "graphicData"]);
            if let Some(tbl) = data.and_then(|d| d.kid("tbl")) {
                table = Some(self.table(tbl));
            } else if let Some(d) = data {
                let uri = d.attr("uri").unwrap_or("");
                label = Some(String::from(if uri.ends_with("/chart") {
                    "grafic"
                } else if uri.ends_with("/diagram") {
                    "schema SmartArt"
                } else {
                    "obiect"
                }));
            }
        }
        let is_title = ph.as_ref().is_some_and(|p| ph_family(&p.0) == "title");
        Some(Shape { x, y, w, h, geom, flip, fill, line, paras, anchor, insets, table, label, is_title })
    }

    fn table(&self, tbl: &Node) -> Table {
        let theme = self.theme;
        let pr = tbl.kid("tblPr");
        let first_row = pr.and_then(|p| p.flag("firstRow")).unwrap_or(false);
        let band_row = pr.and_then(|p| p.flag("bandRow")).unwrap_or(false);
        let styled = pr.and_then(|p| p.kid("tableStyleId")).is_some();
        let accent = theme.scheme("accent1");
        let cols: Vec<i64> = tbl.kid("tblGrid").map(|g| g.kids_named("gridCol").map(|c| c.num("w").unwrap_or(0)).collect()).unwrap_or_default();
        let mut rows = Vec::new();
        for (ri, tr) in tbl.kids_named("tr").enumerate() {
            let header = first_row && ri == 0;
            // The default table style (medium 2, accent 1): a dark header with white bold text, banded light rows.
            let auto_fill = if !styled {
                None
            } else if header {
                Some(accent)
            } else if band_row && (ri - first_row as usize) % 2 == 0 {
                Some(tint(accent, 0.4))
            } else {
                Some(tint(accent, 0.2))
            };
            let mut cells = Vec::new();
            for tc in tr.kids_named("tc") {
                let covered = tc.flag("hMerge").unwrap_or(false) || tc.flag("vMerge").unwrap_or(false);
                let span = if covered { (0, 0) } else { (tc.num("gridSpan").unwrap_or(1).max(1) as usize, tc.num("rowSpan").unwrap_or(1).max(1) as usize) };
                let tcpr = tc.kid("tcPr");
                let fill = match tcpr {
                    Some(p) if p.kid("noFill").is_some() => None,
                    Some(p) if p.kid("solidFill").is_some() => first_color(p.kid("solidFill").unwrap(), theme, None),
                    _ => auto_fill,
                };
                let font = if header && styled { Some(theme.scheme("lt1")) } else { None };
                let mut paras = tc.kid("txBody").map(|b| self.paras(b, None, font, 100_000)).unwrap_or_default();
                if header && styled {
                    for p in &mut paras {
                        for r in &mut p.runs {
                            r.bold = true;
                        }
                    }
                }
                cells.push(Cell { paras, fill, span });
            }
            rows.push((tr.num("h").unwrap_or(370_840), cells));
        }
        Table { cols, rows }
    }
}

fn tint(c: u32, keep: f32) -> u32 {
    let (r, g, b) = rgb(c);
    pack(1.0 - (1.0 - r) * keep, 1.0 - (1.0 - g) * keep, 1.0 - (1.0 - b) * keep)
}

/// The most bytes a .pptx (or one of its parts) may have here.
pub const MAX_PPTX: usize = 32 * 1024 * 1024;

/// Reads a whole presentation.
pub fn read(data: &[u8]) -> Result<Deck, String> {
    if !crate::arhiva::is_zip(data) {
        return Err(String::from("nu e un fisier .pptx (nu e ZIP)"));
    }
    let (items, _) = crate::arhiva::read(data, true)?;
    let mut parts = BTreeMap::new();
    for (l, d) in items {
        if let Some(d) = d {
            parts.insert(l.name, d);
        }
    }
    let pkg = Package { parts };
    let main = pkg.rels("").values().find(|(k, _)| k == "officeDocument").map(|(_, t)| t.clone()).unwrap_or_else(|| String::from("ppt/presentation.xml"));
    let pres = pkg.xml(&main).ok_or_else(|| format!("lipseste {} (nu e o prezentare)", main))?;
    if pres.name != "presentation" {
        return Err(format!("{} nu e o prezentare ({})", main, pres.name));
    }
    let (cx, cy) = pres.kid("sldSz").map_or((12_192_000, 6_858_000), |s| (s.num("cx").unwrap_or(12_192_000), s.num("cy").unwrap_or(6_858_000)));
    let pres_rels = pkg.rels(&main);
    let mut slide_parts = Vec::new();
    if let Some(list) = pres.kid("sldIdLst") {
        for s in list.kids_named("sldId") {
            if let Some((_, t)) = s.attr_ns("id").and_then(|id| pres_rels.get(id)) {
                slide_parts.push(t.clone());
            }
        }
    }
    let theme_part = pres_rels.values().find(|(k, _)| k == "theme").map(|(_, t)| t.clone());
    let mut theme = theme_part.as_deref().and_then(|p| pkg.xml(p)).map(|t| read_theme(&t)).unwrap_or_else(Theme::default_theme);
    let default_style = levels(pres.kid("defaultTextStyle"), &theme);

    let load = |part: &str| -> Option<Layer> { Some(Layer { root: pkg.xml(part)?, rels: pkg.rels(part) }) };
    let mut masters: BTreeMap<String, (Layer, Theme)> = BTreeMap::new();
    let mut layouts: BTreeMap<String, (Layer, String)> = BTreeMap::new();
    let mut slides = Vec::new();
    let mut media = BTreeMap::new();
    for sp in &slide_parts {
        let Some(slide) = load(sp) else { continue };
        let layout_part = slide.rels.values().find(|(k, _)| k == "slideLayout").map(|(_, t)| t.clone());
        if let Some(lp) = &layout_part {
            if !layouts.contains_key(lp) {
                if let Some(l) = load(lp) {
                    let mp = l.rels.values().find(|(k, _)| k == "slideMaster").map(|(_, t)| t.clone()).unwrap_or_default();
                    if !masters.contains_key(&mp) {
                        if let Some(m) = load(&mp) {
                            let mut t = m.rels.values().find(|(k, _)| k == "theme").and_then(|(_, p)| pkg.xml(p)).map(|t| read_theme(&t)).unwrap_or_else(|| theme.clone());
                            if let Some(map) = m.root.kid("clrMap") {
                                t.map = map.attrs.iter().map(|(k, v)| (local(k).to_string(), v.clone())).collect();
                            }
                            masters.insert(mp.clone(), (m, t));
                        }
                    }
                    layouts.insert(lp.clone(), (l, mp));
                }
            }
        }
        let layout = layout_part.as_ref().and_then(|lp| layouts.get(lp));
        let master = layout.and_then(|(_, mp)| masters.get(mp));
        let th = master.map_or(&theme, |(_, t)| t).clone();
        // A layout or slide may override the colour map.
        let mut th = th;
        for layer in [layout.map(|(l, _)| l), Some(&slide)].into_iter().flatten() {
            if let Some(o) = layer.root.path(&["clrMapOvr", "overrideClrMapping"]) {
                th.map = o.attrs.iter().map(|(k, v)| (local(k).to_string(), v.clone())).collect();
            }
        }
        let tx = master.and_then(|(m, _)| m.root.kid("txStyles"));
        let master_styles = (
            levels(tx.and_then(|t| t.kid("titleStyle")), &th),
            levels(tx.and_then(|t| t.kid("bodyStyle")), &th),
            levels(tx.and_then(|t| t.kid("otherStyle")), &th),
        );
        let ctx = Ctx { theme: &th, master: master.map(|(m, _)| m), layout: layout.map(|(l, _)| l), master_styles, default_style: &default_style };
        let background = slide
            .background(&th, "")
            .or_else(|| layout.and_then(|(l, _)| l.background(&th, "")))
            .or_else(|| master.and_then(|(m, _)| m.background(&th, "")))
            .unwrap_or(Fill::Solid(th.scheme("bg1")));
        let mut shapes = Vec::new();
        let show_master = |l: &Layer| l.root.flag("showMasterSp").unwrap_or(true);
        if layout.is_none_or(|(l, _)| show_master(l)) && show_master(&slide) {
            if let Some((m, _)) = master {
                if let Some(t) = m.tree() {
                    ctx.shapes(t, Xf::id(), false, &m.rels, &mut shapes);
                }
            }
        }
        if show_master(&slide) {
            if let Some((l, _)) = layout {
                if let Some(t) = l.tree() {
                    ctx.shapes(t, Xf::id(), false, &l.rels, &mut shapes);
                }
            }
        }
        if let Some(t) = slide.tree() {
            ctx.shapes(t, Xf::id(), true, &slide.rels, &mut shapes);
        }
        // Notes: the body placeholder of the notes slide.
        let mut notes = String::new();
        if let Some(np) = slide.rels.values().find(|(k, _)| k == "notesSlide").map(|(_, t)| t.clone()) {
            if let Some(nr) = pkg.xml(&np) {
                if let Some(tree) = nr.path(&["cSld", "spTree"]) {
                    for s in tree.kids_named("sp") {
                        if placeholder(s).is_some_and(|p| p.0 == "body") {
                            for p in s.path(&["txBody"]).map(|b| b.kids_named("p").collect::<Vec<_>>()).unwrap_or_default() {
                                let line: String = p.kids.iter().filter(|r| r.name == "r" || r.name == "fld").filter_map(|r| r.kid("t")).map(|t| t.text.as_str()).collect();
                                notes.push_str(&line);
                                notes.push('\n');
                            }
                        }
                    }
                }
            }
        }
        // Keep the bytes of the pictures this slide uses.
        let mut need: Vec<String> = shapes.iter().filter_map(|s| if let Some(Fill::Picture(p)) = &s.fill { Some(p.clone()) } else { None }).collect();
        if let Fill::Picture(p) = &background {
            need.push(p.clone());
        }
        for p in need {
            if let Some(d) = pkg.parts.get(&p) {
                media.entry(p).or_insert_with(|| d.clone());
            }
        }
        let hidden = slide.root.attr("show") == Some("0");
        slides.push(Slide { background, shapes, hidden, notes: notes.trim_end().to_string() });
    }
    if slides.is_empty() {
        return Err(String::from("prezentarea nu are nicio diapozitiva"));
    }
    theme.map = default_map();
    Ok(Deck { cx, cy, slides, media, theme_fonts: theme.fonts.clone() })
}

// ---------------------------------------------------------------------------------------------------------------
// Drawing a slide into pixels.
// ---------------------------------------------------------------------------------------------------------------

/// A picture to draw into: `px[y * w + x]` = 0x00RRGGBB.
pub struct Surface<'a> {
    pub w: usize,
    pub h: usize,
    pub px: &'a mut [u32],
}

impl Surface<'_> {
    fn put(&mut self, x: i64, y: i64, c: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }
    fn rect(&mut self, x: i64, y: i64, w: i64, h: i64, c: u32) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.w as i64), (y + h).min(self.h as i64));
        for yy in y0..y1 {
            let row = yy as usize * self.w;
            if x1 > x0 {
                self.px[row + x0 as usize..row + x1 as usize].fill(c);
            }
        }
    }
    fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, width: i64, c: u32) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        let half = (width / 2).max(0);
        let mut guard = 0;
        loop {
            self.rect(x - half, y - half, width.max(1), width.max(1), c);
            if (x == x1 && y == y1) || guard > 20_000 {
                break;
            }
            guard += 1;
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
}

/// The horizontal span [l, r) of a shape's interior on row `yy` (shape box x, y, w, h).
fn span(geom: Geom, x: i64, y: i64, w: i64, h: i64, yy: i64) -> Option<(i64, i64)> {
    if yy < y || yy >= y + h || w <= 0 || h <= 0 {
        return None;
    }
    match geom {
        Geom::Ellipse => {
            // (dx / a)^2 + (dy / b)^2 <= 1, with the centre of the pixel row.
            let (a, b) = (w as f32 / 2.0, h as f32 / 2.0);
            let dy = (yy as f32 + 0.5) - (y as f32 + b);
            let t = 1.0 - (dy * dy) / (b * b);
            if t <= 0.0 {
                return None;
            }
            let half = a * sqrt(t);
            let cx = x as f32 + a;
            Some(((cx - half + 0.5) as i64, (cx + half + 0.5) as i64))
        }
        Geom::Triangle => {
            let frac = (yy - y) as f32 / h as f32;
            let half = w as f32 / 2.0 * frac;
            let cx = x as f32 + w as f32 / 2.0;
            Some(((cx - half) as i64, (cx + half + 1.0) as i64))
        }
        Geom::RoundRect => {
            let r = (w.min(h) as f32 * 0.1667).max(1.0);
            let dy = if ((yy - y) as f32) < r {
                r - (yy - y) as f32 - 0.5
            } else if ((y + h - 1 - yy) as f32) < r {
                r - (y + h - 1 - yy) as f32 - 0.5
            } else {
                0.0
            };
            let inset = if dy > 0.0 { r - sqrt((r * r - dy * dy).max(0.0)) } else { 0.0 };
            Some((x + inset as i64, x + w - inset as i64))
        }
        Geom::Rect | Geom::Line => Some((x, x + w)),
    }
}

/// Square root by Newton's method (no `std` here).
fn sqrt(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = if v > 1.0 { v } else { 1.0 };
    for _ in 0..20 {
        x = 0.5 * (x + v / x);
    }
    x
}

/// Pictures decoded for drawing, by part name (filled on demand by `render`).
pub type Pictures = BTreeMap<String, Option<crate::png::Picture>>;

fn picture<'p>(deck: &Deck, cache: &'p mut Pictures, part: &str) -> Option<&'p crate::png::Picture> {
    if !cache.contains_key(part) {
        let pic = deck.media.get(part).and_then(|d| crate::poze::decode(d).ok());
        cache.insert(part.to_string(), pic);
    }
    cache.get(part).and_then(|p| p.as_ref())
}

fn blit(s: &mut Surface, p: &crate::png::Picture, x: i64, y: i64, w: i64, h: i64, clip: Option<(Geom, i64, i64, i64, i64)>) {
    if p.width == 0 || p.height == 0 || w <= 0 || h <= 0 {
        return;
    }
    for yy in y.max(0)..(y + h).min(s.h as i64) {
        let (l, r) = match clip {
            Some((g, cx, cy, cw, ch)) => match span(g, cx, cy, cw, ch, yy) {
                Some(v) => v,
                None => continue,
            },
            None => (x, x + w),
        };
        let py = (((yy - y) * p.height as i64) / h).clamp(0, p.height as i64 - 1) as usize;
        for xx in l.max(x).max(0)..r.min(x + w).min(s.w as i64) {
            let pxx = (((xx - x) * p.width as i64) / w).clamp(0, p.width as i64 - 1) as usize;
            s.px[yy as usize * s.w + xx as usize] = p.pixels[py * p.width + pxx];
        }
    }
}

// ---- text ----

/// The font's cell: glyph columns plus one of space, and rows. Sizes: the font's 10 rows are taken as 0.86 of the
/// em, so a run of `size_px` pixels draws each font pixel `size_px * 0.86 / 10` pixels tall.
const CELL_W: i64 = crate::font::GLYPH_W as i64 + 1;
const CELL_H: i64 = crate::font::GLYPH_H as i64;

/// The glyph scale in 1/256 for a size in pixels (×256).
fn glyph_scale(size_px256: i64) -> i64 {
    (size_px256 * 86 / 100 / CELL_H).max(64)
}

fn char_w(size_px256: i64) -> i64 {
    (CELL_W * glyph_scale(size_px256) / 256).max(1)
}

fn draw_char(s: &mut Surface, x: i64, y: i64, c: char, size_px256: i64, run: &Run) {
    let sc = glyph_scale(size_px256);
    let rows = crate::font::glyph(c);
    let (gw, gh) = ((crate::font::GLYPH_W as i64 * sc + 255) / 256, (CELL_H * sc + 255) / 256);
    let bold = if run.bold { (sc / 512).max(1) } else { 0 };
    for oy in 0..gh {
        let fy = ((oy * 256) / sc).min(CELL_H - 1) as usize;
        let bits = rows[fy];
        if bits == 0 {
            continue;
        }
        let lean = if run.italic { (gh - 1 - oy) / 4 } else { 0 };
        for ox in 0..gw {
            let fx = ((ox * 256) / sc).min(crate::font::GLYPH_W as i64 - 1) as usize;
            if bits & (1 << (crate::font::GLYPH_W - 1 - fx)) != 0 {
                for b in 0..=bold {
                    s.put(x + ox + lean + b, y + oy, run.color);
                }
            }
        }
    }
}

/// A piece of a line: text of one run, its width.
struct Piece<'a> {
    text: String,
    run: &'a Run,
    size: i64,
    width: i64,
}

struct Line<'a> {
    pieces: Vec<Piece<'a>>,
    width: i64,
    height: i64,
    /// The bullet and the paragraph (for the first line of a paragraph).
    bullet: Option<(&'a str, &'a Run)>,
    indent: i64,
    align: Align,
}

/// Lays text out in lines no wider than `width` pixels. `px_per_pt256` = pixels per point × 256.
fn layout<'a>(paras: &'a [Para], width: i64, px_per_pt256: i64, emu_px: &dyn Fn(i64) -> i64) -> Vec<Line<'a>> {
    let mut lines = Vec::new();
    for p in paras {
        let size_of = |r: &Run| r.size as i64 * px_per_pt256 / 100;
        let indent = emu_px(p.margin) + if p.bullet.is_some() && p.margin == 0 { emu_px(342_900) } else { 0 };
        let avail = (width - indent).max(char_w(256 * 8));
        let first_run = p.runs.iter().find(|r| !r.text.is_empty());
        let mut cur = Line { pieces: Vec::new(), width: 0, height: 0, bullet: None, indent, align: p.align };
        if let (Some(b), Some(r)) = (p.bullet.as_deref(), first_run) {
            cur.bullet = Some((b, r));
        }
        if p.runs.iter().all(|r| r.text.is_empty()) {
            cur.height = p.empty_size as i64 * px_per_pt256 / 100 * 12 / 10 / 256;
            lines.push(cur);
            continue;
        }
        for r in &p.runs {
            let sz = size_of(r);
            let cw = char_w(sz);
            // Words with their spaces; a "\n" run breaks the line.
            let mut rest = r.text.as_str();
            while !rest.is_empty() {
                if let Some(t) = rest.strip_prefix('\n') {
                    let height = cur.height.max(sz * 12 / 10 / 256);
                    let done = core::mem::replace(&mut cur, Line { pieces: Vec::new(), width: 0, height: 0, bullet: None, indent, align: p.align });
                    lines.push(Line { height, ..done });
                    rest = t;
                    continue;
                }
                let end = rest.find(|c: char| c == ' ' || c == '\n').map_or(rest.len(), |e| if rest.as_bytes()[e] == b' ' { e + 1 } else { e });
                let end = if end == 0 { 1 } else { end };
                let word = &rest[..end];
                rest = &rest[end..];
                let ww = word.chars().count() as i64 * cw;
                let visible = word.trim_end().chars().count() as i64 * cw;
                if cur.width + visible > avail && cur.width > 0 {
                    let done = core::mem::replace(&mut cur, Line { pieces: Vec::new(), width: 0, height: 0, bullet: None, indent, align: p.align });
                    lines.push(done);
                }
                // A word longer than the line is cut by characters.
                let mut word = word.to_string();
                while word.chars().count() as i64 * cw > avail && cur.width == 0 && word.chars().count() > 1 {
                    let fit = (avail / cw).max(1) as usize;
                    let head: String = word.chars().take(fit).collect();
                    let tail: String = word.chars().skip(fit).collect();
                    cur.pieces.push(Piece { width: fit as i64 * cw, text: head, run: r, size: sz });
                    cur.height = cur.height.max(sz * 12 / 10 / 256);
                    cur.width = fit as i64 * cw;
                    let done = core::mem::replace(&mut cur, Line { pieces: Vec::new(), width: 0, height: 0, bullet: None, indent, align: p.align });
                    lines.push(done);
                    word = tail;
                }
                let ww = if word.chars().count() as i64 * cw == ww { ww } else { word.chars().count() as i64 * cw };
                cur.pieces.push(Piece { text: word, run: r, size: sz, width: ww });
                cur.width += ww;
                cur.height = cur.height.max(sz * 12 / 10 / 256);
            }
        }
        lines.push(cur);
    }
    lines
}

fn draw_text(s: &mut Surface, paras: &[Para], bx: i64, by: i64, bw: i64, bh: i64, anchor: Anchor, px_per_pt256: i64, emu_px: &dyn Fn(i64) -> i64) {
    let lines = layout(paras, bw, px_per_pt256, emu_px);
    let total: i64 = lines.iter().map(|l| l.height).sum();
    let mut y = match anchor {
        Anchor::Top => by,
        Anchor::Middle => by + (bh - total) / 2,
        Anchor::Bottom => by + bh - total,
    };
    for l in &lines {
        // Trailing spaces do not count for alignment.
        let trail = l.pieces.last().map_or(0, |p| (p.text.chars().count() - p.text.trim_end().chars().count()) as i64 * char_w(p.size));
        let used = l.width - trail;
        let x0 = bx + l.indent
            + match l.align {
                Align::Left => 0,
                Align::Center => (bw - l.indent - used) / 2,
                Align::Right => bw - l.indent - used,
            };
        let base = y + l.height * 85 / 100;
        if let Some((b, r)) = l.bullet {
            let sz = r.size as i64 * px_per_pt256 / 100;
            let bxp = x0 - (b.chars().count() as i64 + 1) * char_w(sz);
            let gh = CELL_H * glyph_scale(sz) / 256;
            let mut chars = b.chars();
            match (chars.next(), chars.next()) {
                // Dots and squares are not in the built-in font: drawn here, a third of the text height.
                (Some(c @ ('•' | '●' | '◦' | '○' | '▪' | '■' | '□' | '◆' | '♦' | '➢' | '►' | '▸' | '✓' | '✔' | '√')), None) => {
                    let d = (gh / 2).max(2);
                    let (cx, cy) = (bxp + char_w(sz) / 2, base - gh / 2);
                    let hollow = matches!(c, '◦' | '○' | '□');
                    for yy in 0..d {
                        let row = match span(if matches!(c, '▪' | '■' | '□') { Geom::Rect } else { Geom::Ellipse }, cx - d / 2, cy - d / 2, d, d, cy - d / 2 + yy) {
                            Some(v) => v,
                            None => continue,
                        };
                        if hollow && yy > 0 && yy < d - 1 {
                            s.rect(row.0, cy - d / 2 + yy, 1, 1, r.color);
                            s.rect(row.1 - 1, cy - d / 2 + yy, 1, 1, r.color);
                        } else {
                            s.rect(row.0, cy - d / 2 + yy, row.1 - row.0, 1, r.color);
                        }
                    }
                }
                _ => {
                    for (i, c) in b.chars().enumerate() {
                        draw_char(s, bxp + i as i64 * char_w(sz), base - gh, c, sz, &Run { bold: false, italic: false, ..r.clone() });
                    }
                }
            }
        }
        let mut x = x0;
        for p in &l.pieces {
            let cw = char_w(p.size);
            let gh = CELL_H * glyph_scale(p.size) / 256;
            for (i, c) in p.text.chars().enumerate() {
                draw_char(s, x + i as i64 * cw, base - gh, c, p.size, p.run);
            }
            let thick = (p.size / 256 / 14).max(1);
            let vis = p.text.trim_end().chars().count() as i64 * cw;
            if p.run.underline {
                s.rect(x, base + thick, vis, thick, p.run.color);
            }
            if p.run.strike {
                s.rect(x, base - gh / 2, vis, thick, p.run.color);
            }
            x += p.width;
        }
        y += l.height;
    }
}

/// Draws slide `index` of `deck` to fill the surface (the slide's shape is kept: bars at the sides if needed).
pub fn render(deck: &Deck, index: usize, s: &mut Surface, cache: &mut Pictures) {
    let Some(slide) = deck.slides.get(index) else { return };
    s.px.fill(0);
    // Fit the slide.
    let (cx, cy) = (deck.cx.max(1), deck.cy.max(1));
    let (sw, sh) = (s.w as i64, s.h as i64);
    let (w, h) = if sw * cy <= sh * cx { (sw, sw * cy / cx) } else { (sh * cx / cy, sh) };
    let (ox, oy) = ((sw - w) / 2, (sh - h) / 2);
    let px = |v: i64| v * w / cx;
    let pyy = |v: i64| v * h / cy;
    // Pixels per point × 256 (a point is 12 700 EMU).
    let ppt256 = 12_700 * 256 * w / cx;
    let emu_px = |v: i64| v * w / cx;
    match &slide.background {
        Fill::Solid(c) => s.rect(ox, oy, w, h, *c),
        Fill::Picture(p) => match picture(deck, cache, p) {
            Some(pic) => blit(s, pic, ox, oy, w, h, None),
            None => s.rect(ox, oy, w, h, 0xFFFFFF),
        },
    }
    for sh in &slide.shapes {
        let (x, y, ww, hh) = (ox + px(sh.x), oy + pyy(sh.y), px(sh.w), pyy(sh.h));
        if sh.geom == Geom::Line {
            if let Some((c, lw)) = sh.line {
                let (mut x0, mut y0, mut x1, mut y1) = (x, y, x + ww, y + hh);
                if sh.flip.0 {
                    core::mem::swap(&mut x0, &mut x1);
                }
                if sh.flip.1 {
                    core::mem::swap(&mut y0, &mut y1);
                }
                s.line(x0, y0, x1, y1, emu_px(lw).max(1), c);
            }
            continue;
        }
        match &sh.fill {
            Some(Fill::Solid(c)) => {
                for yy in y.max(0)..(y + hh).min(s.h as i64) {
                    if let Some((l, r)) = span(sh.geom, x, y, ww, hh, yy) {
                        s.rect(l, yy, r - l, 1, *c);
                    }
                }
            }
            Some(Fill::Picture(p)) => {
                if let Some(pic) = picture(deck, cache, p) {
                    let clip = if sh.geom == Geom::Rect { None } else { Some((sh.geom, x, y, ww, hh)) };
                    blit(s, pic, x, y, ww, hh, clip);
                } else {
                    s.rect(x, y, ww, hh, 0xD0D0D0);
                }
            }
            None => {}
        }
        if let Some((c, lw)) = sh.line {
            let t = emu_px(lw).max(1);
            match sh.geom {
                Geom::Rect => {
                    s.rect(x, y, ww, t, c);
                    s.rect(x, y + hh - t, ww, t, c);
                    s.rect(x, y, t, hh, c);
                    s.rect(x + ww - t, y, t, hh, c);
                }
                g => {
                    // The outline of a curved shape: the ends of each row's span (and the top / bottom rows).
                    for yy in y.max(0)..(y + hh).min(s.h as i64) {
                        if let Some((l, r)) = span(g, x, y, ww, hh, yy) {
                            if yy < y + t || yy >= y + hh - t {
                                s.rect(l, yy, r - l, 1, c);
                            } else {
                                let (pl, pr) = span(g, x, y, ww, hh, yy - 1).unwrap_or((l, r));
                                let (nl, nr) = span(g, x, y, ww, hh, yy + 1).unwrap_or((l, r));
                                let left = (l.min(pl).min(nl), l.max(pl).max(nl) + t);
                                let right = (r.min(pr).min(nr) - t, r.max(pr).max(nr));
                                s.rect(left.0, yy, left.1 - left.0, 1, c);
                                s.rect(right.0, yy, right.1 - right.0, 1, c);
                            }
                        }
                    }
                }
            }
        }
        if let Some(t) = &sh.table {
            draw_table(s, t, x, y, &px, &pyy, ppt256, &emu_px);
        }
        if let Some(l) = &sh.label {
            s.rect(x, y, ww, hh, 0xF2F2F2);
            let c = 0x808080;
            s.rect(x, y, ww, 1, c);
            s.rect(x, y + hh - 1, ww, 1, c);
            s.rect(x, y, 1, hh, c);
            s.rect(x + ww - 1, y, 1, hh, c);
            let run = Run { text: format!("[{}]", l), size: 1400, bold: false, italic: true, underline: false, strike: false, color: 0x606060 };
            let para = Para { runs: vec![run], align: Align::Center, level: 0, bullet: None, margin: 0, empty_size: 1400 };
            draw_text(s, &[para], x, y, ww, hh, Anchor::Middle, ppt256, &emu_px);
        }
        if !sh.paras.is_empty() {
            let [l, t, r, b] = sh.insets.map(emu_px);
            draw_text(s, &sh.paras, x + l, y + t, (ww - l - r).max(1), (hh - t - b).max(1), sh.anchor, ppt256, &emu_px);
        }
    }
}

fn draw_table(s: &mut Surface, t: &Table, x: i64, y: i64, px: &dyn Fn(i64) -> i64, py: &dyn Fn(i64) -> i64, ppt256: i64, emu_px: &dyn Fn(i64) -> i64) {
    let col_x: Vec<i64> = core::iter::once(0).chain(t.cols.iter().scan(0, |a, w| {
        *a += w;
        Some(*a)
    })).collect();
    let mut row_y = vec![0i64];
    for (h, _) in &t.rows {
        let last = *row_y.last().unwrap();
        row_y.push(last + h);
    }
    let border = 0xFFFFFF;
    for (ri, (_, cells)) in t.rows.iter().enumerate() {
        for (ci, c) in cells.iter().enumerate() {
            if c.span.0 == 0 || ci >= t.cols.len() {
                continue;
            }
            let (c1, r1) = ((ci + c.span.0).min(t.cols.len()), (ri + c.span.1).min(t.rows.len()));
            let (cx0, cy0) = (x + px(col_x[ci]), y + py(row_y[ri]));
            let (cw, ch) = (px(col_x[c1]) - px(col_x[ci]), py(row_y[r1]) - py(row_y[ri]));
            if let Some(f) = c.fill {
                s.rect(cx0, cy0, cw, ch, f);
            }
            let (li, ti) = (emu_px(91_440), emu_px(45_720));
            draw_text(s, &c.paras, cx0 + li, cy0 + ti, (cw - 2 * li).max(1), (ch - 2 * ti).max(1), Anchor::Top, ppt256, emu_px);
        }
    }
    // Thin lines between the cells (the default style draws white ones; on a white slide use grey).
    let line = if t.rows.iter().all(|(_, r)| r.iter().all(|c| c.fill.is_none())) { 0x808080 } else { border };
    let (w, h) = (px(*col_x.last().unwrap()), py(*row_y.last().unwrap()));
    for cx in &col_x {
        s.rect(x + px(*cx), y, 1, h, line);
    }
    for ry in &row_y {
        s.rect(x, y + py(*ry), w, 1, line);
    }
}

/// A short description: "4 diapozitive, 33,9 x 19,1 cm (16:9)".
pub fn describe(deck: &Deck) -> String {
    let mm = |e: i64| (e + 18_000) / 36_000;
    let ratio = if deck.cx * 9 == deck.cy * 16 {
        " (16:9)"
    } else if deck.cx * 3 == deck.cy * 4 {
        " (4:3)"
    } else if deck.cx * 10 == deck.cy * 16 {
        " (16:10)"
    } else {
        ""
    };
    let (w, h) = (mm(deck.cx), mm(deck.cy));
    format!("{} diapozitive, {},{} x {},{} cm{}", deck.slides.len(), w / 10, w % 10, h / 10, h % 10, ratio)
}
