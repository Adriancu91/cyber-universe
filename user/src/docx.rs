//! P6-TUF-123 (laborator L1): a Word document (`.docx`, Office Open XML, ECMA-376) opened and saved by Documente
//! without losing anything. Every part of the package is kept as read; in `word/document.xml` only the body's
//! paragraphs whose runs hold nothing but text (and bold) become editable, every other block (tables, sections,
//! content controls, paragraphs with fields, tabs, pictures, links, other run properties...) is a fixed block shown
//! with its text and written back byte for byte. An untouched paragraph is written back as the very bytes it was.
//! Written from the public ECMA-376 part 1 description of WordprocessingML; no code from any office program.
//! Included with `#[path]` next to `doc.rs`, `sdoc.rs` (for `Origin`), `png.rs` and `arhiva.rs`.

use crate::arhiva;
use crate::doc::{Kind, Para};
use crate::sdoc::Origin;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const BODY: &str = "word/document.xml";

/// An opened `.docx`: every part (name, bytes), and the body of `word/document.xml` cut into blocks.
pub struct Docx {
    parts: Vec<(String, Option<Vec<u8>>)>,
    /// document.xml before the first block, the blocks (raw XML), and after the last one (`w:sectPr`, `</w:body>`...).
    head: String,
    blocks: Vec<String>,
    tail: String,
}

/// The end of the element starting at `s[0]` (`<name ...>` ... `</name>` or `<name .../>`), counting nested tags.
fn element_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let close = i + s[i..].find('>')?;
        let tag = &s[i..=close];
        if tag.starts_with("<?") || tag.starts_with("<!") {
            // a processing instruction or comment inside the body: skip it whole
            if tag.starts_with("<!--") {
                let end = i + s[i..].find("-->")? + 3;
                i = end;
                if depth == 0 {
                    return Some(end);
                }
                continue;
            }
        } else if tag.starts_with("</") {
            depth = depth.checked_sub(1)?;
        } else if !tag.ends_with("/>") {
            depth += 1;
        }
        i = close + 1;
        if depth == 0 {
            return Some(i);
        }
    }
    None
}

/// The local name of a tag (`<w:p w:rsidR="1">` -> `w:p`).
fn tag_name(tag: &str) -> &str {
    let t = tag.trim_start_matches("</").trim_start_matches('<');
    let end = t.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(t.len());
    &t[..end]
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(';') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let ent = &rest[i + 1..i + j];
        let c = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[i..=i + j]),
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// The child elements of an element's inside (text between them must be blank).
fn children(inner: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut rest = inner.trim_start();
    while !rest.is_empty() {
        if !rest.starts_with('<') {
            return None;
        }
        let end = element_end(rest)?;
        out.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    Some(out)
}

/// The inside of an element (between its opening and closing tag); "" for `<x/>`.
fn inside(el: &str) -> &str {
    let open = el.find('>').map(|i| i + 1).unwrap_or(el.len());
    if el[..open].ends_with("/>") {
        return "";
    }
    let close = el.rfind("</").unwrap_or(el.len());
    &el[open..close.max(open)]
}

/// The paragraph style's value, from a `w:pPr`.
fn style_of(ppr: &str) -> Option<String> {
    let i = ppr.find("<w:pStyle")?;
    let tag = &ppr[i..i + ppr[i..].find('>')?];
    let v = tag.find("w:val=\"")? + 7;
    Some(String::from(&tag[v..v + tag[v..].find('"')?]))
}

fn kind_for(style: Option<&str>) -> Option<Kind> {
    match style {
        None => Some(Kind::Text),
        Some(s) => {
            let l = s.to_ascii_lowercase();
            if l == "title" || l == "titlu" || l == "heading1" || l == "titlu1" {
                Some(Kind::Title)
            } else if l == "subtitle" || l == "subtitlu" || l.starts_with("heading") || l.starts_with("titlu") {
                Some(Kind::Subtitle)
            } else if l == "normal" {
                Some(Kind::Text)
            } else {
                None // a style the window has no look for: kept fixed
            }
        }
    }
}

/// Is a run property bold (`<w:b/>`, `<w:bCs/>`, with or without spaces, or `w:val="true"/"1"/"on"`)?
fn is_bold(prop: &str) -> bool {
    let t: String = prop.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(t.as_str(), "<w:b/>" | "<w:bCs/>" | "<w:bw:val=\"true\"/>" | "<w:bw:val=\"1\"/>" | "<w:bw:val=\"on\"/>")
}

/// A paragraph's parts that an edit keeps: its `w:pPr` (verbatim) and the run properties shared by all its runs
/// (without bold).
struct Shape {
    ppr: String,
    rpr: String,
}

/// An editable paragraph from a `w:p`, or None when editing it could lose something: every child is a `w:pPr`,
/// a `w:proofErr` or a run with one `w:t`; all runs have the same properties apart from bold.
fn editable(p: &str) -> Option<(Para, Shape)> {
    if tag_name(p) != "w:p" {
        return None;
    }
    let mut para = Para::new(Kind::Text);
    let mut shape = Shape { ppr: String::new(), rpr: String::new() };
    let mut base: Option<String> = None;
    for child in children(inside(p))? {
        match tag_name(child) {
            "w:pPr" => {
                para.kind = kind_for(style_of(child).as_deref()).unwrap_or(Kind::Text);
                shape.ppr = String::from(child);
            }
            "w:proofErr" => {}
            "w:r" => {
                let mut bold = false;
                let mut text = None;
                let mut props = String::new();
                for rc in children(inside(child))? {
                    match tag_name(rc) {
                        "w:rPr" => {
                            for prop in children(inside(rc))? {
                                if is_bold(prop) {
                                    bold = true;
                                } else {
                                    props.push_str(prop);
                                }
                            }
                        }
                        "w:t" if text.is_none() => text = Some(unescape(inside(rc))),
                        "w:lastRenderedPageBreak" => {}
                        _ => return None,
                    }
                }
                match &base {
                    None => base = Some(props),
                    Some(b) if *b == props => {}
                    Some(_) => return None, // runs that differ in more than bold
                }
                for c in text.unwrap_or_default().chars() {
                    para.text.push(c);
                    para.bold.push(bold);
                }
            }
            _ => return None,
        }
    }
    shape.rpr = base.unwrap_or_default();
    Some((para, shape))
}

/// The text under a block, for a fixed block's preview: `w:t` contents, a space at tabs, breaks and paragraph ends.
fn text_under(block: &str) -> String {
    let mut out = String::new();
    let mut rest = block;
    while let Some(i) = rest.find('<') {
        let Some(j) = rest[i..].find('>') else { break };
        let tag = &rest[i..i + j + 1];
        let name = tag_name(tag);
        if name == "w:t" && !tag.ends_with("/>") {
            let after = &rest[i + j + 1..];
            if let Some(k) = after.find("</w:t>") {
                out.push_str(&unescape(&after[..k]));
                rest = &after[k + 6..];
                continue;
            }
        }
        if matches!(name, "w:tab" | "w:br" | "w:cr") || tag == "</w:p>" || tag == "</w:tc>" {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        }
        rest = &rest[i + j + 1..];
    }
    String::from(out.trim_end())
}

fn label(block: &str) -> &'static str {
    match tag_name(block) {
        "w:p" => "",
        "w:tbl" => "[tabel] ",
        "w:sdt" => "[camp] ",
        "w:bookmarkStart" | "w:bookmarkEnd" => "[semn de carte] ",
        _ => "[bloc] ",
    }
}

impl Docx {
    pub fn open(bytes: &[u8]) -> Result<(Docx, Vec<(Para, Origin)>), String> {
        if !arhiva::is_zip(bytes) {
            return Err(String::from("nu e un document .docx (nu e o arhiva ZIP)"));
        }
        let (items, _) = arhiva::read(bytes, true)?;
        let mut parts = Vec::new();
        let mut xml = None;
        for (l, data) in items {
            if l.name == BODY {
                xml = data.clone();
            }
            parts.push((l.name, if l.dir { None } else { data }));
        }
        let xml = xml.ok_or_else(|| String::from("nu e un document .docx (lipseste word/document.xml)"))?;
        let xml = String::from_utf8(xml).map_err(|_| String::from("word/document.xml nu e UTF-8"))?;
        let body_open = xml.find("<w:body").ok_or("word/document.xml fara <w:body>")?;
        let start = body_open + xml[body_open..].find('>').ok_or("<w:body> neterminat")? + 1;
        let body_end = xml.rfind("</w:body>").ok_or("word/document.xml fara </w:body>")?;
        // The blocks up to the section properties (the last child, kept in the tail).
        let mut blocks = Vec::new();
        let mut at = start;
        loop {
            let ws = xml[at..body_end].len() - xml[at..body_end].trim_start().len();
            let here = at + ws;
            if here >= body_end || xml[here..].starts_with("<w:sectPr") {
                break;
            }
            let end = here + element_end(&xml[here..body_end]).ok_or("un bloc din document nu se termina")?;
            blocks.push(String::from(&xml[at..end])); // the blank before a block stays with it
            at = end;
        }
        let head = String::from(&xml[..start]);
        let tail = String::from(&xml[at..]);
        let mut paras = Vec::new();
        for (i, b) in blocks.iter().enumerate() {
            match editable(b.trim_start()) {
                Some((p, _)) => paras.push((p.clone(), Origin::Kept(i, p))),
                None => {
                    let mut p = Para::new(Kind::Text);
                    for c in label(b.trim_start()).chars().chain(text_under(b).chars()) {
                        p.text.push(c);
                        p.bold.push(false);
                    }
                    paras.push((p, Origin::Fixed(i)));
                }
            }
        }
        Ok((Docx { parts, head, blocks, tail }, paras))
    }

    /// `word/document.xml` for the window's paragraphs.
    fn body(&self, paras: &[(Para, Origin)]) -> String {
        let mut out = self.head.clone();
        for (p, origin) in paras {
            match origin {
                Origin::Fixed(i) => out.push_str(&self.blocks[*i]),
                Origin::Kept(i, was) if was == p => out.push_str(&self.blocks[*i]),
                Origin::Kept(i, _) => out.push_str(&rebuild(Some(&self.blocks[*i]), p)),
                Origin::New => out.push_str(&rebuild(None, p)),
            }
        }
        out.push_str(&self.tail);
        out
    }

    /// The whole package again: every part as read, `word/document.xml` from the paragraphs, the same order.
    pub fn save(&self, paras: &[(Para, Origin)]) -> Result<Vec<u8>, String> {
        let body = self.body(paras);
        let items: Vec<arhiva::Item> = self
            .parts
            .iter()
            .map(|(name, data)| arhiva::Item {
                name: name.clone(),
                data: if name == BODY { Some(body.clone().into_bytes()) } else { data.clone() },
            })
            .collect();
        arhiva::zip_make(&items)
    }
}

/// A `w:p` for an edited or new paragraph: the old opening tag (its ids) and paragraph properties kept (the style
/// changed only when the kind changed), the old run properties on every run, bold added where the letters are bold.
fn rebuild(old: Option<&str>, p: &Para) -> String {
    let (lead, open, shape, old_kind) = match old {
        Some(b) => {
            let t = b.trim_start();
            let lead = &b[..b.len() - t.len()];
            let tag = &t[..t.find('>').map(|i| i + 1).unwrap_or(0)];
            let (was, shape) = editable(t).unwrap_or((Para::new(Kind::Text), Shape { ppr: String::new(), rpr: String::new() }));
            (String::from(lead), String::from(tag.trim_end_matches("/>").trim_end_matches('>')), shape, Some(was.kind))
        }
        None => (String::new(), String::from("<w:p"), Shape { ppr: String::new(), rpr: String::new() }, None),
    };
    let mut out = format!("{}{}>", lead, open);
    if old_kind == Some(p.kind) {
        out.push_str(&shape.ppr);
    } else {
        let style = match p.kind {
            Kind::Title => Some("Title"),
            Kind::Subtitle => Some("Heading2"),
            _ => None,
        };
        // the old properties without their style, the new style first (its place in the schema)
        let mut rest = String::new();
        for c in children(inside(&shape.ppr)).unwrap_or_default() {
            if tag_name(c) != "w:pStyle" {
                rest.push_str(c);
            }
        }
        if style.is_some() || !rest.is_empty() {
            out.push_str("<w:pPr>");
            if let Some(st) = style {
                out.push_str(&format!("<w:pStyle w:val=\"{}\"/>", st));
            }
            out.push_str(&rest);
            out.push_str("</w:pPr>");
        }
    }
    let mut i = 0;
    while i < p.text.len() {
        let b = p.bold[i];
        let mut run = String::new();
        while i < p.text.len() && p.bold[i] == b {
            run.push(p.text[i]);
            i += 1;
        }
        out.push_str("<w:r>");
        if b || !shape.rpr.is_empty() {
            out.push_str("<w:rPr>");
            out.push_str(&shape.rpr);
            if b {
                out.push_str("<w:b/><w:bCs/>");
            }
            out.push_str("</w:rPr>");
        }
        out.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t></w:r>", escape(&run)));
    }
    out.push_str("</w:p>");
    out
}

/// Open, save with no change, read back: every part the same bytes (the package itself may be compressed
/// differently), and how many blocks were editable / fixed.
pub fn round_trip(bytes: &[u8]) -> Result<(bool, usize, usize), String> {
    let (doc, paras) = Docx::open(bytes)?;
    let saved = doc.save(&paras)?;
    let (a, _) = arhiva::read(bytes, true)?;
    let (b, _) = arhiva::read(&saved, true)?;
    let same = a.len() == b.len() && a.iter().zip(&b).all(|((l1, d1), (l2, d2))| l1.name == l2.name && d1 == d2);
    let kept = paras.iter().filter(|(_, o)| matches!(o, Origin::Kept(..))).count();
    Ok((same, kept, paras.len() - kept))
}

/// The parts that differ between two packages, and within `word/document.xml` the body blocks that differ.
pub fn differences(a: &[u8], b: &[u8]) -> Result<(Vec<String>, Vec<usize>), String> {
    let (x, _) = arhiva::read(a, true)?;
    let (y, _) = arhiva::read(b, true)?;
    let mut parts = Vec::new();
    for (l, d) in &x {
        match y.iter().find(|(m, _)| m.name == l.name) {
            Some((_, e)) if e == d => {}
            _ => parts.push(l.name.clone()),
        }
    }
    for (m, _) in &y {
        if !x.iter().any(|(l, _)| l.name == m.name) {
            parts.push(m.name.clone());
        }
    }
    let (d1, _) = Docx::open(a)?;
    let (d2, _) = Docx::open(b)?;
    let n = d1.blocks.len().max(d2.blocks.len());
    let blocks = (0..n).filter(|&i| d1.blocks.get(i) != d2.blocks.get(i)).collect();
    if d1.head != d2.head || d1.tail != d2.tail {
        parts.push(String::from("word/document.xml (in afara blocurilor)"));
    }
    Ok((parts, blocks))
}
