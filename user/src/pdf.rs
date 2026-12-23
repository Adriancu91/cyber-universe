//! A PDF reader (P6-TUF-23, v1: the structure and the text). Reads the file's objects (classic `xref` tables, the
//! compressed cross-reference streams and object streams of PDF 1.5, the updates appended at the end), with a scan of the
//! whole file when the table is wrong; decodes the usual stream filters; walks the page tree; runs the text operators of
//! a page's content and gives each glyph's Unicode text, place and size. Fonts are used only to map codes to text and to
//! advance (simple encodings with `/Differences`, `ToUnicode` maps, `Type0` / `Identity-H`); their shapes are not drawn.
//! Never panics on a bad file: every problem becomes an error message or a page with less on it.
//! Format: ISO 32000-1 (PDF 1.7) and RFC 1950/1951; our own code (no code of other PDF readers was read).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The largest stream decoded (bytes).
const MAX_STREAM: usize = 64 * 1024 * 1024;

// ---- objects ----

#[derive(Clone, Debug)]
pub enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(String),
    Array(Vec<Obj>),
    Dict(Dict),
    /// A stream: its dictionary and its raw (still encoded) bytes.
    Stream(Dict, Vec<u8>),
    Ref(u32, u16),
    /// A content stream operator (only from `Lexer::content`).
    Op(String),
}

#[derive(Clone, Debug, Default)]
pub struct Dict(pub Vec<(String, Obj)>);

impl Dict {
    pub fn get(&self, key: &str) -> Option<&Obj> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

impl Obj {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Obj::Int(i) => Some(*i as f64),
            Obj::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Obj::Int(i) => Some(*i),
            Obj::Real(r) => Some(*r as i64),
            _ => None,
        }
    }
    pub fn as_name(&self) -> Option<&str> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) | Obj::Stream(d, _) => Some(d),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&Vec<Obj>> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }
}

// ---- the lexer / parser ----

fn is_white(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delim(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

pub struct Lexer<'a> {
    pub d: &'a [u8],
    pub pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(d: &'a [u8], pos: usize) -> Lexer<'a> {
        Lexer { d, pos }
    }

    fn skip(&mut self) {
        while self.pos < self.d.len() {
            let b = self.d[self.pos];
            if is_white(b) {
                self.pos += 1;
            } else if b == b'%' {
                while self.pos < self.d.len() && self.d[self.pos] != b'\n' && self.d[self.pos] != b'\r' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let start = self.pos;
        while self.pos < self.d.len() && !is_white(self.d[self.pos]) && !is_delim(self.d[self.pos]) {
            self.pos += 1;
        }
        &self.d[start..self.pos]
    }

    /// The next unsigned integer, if there is one here (position unchanged otherwise).
    fn peek_uint(&mut self) -> Option<(u64, usize)> {
        let save = self.pos;
        self.skip();
        let w = self.word();
        let r = if !w.is_empty() && w.iter().all(|b| b.is_ascii_digit()) { core::str::from_utf8(w).ok().and_then(|s| s.parse().ok()) } else { None };
        let end = self.pos;
        self.pos = save;
        r.map(|v| (v, end))
    }

    fn literal(&mut self) -> Vec<u8> {
        // After '(': balanced parentheses, backslash escapes.
        let mut out = Vec::new();
        let mut depth = 1;
        while self.pos < self.d.len() {
            let b = self.d[self.pos];
            self.pos += 1;
            match b {
                b'(' => {
                    depth += 1;
                    out.push(b);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(b);
                }
                b'\\' if self.pos < self.d.len() => {
                    let e = self.d[self.pos];
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'\r' => {
                            if self.d.get(self.pos) == Some(&b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.d.get(self.pos) {
                                    Some(&c @ b'0'..=b'7') => {
                                        v = v * 8 + (c - b'0') as u32;
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8);
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(b),
            }
        }
        out
    }

    fn hex(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut half: Option<u8> = None;
        while self.pos < self.d.len() {
            let b = self.d[self.pos];
            self.pos += 1;
            if b == b'>' {
                break;
            }
            let v = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => continue,
            };
            match half.take() {
                Some(h) => out.push(h << 4 | v),
                None => half = Some(v),
            }
        }
        if let Some(h) = half {
            out.push(h << 4);
        }
        out
    }

    fn name(&mut self) -> String {
        // After '/': #xx escapes.
        let w = self.word();
        let mut out = Vec::with_capacity(w.len());
        let mut i = 0;
        while i < w.len() {
            if w[i] == b'#' && i + 3 <= w.len() {
                if let Ok(v) = u8::from_str_radix(core::str::from_utf8(&w[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(w[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    }

    /// The next object; `content` = operators are allowed (content streams), otherwise a bare word ends the object.
    pub fn obj(&mut self, content: bool, depth: usize) -> Option<Obj> {
        self.skip();
        if self.pos >= self.d.len() || depth > 64 {
            return None;
        }
        let b = self.d[self.pos];
        match b {
            b'/' => {
                self.pos += 1;
                Some(Obj::Name(self.name()))
            }
            b'(' => {
                self.pos += 1;
                Some(Obj::Str(self.literal()))
            }
            b'<' if self.d.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                let mut d = Dict::default();
                loop {
                    self.skip();
                    if self.pos >= self.d.len() {
                        break;
                    }
                    if self.d[self.pos] == b'>' {
                        self.pos += 2;
                        break;
                    }
                    if self.d[self.pos] != b'/' {
                        // A broken key: skip one object.
                        if self.obj(content, depth + 1).is_none() {
                            self.pos += 1;
                        }
                        continue;
                    }
                    self.pos += 1;
                    let k = self.name();
                    let v = self.obj(content, depth + 1).unwrap_or(Obj::Null);
                    d.0.push((k, v));
                }
                Some(Obj::Dict(d))
            }
            b'<' => {
                self.pos += 1;
                Some(Obj::Str(self.hex()))
            }
            b'[' => {
                self.pos += 1;
                let mut a = Vec::new();
                loop {
                    self.skip();
                    if self.pos >= self.d.len() {
                        break;
                    }
                    if self.d[self.pos] == b']' {
                        self.pos += 1;
                        break;
                    }
                    match self.obj(content, depth + 1) {
                        Some(o) => a.push(o),
                        None => self.pos += 1,
                    }
                }
                Some(Obj::Array(a))
            }
            b']' | b'>' | b')' | b'{' | b'}' => {
                self.pos += 1;
                if content { Some(Obj::Op(String::from_utf8_lossy(&[b]).to_string())) } else { None }
            }
            _ => {
                let start = self.pos;
                let w = self.word();
                if w.is_empty() {
                    self.pos += 1;
                    return None;
                }
                let s = core::str::from_utf8(w).unwrap_or("");
                if let Ok(i) = s.parse::<i64>() {
                    if !content && i >= 0 {
                        // "N G R" = a reference.
                        if let Some((g, end)) = self.peek_uint() {
                            let mut l = Lexer { d: self.d, pos: end };
                            l.skip();
                            if l.d.get(l.pos) == Some(&b'R') && l.d.get(l.pos + 1).is_none_or(|c| is_white(*c) || is_delim(*c)) {
                                self.pos = l.pos + 1;
                                return Some(Obj::Ref(i as u32, g as u16));
                            }
                        }
                    }
                    return Some(Obj::Int(i));
                }
                if let Some(r) = parse_real(s) {
                    return Some(Obj::Real(r));
                }
                match s {
                    "true" => Some(Obj::Bool(true)),
                    "false" => Some(Obj::Bool(false)),
                    "null" => Some(Obj::Null),
                    _ if content => Some(Obj::Op(s.to_string())),
                    _ => {
                        self.pos = start;
                        None
                    }
                }
            }
        }
    }
}

fn parse_real(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.is_empty() || !b.iter().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+')) || !b.iter().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let (neg, body) = match b[0] {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    let body = body.trim_start_matches('-'); // "--5" happens in broken files
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let mut v = 0.0f64;
    for c in int.bytes().filter(|c| c.is_ascii_digit()) {
        v = v * 10.0 + (c - b'0') as f64;
    }
    let mut scale = 0.1;
    for c in frac.bytes().filter(|c| c.is_ascii_digit()) {
        v += (c - b'0') as f64 * scale;
        scale *= 0.1;
    }
    Some(if neg { -v } else { v })
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if hay.len() < needle.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).rev().find(|&i| &hay[i..i + needle.len()] == needle)
}

// ---- filters ----

fn predictor(data: Vec<u8>, parms: Option<&Dict>) -> Result<Vec<u8>, String> {
    let Some(p) = parms else { return Ok(data) };
    let pred = p.get("Predictor").and_then(|o| o.as_i64()).unwrap_or(1);
    if pred < 10 {
        return Ok(data); // 1 = none; 2 (TIFF) is rare: left as it is
    }
    let colors = p.get("Colors").and_then(|o| o.as_i64()).unwrap_or(1).clamp(1, 4) as usize;
    let bits = p.get("BitsPerComponent").and_then(|o| o.as_i64()).unwrap_or(8).clamp(1, 16) as usize;
    let columns = p.get("Columns").and_then(|o| o.as_i64()).unwrap_or(1).clamp(1, 1 << 20) as usize;
    let bpp = (colors * bits).div_ceil(8);
    let row = (colors * bits * columns).div_ceil(8);
    let mut out = Vec::with_capacity(data.len());
    let mut prev = alloc::vec![0u8; row];
    for chunk in data.chunks(row + 1) {
        if chunk.len() < row + 1 {
            break;
        }
        let f = chunk[0];
        let mut cur = chunk[1..].to_vec();
        for i in 0..row {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = cur[i].wrapping_add(match f {
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    let p = a as i16 + b as i16 - c as i16;
                    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                _ => 0,
            });
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    Ok(out)
}

fn ascii_hex(d: &[u8]) -> Vec<u8> {
    let mut l = Lexer::new(d, 0);
    l.hex()
}

fn ascii85(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut n = 0;
    let mut i = if d.starts_with(b"<~") { 2 } else { 0 };
    while i < d.len() {
        let c = d[i];
        i += 1;
        match c {
            b'~' => break,
            b'z' if n == 0 => out.extend_from_slice(&[0, 0, 0, 0]),
            b'!'..=b'u' => {
                group[n] = (c - b'!') as u32;
                n += 1;
                if n == 5 {
                    let v = group.iter().fold(0u32, |acc, &g| acc.wrapping_mul(85).wrapping_add(g));
                    out.extend_from_slice(&v.to_be_bytes());
                    n = 0;
                }
            }
            _ => {}
        }
    }
    if n > 1 {
        for g in group.iter_mut().skip(n) {
            *g = 84;
        }
        let v = group.iter().fold(0u32, |acc, &g| acc.wrapping_mul(85).wrapping_add(g));
        out.extend_from_slice(&v.to_be_bytes()[..n - 1]);
    }
    out
}

fn run_length(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let n = d[i] as usize;
        i += 1;
        if n == 128 {
            break;
        } else if n < 128 {
            out.extend_from_slice(&d[i..(i + n + 1).min(d.len())]);
            i += n + 1;
        } else if i < d.len() {
            out.extend(core::iter::repeat_n(d[i], 257 - n));
            i += 1;
        }
    }
    out
}

fn flate(d: &[u8]) -> Result<Vec<u8>, String> {
    // A zlib stream (the checksum is not checked: some writers get it wrong); raw deflate as a fallback.
    let body = if d.len() > 2 && d[0] & 0x0F == 8 && u16::from_be_bytes([d[0], d[1]]) % 31 == 0 { &d[2..] } else { d };
    crate::png::inflate(body, MAX_STREAM).map_err(|e| format!("Flate: {}", e))
}

// ---- the document ----

#[derive(Clone, Copy, Debug)]
enum Entry {
    At(usize),
    InStream(u32, u32),
}

pub struct Page {
    pub dict: Dict,
    pub resources: Dict,
    /// x0, y0, x1, y1 in points.
    pub media: [f64; 4],
    pub rotate: i64,
    /// The page's object number (None for a page written straight inside its parent): edits rewrite that object.
    pub num: Option<u32>,
}

pub struct Doc {
    pub data: Vec<u8>,
    xref: BTreeMap<u32, Entry>,
    pub trailer: Dict,
    pub version: String,
    /// Decoded object streams: number -> (first offset, the (object, offset) pairs, data).
    objstm: BTreeMap<u32, (usize, Vec<(u32, usize)>, Vec<u8>)>,
    pub pages: Vec<Page>,
    /// The cross-reference table was wrong and the objects were found by scanning the file.
    pub repaired: bool,
}

impl Doc {
    pub fn open(data: Vec<u8>) -> Result<Doc, String> {
        let head = find(&data[..data.len().min(1024)], b"%PDF-", 0).ok_or("nu e un fisier PDF (lipseste %PDF-)")?;
        let version: String = data[head + 5..(head + 8).min(data.len())].iter().map(|&b| b as char).collect();
        let mut doc = Doc { data, xref: BTreeMap::new(), trailer: Dict::default(), version, objstm: BTreeMap::new(), pages: Vec::new(), repaired: false };
        let ok = doc.read_xref_chain();
        doc.load_objstms();
        if !ok || doc.catalog().is_none() {
            doc.scan();
            doc.load_objstms();
        }
        if doc.trailer.get("Encrypt").is_some() {
            return Err(String::from("PDF criptat (cu parola): nu il pot citi"));
        }
        let catalog = doc.catalog().ok_or("nu gasesc catalogul documentului (/Root)")?;
        let pages = doc.resolve(catalog.get("Pages").unwrap_or(&Obj::Null));
        let mut out = Vec::new();
        let inherit = (Dict::default(), [0.0, 0.0, 612.0, 792.0], 0);
        doc.walk(&pages, inherit, &mut out, 0);
        if out.is_empty() {
            return Err(String::from("documentul nu are nicio pagina citibila"));
        }
        doc.pages = out;
        Ok(doc)
    }

    fn catalog(&self) -> Option<Dict> {
        let root = self.trailer.get("Root")?;
        self.resolve(root).as_dict().cloned()
    }

    /// Reads the xref sections from `startxref` back through `/Prev`. False if the first one is unreadable.
    fn read_xref_chain(&mut self) -> bool {
        let tail = self.data.len().saturating_sub(2048);
        let Some(at) = rfind(&self.data[tail..], b"startxref").map(|p| p + tail) else { return false };
        let mut l = Lexer::new(&self.data, at + 9);
        let Some(Obj::Int(mut off)) = l.obj(false, 0) else { return false };
        let mut seen = Vec::new();
        let mut first = true;
        while off > 0 && (off as usize) < self.data.len() && !seen.contains(&off) && seen.len() < 64 {
            seen.push(off);
            let Some(trailer) = self.read_xref(off as usize) else { return !first };
            if first {
                self.trailer = trailer.clone();
                first = false;
            }
            // A hybrid file: /XRefStm points at a stream with the compressed objects.
            if let Some(x) = trailer.get("XRefStm").and_then(|o| o.as_i64()) {
                let _ = self.read_xref(x as usize);
            }
            off = trailer.get("Prev").and_then(|o| o.as_i64()).unwrap_or(0);
        }
        !first
    }

    /// One xref section (a table + trailer, or an XRef stream); entries already known are kept (newer wins).
    fn read_xref(&mut self, off: usize) -> Option<Dict> {
        let mut l = Lexer::new(&self.data, off);
        l.skip();
        if self.data[l.pos..].starts_with(b"xref") {
            l.pos += 4;
            loop {
                l.skip();
                if self.data[l.pos..].starts_with(b"trailer") {
                    l.pos += 7;
                    return l.obj(false, 0).and_then(|o| o.as_dict().cloned());
                }
                let (Some(Obj::Int(start)), Some(Obj::Int(count))) = (l.obj(false, 0), l.obj(false, 0)) else { return None };
                l.skip();
                for i in 0..count.max(0) as u32 {
                    let line = &self.data[l.pos..(l.pos + 20).min(self.data.len())];
                    let text = core::str::from_utf8(line).unwrap_or("");
                    let mut parts = text.split_whitespace();
                    let o = parts.next().and_then(|s| s.parse::<usize>().ok());
                    let _g = parts.next();
                    let kind = parts.next().unwrap_or("f");
                    let n = start as u32 + i;
                    if kind.starts_with('n') && n > 0 {
                        if let Some(o) = o {
                            self.xref.entry(n).or_insert(Entry::At(o));
                        }
                    }
                    // Entries are 20 bytes, but some writers use 19 or 21: go to the next line start.
                    let mut p = l.pos + 18;
                    while p < self.data.len() && !matches!(self.data[p], b'\n' | b'\r') {
                        p += 1;
                    }
                    while p < self.data.len() && matches!(self.data[p], b'\n' | b'\r' | b' ') {
                        p += 1;
                    }
                    l.pos = p;
                }
            }
        }
        // An XRef stream: "N G obj << /Type /XRef ... >> stream".
        let (_, obj) = self.parse_indirect(off)?;
        let Obj::Stream(d, raw) = obj else { return None };
        if d.get("Type").and_then(|o| o.as_name()) != Some("XRef") {
            return None;
        }
        let data = self.decode(&d, &raw).ok()?;
        let w: Vec<usize> = d.get("W")?.as_array()?.iter().map(|o| o.as_i64().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = d.get("Size").and_then(|o| o.as_i64()).unwrap_or(0);
        let index: Vec<i64> = match d.get("Index").and_then(|o| o.as_array()) {
            Some(a) => a.iter().filter_map(|o| o.as_i64()).collect(),
            None => alloc::vec![0, size],
        };
        let rec = w[0] + w[1] + w[2];
        let field = |b: &[u8]| b.iter().fold(0u64, |a, &x| a << 8 | x as u64);
        let mut at = 0;
        for pair in index.chunks(2) {
            if pair.len() < 2 {
                break;
            }
            for i in 0..pair[1].max(0) {
                if at + rec > data.len() || rec == 0 {
                    break;
                }
                let r = &data[at..at + rec];
                at += rec;
                let kind = if w[0] == 0 { 1 } else { field(&r[..w[0]]) };
                let f2 = field(&r[w[0]..w[0] + w[1]]);
                let f3 = field(&r[w[0] + w[1]..]);
                let n = (pair[0] + i) as u32;
                match kind {
                    1 if n > 0 => {
                        self.xref.entry(n).or_insert(Entry::At(f2 as usize));
                    }
                    2 => {
                        self.xref.entry(n).or_insert(Entry::InStream(f2 as u32, f3 as u32));
                    }
                    _ => {}
                }
            }
        }
        Some(d)
    }

    /// The repair: every "N G obj" of the file; the trailer from the last "trailer" or from the catalog found.
    fn scan(&mut self) {
        self.repaired = true;
        let mut found: BTreeMap<u32, usize> = BTreeMap::new();
        let mut i = 0;
        while let Some(p) = find(&self.data, b" obj", i) {
            i = p + 4;
            // Back over "N G": digits, spaces, digits.
            let mut s = p;
            let mut groups = 0;
            while groups < 2 && s > 0 {
                let end = s;
                while s > 0 && self.data[s - 1].is_ascii_digit() {
                    s -= 1;
                }
                if s == end {
                    break;
                }
                groups += 1;
                if groups < 2 {
                    while s > 0 && self.data[s - 1] == b' ' {
                        s -= 1;
                    }
                }
            }
            if groups == 2 {
                let text = core::str::from_utf8(&self.data[s..p]).unwrap_or("");
                if let Some(n) = text.split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) {
                    found.insert(n, s); // the last one wins (updates come later in the file)
                }
            }
        }
        for (n, at) in found {
            self.xref.insert(n, Entry::At(at));
        }
        if let Some(t) = rfind(&self.data, b"trailer") {
            let mut l = Lexer::new(&self.data, t + 7);
            if let Some(Obj::Dict(d)) = l.obj(false, 0) {
                if d.get("Root").is_some() {
                    self.trailer = d;
                    return;
                }
            }
        }
        let keys: Vec<u32> = self.xref.keys().copied().collect();
        for n in keys {
            if let Some(d) = self.get(n).as_dict() {
                if d.get("Type").and_then(|o| o.as_name()) == Some("Catalog") {
                    self.trailer = Dict(alloc::vec![(String::from("Root"), Obj::Ref(n, 0))]);
                    return;
                }
            }
        }
    }

    /// "N G obj <object>" at `off`, with the stream bytes if the object is a stream.
    fn parse_indirect(&self, off: usize) -> Option<(u32, Obj)> {
        let mut l = Lexer::new(&self.data, off);
        let Some(Obj::Int(n)) = l.obj(false, 0) else { return None };
        let _ = l.obj(false, 0);
        l.skip();
        if !self.data[l.pos..].starts_with(b"obj") {
            return None;
        }
        l.pos += 3;
        let o = l.obj(false, 0)?;
        l.skip();
        if let Obj::Dict(d) = &o {
            if self.data[l.pos..].starts_with(b"stream") {
                let mut s = l.pos + 6;
                if self.data.get(s) == Some(&b'\r') {
                    s += 1;
                }
                if self.data.get(s) == Some(&b'\n') {
                    s += 1;
                }
                let len = match d.get("Length") {
                    Some(Obj::Int(n)) => Some(*n as usize),
                    Some(r @ Obj::Ref(..)) => self.resolve_shallow(r).as_i64().map(|n| n as usize),
                    _ => None,
                };
                let end = match len {
                    Some(n) if s + n <= self.data.len() && self.data[s + n..(s + n + 20).min(self.data.len())].windows(9).any(|w| w == b"endstream") => s + n,
                    _ => {
                        // A wrong length: up to "endstream", without the line end before it.
                        let mut e = find(&self.data, b"endstream", s).unwrap_or(self.data.len());
                        while e > s && matches!(self.data[e - 1], b'\n' | b'\r') {
                            e -= 1;
                        }
                        e
                    }
                };
                return Some((n as u32, Obj::Stream(d.clone(), self.data[s..end].to_vec())));
            }
        }
        Some((n as u32, o))
    }

    /// The generation of object `n` as its header says ("n g obj"); 0 for objects in object streams.
    pub fn generation(&self, n: u32) -> u16 {
        match self.xref.get(&n) {
            Some(Entry::At(off)) => {
                let mut l = Lexer::new(&self.data, *off);
                let _ = l.obj(false, 0);
                match l.obj(false, 0) {
                    Some(Obj::Int(g)) if (0..=65535).contains(&g) => g as u16,
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    /// The highest object number in use + 1 (at least the trailer's /Size).
    pub fn size(&self) -> u32 {
        let known = self.xref.keys().next_back().map(|n| n + 1).unwrap_or(1);
        let size = self.trailer.get("Size").and_then(|o| o.as_i64()).unwrap_or(0).clamp(0, 8_388_607) as u32;
        known.max(size)
    }

    /// Where the newest cross-reference section starts (the `startxref` value), and whether it is a stream.
    pub fn last_xref(&self) -> Option<(usize, bool)> {
        let tail = self.data.len().saturating_sub(2048);
        let at = rfind(&self.data[tail..], b"startxref").map(|p| p + tail)?;
        let mut l = Lexer::new(&self.data, at + 9);
        let Some(Obj::Int(off)) = l.obj(false, 0) else { return None };
        let off = usize::try_from(off).ok().filter(|o| *o < self.data.len())?;
        let mut l = Lexer::new(&self.data, off);
        l.skip();
        Some((off, !self.data[l.pos..].starts_with(b"xref")))
    }

    /// The document catalog (/Root), resolved.
    pub fn root(&self) -> Option<Dict> {
        self.catalog()
    }

    /// An object by number (Null if missing).
    pub fn get(&mut self, n: u32) -> Obj {
        match self.xref.get(&n).copied() {
            Some(Entry::At(off)) if off < self.data.len() => self.parse_indirect(off).map(|(_, o)| o).unwrap_or(Obj::Null),
            Some(Entry::InStream(s, idx)) => self.from_objstm(s, idx, n),
            _ => Obj::Null,
        }
    }

    fn from_objstm(&mut self, s: u32, idx: u32, n: u32) -> Obj {
        if !self.objstm.contains_key(&s) {
            let Obj::Stream(d, raw) = self.get(s) else { return Obj::Null };
            let Ok(data) = self.decode(&d, &raw) else { return Obj::Null };
            let count = d.get("N").and_then(|o| o.as_i64()).unwrap_or(0).max(0) as usize;
            let first = d.get("First").and_then(|o| o.as_i64()).unwrap_or(0).max(0) as usize;
            let mut l = Lexer::new(&data, 0);
            let mut pairs = Vec::new();
            for _ in 0..count.min(100_000) {
                match (l.obj(true, 0), l.obj(true, 0)) {
                    (Some(Obj::Int(a)), Some(Obj::Int(b))) => pairs.push((a as u32, b as usize)),
                    _ => break,
                }
            }
            self.objstm.insert(s, (first, pairs, data));
        }
        let (first, pairs, data) = &self.objstm[&s];
        let at = pairs.get(idx as usize).filter(|(num, _)| *num == n).or_else(|| pairs.iter().find(|(num, _)| *num == n)).map(|(_, o)| first + o);
        match at {
            Some(p) if p < data.len() => Lexer::new(data, p).obj(false, 0).unwrap_or(Obj::Null),
            _ => Obj::Null,
        }
    }

    /// For a /Length reference while parsing (no object streams needed: a length is never in one).
    fn resolve_shallow(&self, o: &Obj) -> Obj {
        match o {
            Obj::Ref(n, _) => match self.xref.get(n) {
                Some(Entry::At(off)) => self.parse_indirect(*off).map(|(_, o)| o).unwrap_or(Obj::Null),
                _ => Obj::Null,
            },
            other => other.clone(),
        }
    }

    /// Follows references (up to 16 deep).
    pub fn resolve(&self, o: &Obj) -> Obj {
        let mut cur = o.clone();
        for _ in 0..16 {
            match cur {
                Obj::Ref(n, _) => {
                    // `get` needs &mut for the object-stream cache; a clone-free read path for the common case.
                    cur = match self.xref.get(&n).copied() {
                        Some(Entry::At(off)) if off < self.data.len() => self.parse_indirect(off).map(|(_, o)| o).unwrap_or(Obj::Null),
                        Some(Entry::InStream(s, idx)) => match self.objstm.get(&s) {
                            Some((first, pairs, data)) => {
                                let at = pairs.get(idx as usize).filter(|(num, _)| *num == n).or_else(|| pairs.iter().find(|(num, _)| *num == n)).map(|(_, o)| first + o);
                                match at {
                                    Some(p) if p < data.len() => Lexer::new(data, p).obj(false, 0).unwrap_or(Obj::Null),
                                    _ => Obj::Null,
                                }
                            }
                            None => Obj::Null,
                        },
                        _ => Obj::Null,
                    };
                }
                other => return other,
            }
        }
        Obj::Null
    }

    /// Loads every object stream (so `resolve` can read from them without `&mut`).
    fn load_objstms(&mut self) {
        let streams: Vec<(u32, u32, u32)> = self.xref.iter().filter_map(|(n, e)| if let Entry::InStream(s, i) = e { Some((*s, *i, *n)) } else { None }).collect();
        for (s, i, n) in streams {
            if !self.objstm.contains_key(&s) {
                let _ = self.from_objstm(s, i, n);
            }
        }
    }

    /// Decodes a stream's bytes through its filters.
    pub fn decode(&self, d: &Dict, raw: &[u8]) -> Result<Vec<u8>, String> {
        let filters: Vec<String> = match d.get("Filter").map(|f| self.resolve(f)) {
            Some(Obj::Name(n)) => alloc::vec![n],
            Some(Obj::Array(a)) => a.iter().filter_map(|o| o.as_name().map(|s| s.to_string())).collect(),
            _ => Vec::new(),
        };
        let parms: Vec<Option<Dict>> = match d.get("DecodeParms").map(|p| self.resolve(p)) {
            Some(Obj::Dict(p)) => alloc::vec![Some(p)],
            Some(Obj::Array(a)) => a.iter().map(|o| self.resolve(o).as_dict().cloned()).collect(),
            _ => Vec::new(),
        };
        let mut data = raw.to_vec();
        for (i, f) in filters.iter().enumerate() {
            let p = parms.get(i).and_then(|p| p.as_ref());
            data = match f.as_str() {
                "FlateDecode" | "Fl" => predictor(flate(&data)?, p)?,
                "ASCIIHexDecode" | "AHx" => ascii_hex(&data),
                "ASCII85Decode" | "A85" => ascii85(&data),
                "RunLengthDecode" | "RL" => run_length(&data),
                other => return Err(format!("filtrul {} nu e inca citit", other)),
            };
        }
        Ok(data)
    }

    fn walk(&mut self, node: &Obj, inherit: (Dict, [f64; 4], i64), out: &mut Vec<Page>, depth: usize) {
        self.walk_num(node, None, inherit, out, depth)
    }

    fn walk_num(&mut self, node: &Obj, num: Option<u32>, inherit: (Dict, [f64; 4], i64), out: &mut Vec<Page>, depth: usize) {
        if depth > 32 || out.len() > 10_000 {
            return;
        }
        let Some(d) = node.as_dict() else { return };
        let mut res = inherit.0.clone();
        if let Some(r) = d.get("Resources") {
            if let Some(rd) = self.resolve(r).as_dict() {
                res = rd.clone();
            }
        }
        let mut media = inherit.1;
        if let Some(m) = d.get("MediaBox").map(|m| self.resolve(m)) {
            if let Some(a) = m.as_array() {
                let v: Vec<f64> = a.iter().map(|o| self.resolve(o).as_f64().unwrap_or(0.0)).collect();
                if v.len() == 4 && v[2] != v[0] && v[3] != v[1] {
                    media = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
                }
            }
        }
        let rotate = d.get("Rotate").and_then(|r| self.resolve(r).as_i64()).unwrap_or(inherit.2);
        match d.get("Type").and_then(|t| t.as_name()) {
            Some("Page") => out.push(Page { dict: d.clone(), resources: res, media, rotate, num }),
            _ => {
                if let Some(kids) = d.get("Kids").map(|k| self.resolve(k)) {
                    for k in kids.as_array().cloned().unwrap_or_default() {
                        let kid = self.resolve(&k);
                        let n = if let Obj::Ref(n, _) = k { Some(n) } else { None };
                        self.walk_num(&kid, n, (res.clone(), media, rotate), out, depth + 1);
                    }
                } else if d.get("Contents").is_some() {
                    out.push(Page { dict: d.clone(), resources: res, media, rotate, num }); // a page without /Type
                }
            }
        }
    }

    /// A text field of the /Info dictionary (Title, Author, Producer...).
    pub fn info(&self, key: &str) -> Option<String> {
        let info = self.resolve(self.trailer.get("Info")?);
        match self.resolve(info.as_dict()?.get(key)?) {
            Obj::Str(s) => Some(text_string(&s)),
            _ => None,
        }
    }

    /// The decoded content of page `i` (all its content streams, one after the other).
    pub fn content(&self, i: usize) -> Vec<u8> {
        let Some(p) = self.pages.get(i) else { return Vec::new() };
        let c = self.resolve(p.dict.get("Contents").unwrap_or(&Obj::Null));
        let parts: Vec<Obj> = match c {
            Obj::Array(a) => a.iter().map(|o| self.resolve(o)).collect(),
            other => alloc::vec![other],
        };
        let mut out = Vec::new();
        for part in parts {
            if let Obj::Stream(d, raw) = part {
                if let Ok(data) = self.decode(&d, &raw) {
                    out.extend_from_slice(&data);
                    out.push(b'\n');
                }
            }
        }
        out
    }
}

/// A PDF "text string": UTF-16BE with a BOM, UTF-8 with a BOM, or PDFDocEncoding (here read as Latin-1).
pub fn text_string(s: &[u8]) -> String {
    if s.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = s[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return char::decode_utf16(units).map(|r| r.unwrap_or('?')).collect();
    }
    if s.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&s[3..]).to_string();
    }
    s.iter().map(|&b| b as char).collect()
}

// ---- fonts (for text only) ----

/// Windows-1252 for 0x80..0x9F (WinAnsiEncoding); 0xA0..0xFF are Latin-1.
const WIN_80: [char; 32] = [
    '€', '?', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '?', 'Ž', '?', '?', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '?', 'ž', 'Ÿ',
];

const MAC_80: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{F8FF}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

fn win_ansi(b: u8) -> char {
    match b {
        0x80..=0x9F => WIN_80[(b - 0x80) as usize],
        _ => b as char,
    }
}

fn mac_roman(b: u8) -> char {
    if b < 0x80 { b as char } else { MAC_80.chars().nth((b - 0x80) as usize).unwrap_or('?') }
}

fn standard(b: u8) -> char {
    match b {
        0x27 => '’',
        0x60 => '‘',
        0xA1..=0xFF => match b {
            0xA1 => '¡',
            0xA2 => '¢',
            0xA3 => '£',
            0xA5 => '¥',
            0xA7 => '§',
            0xAA => '“',
            0xAB => '«',
            0xAE => '\u{FB01}',
            0xAF => '\u{FB02}',
            0xB1 => '–',
            0xB2 => '†',
            0xB3 => '‡',
            0xB7 => '•',
            0xBA => '”',
            0xBB => '»',
            0xBC => '…',
            0xD0 => '—',
            0xE1 => 'Æ',
            0xE9 => 'Ø',
            0xEA => 'Œ',
            0xF1 => 'æ',
            0xF5 => 'ı',
            0xF8 => 'ø',
            0xF9 => 'œ',
            0xFA => 'ß',
            _ => '?',
        },
        _ => b as char,
    }
}

/// The text of a glyph name (Adobe's naming: the usual names, `uniXXXX`, `uXXXX[XX]`).
pub fn glyph_name(n: &str) -> Option<String> {
    let one = |c: char| Some(String::from(c));
    if n.len() == 1 && n.as_bytes()[0].is_ascii_alphabetic() {
        return one(n.chars().next().unwrap_or('?'));
    }
    if let Some(h) = n.strip_prefix("uni") {
        let units: Vec<u16> = h.as_bytes().chunks(4).filter_map(|c| u16::from_str_radix(core::str::from_utf8(c).ok()?, 16).ok()).collect();
        if !units.is_empty() {
            return Some(char::decode_utf16(units).map(|r| r.unwrap_or('?')).collect());
        }
    }
    if let Some(h) = n.strip_prefix('u') {
        if (4..=6).contains(&h.len()) {
            if let Some(c) = u32::from_str_radix(h, 16).ok().and_then(char::from_u32) {
                return one(c);
            }
        }
    }
    let base = n.split('.').next().unwrap_or(n); // "a.sc", "one.oldstyle"
    if base != n {
        return glyph_name(base);
    }
    const NAMES: &[(&str, &str)] = &[
        ("space", " "), ("exclam", "!"), ("quotedbl", "\""), ("numbersign", "#"), ("dollar", "$"), ("percent", "%"), ("ampersand", "&"),
        ("quotesingle", "'"), ("quoteright", "’"), ("parenleft", "("), ("parenright", ")"), ("asterisk", "*"), ("plus", "+"), ("comma", ","),
        ("hyphen", "-"), ("minus", "−"), ("period", "."), ("slash", "/"), ("zero", "0"), ("one", "1"), ("two", "2"), ("three", "3"), ("four", "4"),
        ("five", "5"), ("six", "6"), ("seven", "7"), ("eight", "8"), ("nine", "9"), ("colon", ":"), ("semicolon", ";"), ("less", "<"),
        ("equal", "="), ("greater", ">"), ("question", "?"), ("at", "@"), ("bracketleft", "["), ("backslash", "\\"), ("bracketright", "]"),
        ("asciicircum", "^"), ("underscore", "_"), ("grave", "`"), ("quoteleft", "‘"), ("braceleft", "{"), ("bar", "|"), ("braceright", "}"),
        ("asciitilde", "~"), ("bullet", "•"), ("endash", "–"), ("emdash", "—"), ("quotedblleft", "“"), ("quotedblright", "”"),
        ("quotesinglbase", "‚"), ("quotedblbase", "„"), ("ellipsis", "…"), ("fi", "fi"), ("fl", "fl"), ("ff", "ff"), ("ffi", "ffi"), ("ffl", "ffl"),
        ("abreve", "ă"), ("Abreve", "Ă"), ("acircumflex", "â"), ("Acircumflex", "Â"), ("icircumflex", "î"), ("Icircumflex", "Î"),
        ("scommaaccent", "ș"), ("Scommaaccent", "Ș"), ("tcommaaccent", "ț"), ("Tcommaaccent", "Ț"), ("scedilla", "ş"), ("Scedilla", "Ş"),
        ("tcedilla", "ţ"), ("Tcedilla", "Ţ"), ("eacute", "é"), ("Eacute", "É"), ("egrave", "è"), ("agrave", "à"), ("adieresis", "ä"),
        ("odieresis", "ö"), ("udieresis", "ü"), ("Adieresis", "Ä"), ("Odieresis", "Ö"), ("Udieresis", "Ü"), ("germandbls", "ß"),
        ("ccedilla", "ç"), ("ntilde", "ñ"), ("degree", "°"), ("copyright", "©"), ("registered", "®"), ("trademark", "™"), ("section", "§"),
        ("paragraph", "¶"), ("euro", "€"), ("guillemotleft", "«"), ("guillemotright", "»"), ("multiply", "×"), ("divide", "÷"), ("nbspace", " "),
        ("dotlessi", "ı"),
    ];
    NAMES.iter().find(|(k, _)| *k == base).map(|(_, v)| v.to_string())
}

/// A ToUnicode CMap: code (and its byte length) -> text.
#[derive(Default)]
struct ToUnicode {
    map: BTreeMap<(u8, u32), String>,
    /// Code lengths from `codespacerange` (1..4 bytes), in the order they are tried.
    lens: Vec<u8>,
}

fn utf16_hex(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks(2).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
    char::decode_utf16(units).map(|r| r.unwrap_or('?')).collect()
}

fn parse_cmap(data: &[u8]) -> ToUnicode {
    let mut t = ToUnicode::default();
    let mut l = Lexer::new(data, 0);
    let mut stack: Vec<Obj> = Vec::new();
    let mut mode = "";
    let code = |s: &[u8]| s.iter().fold(0u32, |a, &b| a << 8 | b as u32);
    while let Some(o) = l.obj(true, 0) {
        match o {
            Obj::Op(op) => {
                match op.as_str() {
                    "begincodespacerange" => mode = "space",
                    "beginbfchar" => mode = "char",
                    "beginbfrange" => mode = "range",
                    "endcodespacerange" => {
                        for pair in stack.chunks(2) {
                            if let Some(Obj::Str(lo)) = pair.first() {
                                let n = lo.len().clamp(1, 4) as u8;
                                if !t.lens.contains(&n) {
                                    t.lens.push(n);
                                }
                            }
                        }
                        mode = "";
                    }
                    "endbfchar" => {
                        for pair in stack.chunks(2) {
                            if let [Obj::Str(src), dst] = pair {
                                let text = match dst {
                                    Obj::Str(d) => utf16_hex(d),
                                    Obj::Name(n) => glyph_name(n).unwrap_or_default(),
                                    _ => continue,
                                };
                                t.map.insert((src.len().clamp(1, 4) as u8, code(src)), text);
                            }
                        }
                        mode = "";
                    }
                    "endbfrange" => {
                        for tri in stack.chunks(3) {
                            if let [Obj::Str(lo), Obj::Str(hi), dst] = tri {
                                let (a, b) = (code(lo), code(hi));
                                let n = lo.len().clamp(1, 4) as u8;
                                if b < a || b - a > 65_535 {
                                    continue;
                                }
                                match dst {
                                    Obj::Str(d) => {
                                        let mut units: Vec<u16> = d.chunks(2).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
                                        for c in a..=b {
                                            let s: String = char::decode_utf16(units.iter().copied()).map(|r| r.unwrap_or('?')).collect();
                                            t.map.insert((n, c), s);
                                            if let Some(last) = units.last_mut() {
                                                *last = last.wrapping_add(1);
                                            }
                                        }
                                    }
                                    Obj::Array(items) => {
                                        for (k, it) in items.iter().enumerate() {
                                            if let Obj::Str(d) = it {
                                                t.map.insert((n, a + k as u32), utf16_hex(d));
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        mode = "";
                    }
                    _ => {}
                }
                if mode.is_empty() || op.starts_with("begin") {
                    stack.clear();
                }
            }
            other => {
                if !mode.is_empty() {
                    stack.push(other);
                }
            }
        }
    }
    t.lens.sort();
    if t.lens.is_empty() {
        let mut lens: Vec<u8> = t.map.keys().map(|(n, _)| *n).collect();
        lens.sort();
        lens.dedup();
        t.lens = lens;
    }
    t
}

pub struct Font {
    /// 2-byte codes (Type0 with Identity-H / -V).
    two_byte: bool,
    /// Simple fonts: the text of each code.
    table: Vec<Option<String>>,
    to_unicode: Option<ToUnicode>,
    /// Advance widths in 1/1000 of the font size: simple fonts by code, CID fonts by CID.
    widths: BTreeMap<u32, f64>,
    default_width: f64,
    pub name: String,
}

impl Font {
    pub fn load(doc: &Doc, d: &Dict) -> Font {
        let sub = d.get("Subtype").and_then(|o| o.as_name()).unwrap_or("Type1").to_string();
        let name = d.get("BaseFont").and_then(|o| o.as_name()).unwrap_or("?").to_string();
        let to_unicode = match d.get("ToUnicode").map(|o| doc.resolve(o)) {
            Some(Obj::Stream(sd, raw)) => doc.decode(&sd, &raw).ok().map(|data| parse_cmap(&data)),
            _ => None,
        };
        let mut widths = BTreeMap::new();
        if sub == "Type0" {
            let desc = d.get("DescendantFonts").map(|o| doc.resolve(o)).and_then(|a| a.as_array().and_then(|a| a.first().cloned())).map(|o| doc.resolve(&o));
            let mut default_width = 1000.0;
            if let Some(dd) = desc.as_ref().and_then(|x| x.as_dict()) {
                default_width = dd.get("DW").and_then(|o| doc.resolve(o).as_f64()).unwrap_or(1000.0);
                if let Some(Obj::Array(w)) = dd.get("W").map(|o| doc.resolve(o)) {
                    let mut i = 0;
                    while i < w.len() {
                        let first = doc.resolve(&w[i]).as_i64().unwrap_or(0) as u32;
                        match w.get(i + 1).map(|o| doc.resolve(o)) {
                            Some(Obj::Array(list)) => {
                                for (k, v) in list.iter().enumerate() {
                                    widths.insert(first + k as u32, doc.resolve(v).as_f64().unwrap_or(default_width));
                                }
                                i += 2;
                            }
                            Some(last) => {
                                let last = last.as_i64().unwrap_or(0) as u32;
                                let v = w.get(i + 2).and_then(|o| doc.resolve(o).as_f64()).unwrap_or(default_width);
                                for c in first..=last.min(first + 65_535) {
                                    widths.insert(c, v);
                                }
                                i += 3;
                            }
                            None => break,
                        }
                    }
                }
            }
            return Font { two_byte: true, table: Vec::new(), to_unicode, widths, default_width, name };
        }
        // A simple font: the base table, then /Differences.
        let enc = d.get("Encoding").map(|o| doc.resolve(o));
        let base = match &enc {
            Some(Obj::Name(n)) => n.clone(),
            Some(Obj::Dict(e)) => e.get("BaseEncoding").and_then(|o| o.as_name()).unwrap_or("").to_string(),
            _ => String::new(),
        };
        let symbolic = name.contains("Symbol") || name.contains("Dingbats");
        let mut table: Vec<Option<String>> = (0..=255u8)
            .map(|b| {
                let c = match base.as_str() {
                    "MacRomanEncoding" => mac_roman(b),
                    "StandardEncoding" => standard(b),
                    "" if sub == "Type1" && !symbolic => standard(b),
                    _ => win_ansi(b),
                };
                // '?' marks an unused code in the tables, except for the question mark itself.
                (b >= 32 && (c != '?' || b == b'?')).then(|| String::from(c))
            })
            .collect();
        if let Some(Obj::Dict(e)) = &enc {
            if let Some(Obj::Array(diff)) = e.get("Differences").map(|o| doc.resolve(o)) {
                let mut code = 0usize;
                for item in diff {
                    match item {
                        Obj::Int(n) => code = n.clamp(0, 255) as usize,
                        Obj::Name(g) => {
                            if code < 256 {
                                table[code] = glyph_name(&g);
                            }
                            code += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        let first = d.get("FirstChar").and_then(|o| doc.resolve(o).as_i64()).unwrap_or(0).max(0) as u32;
        if let Some(Obj::Array(w)) = d.get("Widths").map(|o| doc.resolve(o)) {
            for (k, v) in w.iter().enumerate() {
                widths.insert(first + k as u32, doc.resolve(v).as_f64().unwrap_or(500.0));
            }
        }
        let default_width = if name.contains("Courier") { 600.0 } else { 500.0 };
        Font { two_byte: false, table, to_unicode, widths, default_width, name }
    }

    /// The codes of a string: (code, text, width in 1/1000 em, is it the single byte 32 = a word space).
    pub fn codes(&self, s: &[u8]) -> Vec<(u32, String, f64, bool)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < s.len() {
            let mut len = if self.two_byte { 2 } else { 1 };
            if let Some(tu) = &self.to_unicode {
                if !self.two_byte && tu.lens.iter().all(|&n| n == 2) && s.len() % 2 == 0 {
                    len = 2;
                }
                // Several code lengths: the shortest one that has a mapping.
                if tu.lens.len() > 1 {
                    for &n in &tu.lens {
                        let n = n as usize;
                        if i + n <= s.len() && tu.map.contains_key(&(n as u8, s[i..i + n].iter().fold(0u32, |a, &b| a << 8 | b as u32))) {
                            len = n;
                            break;
                        }
                    }
                }
            }
            let end = (i + len).min(s.len());
            let code = s[i..end].iter().fold(0u32, |a, &b| a << 8 | b as u32);
            let text = self
                .to_unicode
                .as_ref()
                .and_then(|t| t.map.get(&((end - i) as u8, code)).cloned())
                .or_else(|| if self.two_byte { None } else { self.table.get(code as usize).cloned().flatten() })
                .unwrap_or_else(|| if self.two_byte { String::from("?") } else { String::new() });
            let w = self.widths.get(&code).copied().unwrap_or(if !self.two_byte && code == 32 { self.default_width / 2.0 } else { self.default_width });
            out.push((code, text, w, end - i == 1 && code == 32));
            i = end;
        }
        out
    }
}

// ---- the text of a page ----

/// One glyph placed on the page (points, PDF space: y up), its text and its size.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// Advance in points (for spacing and for drawing).
    pub w: f64,
    pub text: String,
}

type M = [f64; 6];

fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn hypot(a: f64, b: f64) -> f64 {
    let s = a * a + b * b;
    if s <= 0.0 {
        return 0.0;
    }
    // Newton's method (no maths library here).
    let mut x = if s > 1.0 { s / 2.0 } else { 1.0 };
    for _ in 0..30 {
        x = 0.5 * (x + s / x);
    }
    x
}

#[derive(Clone)]
struct TextState {
    ctm: M,
    char_space: f64,
    word_space: f64,
    scale: f64,
    leading: f64,
    rise: f64,
    font: Option<String>,
    size: f64,
}

/// Runs the text operators of page `i`; returns the glyphs (and the forms, `Do` of a `/Form`, are followed too).
pub fn page_glyphs(doc: &Doc, i: usize) -> Vec<Glyph> {
    let Some(page) = doc.pages.get(i) else { return Vec::new() };
    let content = doc.content(i);
    let mut fonts: BTreeMap<String, Font> = BTreeMap::new();
    let mut out = Vec::new();
    run(doc, &content, &page.resources, ID, &mut fonts, &mut out, 0);
    out
}

fn run(doc: &Doc, content: &[u8], res: &Dict, ctm: M, fonts: &mut BTreeMap<String, Font>, out: &mut Vec<Glyph>, depth: usize) {
    if depth > 8 {
        return;
    }
    let font_dict = res.get("Font").map(|f| doc.resolve(f)).and_then(|f| f.as_dict().cloned()).unwrap_or_default();
    let mut gs = TextState { ctm, char_space: 0.0, word_space: 0.0, scale: 1.0, leading: 0.0, rise: 0.0, font: None, size: 12.0 };
    let mut stack: Vec<TextState> = Vec::new();
    let (mut tm, mut tlm) = (ID, ID);
    let mut ops: Vec<Obj> = Vec::new();
    let mut l = Lexer::new(content, 0);
    // The key of a font in the cache: the resource name is not unique across forms, so the object's address is used.
    let font_key = |name: &str| format!("{}:{:?}", name, font_dict.get(name).map(|o| match o {
        Obj::Ref(n, _) => *n as i64,
        _ => -1,
    }));
    let mut guard = 0usize;
    while l.pos < content.len() {
        guard += 1;
        if guard > 5_000_000 {
            break;
        }
        let Some(o) = l.obj(true, 0) else {
            l.pos += 1;
            continue;
        };
        let Obj::Op(op) = o else {
            ops.push(o);
            if ops.len() > 4096 {
                ops.clear();
            }
            continue;
        };
        let num = |k: usize| ops.get(k).and_then(|o| o.as_f64()).unwrap_or(0.0);
        match op.as_str() {
            "q" => stack.push(gs.clone()),
            "Q" => {
                if let Some(s) = stack.pop() {
                    gs = s;
                }
            }
            "cm" if ops.len() >= 6 => gs.ctm = mul(&[num(0), num(1), num(2), num(3), num(4), num(5)], &gs.ctm),
            "BT" => {
                tm = ID;
                tlm = ID;
            }
            "Tc" => gs.char_space = num(0),
            "Tw" => gs.word_space = num(0),
            "Tz" => gs.scale = num(0) / 100.0,
            "TL" => gs.leading = num(0),
            "Ts" => gs.rise = num(0),
            "Tf" => {
                if let Some(Obj::Name(n)) = ops.first() {
                    let key = font_key(n);
                    if !fonts.contains_key(&key) {
                        let f = font_dict.get(n).map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned()).unwrap_or_default();
                        fonts.insert(key.clone(), Font::load(doc, &f));
                    }
                    gs.font = Some(key);
                }
                gs.size = num(1);
            }
            "Td" => {
                tlm = mul(&[1.0, 0.0, 0.0, 1.0, num(0), num(1)], &tlm);
                tm = tlm;
            }
            "TD" => {
                gs.leading = -num(1);
                tlm = mul(&[1.0, 0.0, 0.0, 1.0, num(0), num(1)], &tlm);
                tm = tlm;
            }
            "Tm" if ops.len() >= 6 => {
                tlm = [num(0), num(1), num(2), num(3), num(4), num(5)];
                tm = tlm;
            }
            "T*" => {
                tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading], &tlm);
                tm = tlm;
            }
            "Tj" | "'" | "\"" | "TJ" => {
                if op == "'" || op == "\"" {
                    if op == "\"" {
                        gs.word_space = num(0);
                        gs.char_space = num(1);
                    }
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading], &tlm);
                    tm = tlm;
                }
                let items: Vec<Obj> = match ops.last() {
                    Some(Obj::Array(a)) if op == "TJ" => a.clone(),
                    Some(s @ Obj::Str(_)) => alloc::vec![s.clone()],
                    _ => Vec::new(),
                };
                let Some(font) = gs.font.as_ref().and_then(|k| fonts.get(k)) else {
                    ops.clear();
                    continue;
                };
                for it in items {
                    match it {
                        Obj::Str(s) => {
                            for (_, text, w, space) in font.codes(&s) {
                                let trm = mul(&[gs.size * gs.scale, 0.0, 0.0, gs.size, 0.0, gs.rise], &mul(&tm, &gs.ctm));
                                let size = hypot(trm[2], trm[3]);
                                let adv = (w / 1000.0 * gs.size + gs.char_space + if space { gs.word_space } else { 0.0 }) * gs.scale;
                                let scale_x = hypot(tm[0] * gs.ctm[0] + tm[1] * gs.ctm[2], tm[0] * gs.ctm[1] + tm[1] * gs.ctm[3]);
                                if !text.is_empty() && size > 0.1 {
                                    out.push(Glyph { x: trm[4], y: trm[5], size, w: w / 1000.0 * gs.size * gs.scale * scale_x, text });
                                }
                                tm = mul(&[1.0, 0.0, 0.0, 1.0, adv, 0.0], &tm);
                            }
                        }
                        other => {
                            if let Some(k) = other.as_f64() {
                                tm = mul(&[1.0, 0.0, 0.0, 1.0, -k / 1000.0 * gs.size * gs.scale, 0.0], &tm);
                            }
                        }
                    }
                }
            }
            "Do" => {
                if let Some(Obj::Name(n)) = ops.first() {
                    let xo = res.get("XObject").map(|x| doc.resolve(x)).and_then(|x| x.as_dict().cloned()).unwrap_or_default();
                    if let Some(Obj::Stream(d, raw)) = xo.get(n).map(|o| doc.resolve(o)) {
                        if d.get("Subtype").and_then(|s| s.as_name()) == Some("Form") {
                            if let Ok(data) = doc.decode(&d, &raw) {
                                let m = match d.get("Matrix").map(|m| doc.resolve(m)) {
                                    Some(Obj::Array(a)) if a.len() == 6 => {
                                        let v: Vec<f64> = a.iter().map(|o| o.as_f64().unwrap_or(0.0)).collect();
                                        [v[0], v[1], v[2], v[3], v[4], v[5]]
                                    }
                                    _ => ID,
                                };
                                let r = d.get("Resources").map(|r| doc.resolve(r)).and_then(|r| r.as_dict().cloned()).unwrap_or_else(|| res.clone());
                                run(doc, &data, &r, mul(&m, &gs.ctm), fonts, out, depth + 1);
                            }
                        }
                    }
                }
            }
            "BI" => {
                // An inline image: skip its data up to "EI".
                if let Some(id) = find(content, b"ID", l.pos) {
                    let mut p = id + 2;
                    while let Some(e) = find(content, b"EI", p) {
                        let before = e == 0 || is_white(content[e - 1]);
                        let after = content.get(e + 2).is_none_or(|c| is_white(*c));
                        if before && after {
                            l.pos = e + 2;
                            break;
                        }
                        p = e + 2;
                    }
                }
            }
            _ => {}
        }
        ops.clear();
    }
}

/// The page as lines of text: the glyphs grouped by their baseline (top to bottom) and ordered left to right, with a
/// space where the gap between two glyphs is wide.
pub fn page_lines(glyphs: &[Glyph]) -> Vec<String> {
    let mut g: Vec<&Glyph> = glyphs.iter().collect();
    g.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(core::cmp::Ordering::Equal));
    let mut lines: Vec<Vec<&Glyph>> = Vec::new();
    for x in g {
        match lines.last_mut() {
            Some(line) if (line[0].y - x.y).abs() <= line[0].size.min(x.size) * 0.4 => line.push(x),
            _ => lines.push(alloc::vec![x]),
        }
    }
    let mut out = Vec::new();
    for mut line in lines {
        line.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(core::cmp::Ordering::Equal));
        let mut s = String::new();
        let mut end: Option<f64> = None;
        for x in line {
            if let Some(e) = end {
                if x.x - e > x.size * 0.2 && !s.ends_with(' ') && x.text != " " {
                    s.push(' ');
                }
            }
            if !(x.text == " " && (s.is_empty() || s.ends_with(' '))) {
                s.push_str(&x.text);
            }
            end = Some(x.x + x.w);
        }
        let t = s.trim_end().to_string();
        if !t.is_empty() {
            out.push(t);
        }
    }
    out
}
