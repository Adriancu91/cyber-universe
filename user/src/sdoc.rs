//! P6-TUF-121 (laborator L1): the office suite's document file, `.sdoc` (JSON, `format: "suite-doc"`), opened and saved
//! by Documente without losing anything. The whole JSON tree is kept as read; only the blocks the window can edit
//! (paragraphs and headings whose text has no mark other than bold) become editable paragraphs, everything else is a
//! fixed block shown with its text and written back exactly as it came. A block the person did not change is written
//! back as the very node it was. Written from the format description in the hub (`suita-os/formate/docs.md`, by the
//! `suita-os` agent); no code from the suite. Included with `#[path]` next to `doc.rs`; it needs `alloc` and
//! `cyber_json`.

use crate::doc::{Kind, Para};
use alloc::string::String;
use alloc::vec::Vec;
use cyber_json::Value;

/// Where a paragraph of the window came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// An editable block: its place in the document's blocks and the paragraph as it was opened.
    Kept(usize, Para),
    /// A block the window does not edit: its place; written back unchanged.
    Fixed(usize),
    /// A paragraph the person added.
    New,
}

/// An opened `.sdoc`: the whole file as read.
pub struct Sdoc {
    root: Value,
}

/// Why a file is not a suite document (the format's §10 point 1).
pub fn refusal(e: &Refused) -> &'static str {
    match e {
        Refused::NotJson => "nu e un document al suitei (JSON gresit)",
        Refused::OtherFormat => "nu e un document al suitei (format nu e \"suite-doc\")",
        Refused::NoDoc => "nu e un document al suitei (lipseste continutul \"doc\")",
    }
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    NotJson,
    OtherFormat,
    NoDoc,
}

/// The suite's own name for a block, shown in front of a fixed block's text.
fn label(kind: &str) -> &str {
    match kind {
        "paragraph" | "heading" => "",
        "blockquote" => "citat",
        "bulletList" => "lista",
        "orderedList" => "lista numerotata",
        "codeBlock" => "cod",
        "horizontalRule" => "linie",
        "pageBreak" => "pagina noua",
        "columnBreak" => "coloana noua",
        "sectionBreak" => "sectiune noua",
        "table" => "tabel",
        "image" => "poza",
        "textBox" => "caseta",
        "tableOfContents" => "cuprins",
        "tableOfFigures" => "tabelul figurilor",
        "docIndex" => "index",
        "docAuthorities" => "tabelul autoritatilor",
        "bibliography" => "bibliografie",
        _ => "necunoscut",
    }
}

fn kind_of(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn attr<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node.get("attrs").and_then(|a| a.get(key))
}

/// All the text under a node, words of neighbouring blocks kept apart by a space (for a fixed block's preview).
fn text_under(node: &Value, out: &mut String, depth: usize) {
    if depth > cyber_json::MAX_DEPTH {
        return;
    }
    if let Some(t) = node.get("text").and_then(Value::as_str) {
        out.push_str(t);
    }
    if matches!(kind_of(node), "hardBreak" | "tabChar") && !out.ends_with(' ') {
        out.push(' ');
    }
    if let Some(items) = node.get("content").and_then(Value::as_array) {
        for item in items {
            let before = out.len();
            text_under(item, out, depth + 1);
            let block = !matches!(kind_of(item), "text" | "hardBreak" | "tabChar");
            if block && out.len() > before && !out.ends_with(' ') {
                out.push(' ');
            }
        }
    }
}

/// An editable paragraph from a block, or None when the window would lose something by editing it.
fn editable(node: &Value) -> Option<Para> {
    let kind = match kind_of(node) {
        "heading" => match attr(node, "level").and_then(Value::as_i64) {
            Some(n) if n >= 2 => Kind::Subtitle,
            _ => Kind::Title,
        },
        "paragraph" => match attr(node, "pstyle").and_then(Value::as_str) {
            Some("title") => Kind::Title,
            Some("subtitle") => Kind::Subtitle,
            Some(_) => return None, // a caption or a style the window has no look for
            None => Kind::Text,
        },
        _ => return None,
    };
    let mut p = Para::new(kind);
    for item in node.get("content").and_then(Value::as_array).unwrap_or(&[]) {
        if kind_of(item) != "text" {
            return None;
        }
        let text = item.get("text").and_then(Value::as_str)?;
        if text.is_empty() {
            return None; // the format forbids it; kept as it was
        }
        let mut bold = false;
        if let Some(marks) = item.get("marks") {
            for m in marks.as_array()? {
                // only a bare bold mark; anything else (or bold with attributes) would be lost by an edit
                if kind_of(m) != "bold" || m.get("attrs").is_some() || matches!(m, Value::Object(o) if o.len() != 1) {
                    return None;
                }
                bold = true;
            }
        }
        // a text node with other keys than type / text / marks would lose them
        if let Value::Object(o) = item {
            if o.iter().any(|(k, _)| !matches!(k.as_str(), "type" | "text" | "marks")) {
                return None;
            }
        }
        for c in text.chars() {
            p.text.push(c);
            p.bold.push(bold);
        }
    }
    Some(p)
}

impl Sdoc {
    /// Reads a file: the document and the paragraphs for the window, each with where it came from.
    pub fn open(bytes: &[u8]) -> Result<(Sdoc, Vec<(Para, Origin)>), Refused> {
        let text = core::str::from_utf8(bytes).map_err(|_| Refused::NotJson)?;
        let root = cyber_json::parse(text).map_err(|_| Refused::NotJson)?;
        if root.get("format").and_then(Value::as_str) != Some("suite-doc") {
            return Err(if matches!(root, Value::Object(_)) { Refused::OtherFormat } else { Refused::NotJson });
        }
        let content = root.get("content").ok_or(Refused::NoDoc)?;
        if kind_of(content) != "doc" {
            return Err(Refused::NoDoc);
        }
        let mut paras = Vec::new();
        for (i, node) in content.get("content").and_then(Value::as_array).unwrap_or(&[]).iter().enumerate() {
            match editable(node) {
                Some(p) => paras.push((p.clone(), Origin::Kept(i, p))),
                None => {
                    let mut shown = String::new();
                    let name = label(kind_of(node));
                    if !name.is_empty() {
                        shown.push('[');
                        shown.push_str(name);
                        shown.push_str("] ");
                    }
                    text_under(node, &mut shown, 0);
                    let mut p = Para::new(Kind::Text);
                    for c in shown.trim_end().chars() {
                        p.text.push(c);
                        p.bold.push(false);
                    }
                    paras.push((p, Origin::Fixed(i)));
                }
            }
        }
        Ok((Sdoc { root }, paras))
    }

    fn blocks(&self) -> &[Value] {
        self.root.get("content").and_then(|c| c.get("content")).and_then(Value::as_array).unwrap_or(&[])
    }

    /// The file for the window's paragraphs: unchanged blocks as they were read, changed and new ones rebuilt, the
    /// rest of the file (page, unknown fields, `updatedAt`) untouched.
    pub fn save(&self, paras: &[(Para, Origin)]) -> String {
        let old = self.blocks();
        let mut blocks = Vec::new();
        for (p, origin) in paras {
            match origin {
                Origin::Fixed(i) => blocks.push(old[*i].clone()),
                Origin::Kept(i, was) if was == p => blocks.push(old[*i].clone()),
                Origin::Kept(i, _) => blocks.push(rebuild(Some(&old[*i]), p)),
                Origin::New => blocks.push(rebuild(None, p)),
            }
        }
        if blocks.is_empty() {
            blocks.push(Value::object([("type", Value::str("paragraph"))]));
        }
        let mut root = self.root.clone();
        if let Value::Object(top) = &mut root {
            for (k, v) in top.iter_mut() {
                if k == "content" {
                    if let Value::Object(doc) = v {
                        match doc.iter_mut().find(|(k, _)| k == "content") {
                            Some((_, list)) => *list = Value::Array(blocks.clone()),
                            None => doc.push((String::from("content"), Value::Array(blocks.clone()))),
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        root.write_to(&mut out);
        out
    }
}

/// A block for an edited or new paragraph. An edited one keeps its node's attributes; only what the window shows
/// (the kind, the letters, bold) is written anew.
fn rebuild(old: Option<&Value>, p: &Para) -> Value {
    let was_heading = old.map(kind_of) == Some("heading");
    let old_level = old.and_then(|n| attr(n, "level")).and_then(Value::as_i64).unwrap_or(1);
    let (kind, level, pstyle) = match p.kind {
        Kind::Title if was_heading => ("heading", Some(1), None),
        Kind::Subtitle if was_heading => ("heading", Some(if old_level >= 2 { old_level } else { 2 }), None),
        Kind::Title => ("paragraph", None, Some("title")),
        Kind::Subtitle => ("paragraph", None, Some("subtitle")),
        _ => ("paragraph", None, None),
    };
    // the old attributes, without the ones that say the kind
    let mut attrs: Vec<(String, Value)> = match old.and_then(|n| n.get("attrs")) {
        Some(Value::Object(a)) => a.iter().filter(|(k, _)| k != "level" && k != "pstyle").cloned().collect(),
        _ => Vec::new(),
    };
    if let Some(n) = level {
        attrs.insert(0, (String::from("level"), Value::int(n)));
    }
    if let Some(s) = pstyle {
        attrs.insert(0, (String::from("pstyle"), Value::str(s)));
    }
    // the letters, in runs of the same boldness
    let mut content = Vec::new();
    let mut i = 0;
    while i < p.text.len() {
        let b = p.bold[i];
        let mut run = String::new();
        while i < p.text.len() && p.bold[i] == b {
            run.push(p.text[i]);
            i += 1;
        }
        let mut node = alloc::vec![(String::from("type"), Value::str("text")), (String::from("text"), Value::String(run))];
        if b {
            node.push((String::from("marks"), Value::Array(alloc::vec![Value::object([("type", Value::str("bold"))])])));
        }
        content.push(Value::Object(node));
    }
    let mut node = alloc::vec![(String::from("type"), Value::str(kind))];
    if !attrs.is_empty() {
        node.push((String::from("attrs"), Value::Object(attrs)));
    }
    if !content.is_empty() {
        node.push((String::from("content"), Value::Array(content)));
    }
    Value::Object(node)
}

/// The round trip of the format's §10 point 16, as the test runs it: open, save with no change, read back; the same
/// JSON tree as the file (key order and spacing aside), and how many blocks were editable / fixed.
pub fn round_trip(bytes: &[u8]) -> Result<(bool, usize, usize), Refused> {
    let (doc, paras) = Sdoc::open(bytes)?;
    let saved = doc.save(&paras);
    let again = cyber_json::parse(&saved).map_err(|_| Refused::NotJson)?;
    let kept = paras.iter().filter(|(_, o)| matches!(o, Origin::Kept(..))).count();
    Ok((same(&doc.root, &again), kept, paras.len() - kept))
}

/// Two JSON trees with the same content; objects compared by key, whatever the order.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && same(v, v2)))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w)),
        _ => a == b,
    }
}

/// What differs between two documents: their block counts, the places of the blocks that differ, and whether
/// everything outside the blocks (page, unknown fields, `updatedAt`) is the same.
pub fn differences(a: &Sdoc, b: &Sdoc) -> (usize, usize, Vec<usize>, bool) {
    let (x, y) = (a.blocks(), b.blocks());
    let differ = (0..x.len().max(y.len())).filter(|&i| match (x.get(i), y.get(i)) {
        (Some(v), Some(w)) => !same(v, w),
        _ => true,
    });
    let outside = |r: &Value| -> Value {
        match r {
            Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| k != "content").cloned().collect()),
            v => v.clone(),
        }
    };
    (x.len(), y.len(), differ.collect(), same(&outside(&a.root), &outside(&b.root)))
}
