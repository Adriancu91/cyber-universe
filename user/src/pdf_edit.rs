//! P6-TUF-124 (laborator L2): the annotations and the form of a PDF, read and changed without loss.
//! - Read: each page's annotations (notes, highlights, links, free text, form widgets...) with their place and text;
//!   the form's fields (AcroForm: text, check boxes / radio buttons, lists) with their full names and values.
//! - Changed by an *incremental update* (ISO 32000-1, 7.5.6): the original bytes stay exactly as they are and the
//!   changed or new objects, a new cross-reference section and a trailer pointing back (/Prev) are appended. Signed
//!   files therefore keep their signature over the original part, and any older reader sees the newest version.
//!   When the file's newest cross-reference is a stream (PDF 1.5) the update writes a stream too (uncompressed).
//! - A filled text field loses its old appearance (/AP) and the form gets /NeedAppearances true, so a viewer draws the
//!   new value; a check box gets /V and /AS set to its "on" name or /Off.
//! Format: ISO 32000-1 (PDF 1.7), 7.5.6 (updates), 12.5 (annotations), 12.7 (forms); our own code.
//! Included with `#[path]` next to `pdf.rs` and `png.rs`.

use crate::pdf::{Dict, Doc, Obj, text_string};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// One annotation of a page.
#[derive(Clone, Debug)]
pub struct Annot {
    pub num: Option<u32>,
    pub kind: String,
    /// x0, y0, x1, y1 in the page's points.
    pub rect: [f64; 4],
    pub contents: String,
    pub author: String,
    /// For a form widget: the field's full name.
    pub field: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Check,
    Radio,
    Push,
    Choice,
    Signature,
    Other,
}

/// One terminal field of the form.
#[derive(Clone, Debug)]
pub struct Field {
    /// The object holding /V.
    pub num: u32,
    pub name: String,
    pub kind: FieldKind,
    pub value: String,
    /// For check boxes / radio buttons: the "on" state names of its widgets; for lists: the options.
    pub options: Vec<String>,
    /// The widgets: (object number, page index, rect).
    pub widgets: Vec<(u32, Option<usize>, [f64; 4])>,
    pub read_only: bool,
}

fn rect_of(doc: &Doc, o: Option<&Obj>) -> [f64; 4] {
    let a = o.map(|o| doc.resolve(o)).and_then(|o| o.as_array().cloned()).unwrap_or_default();
    let v: Vec<f64> = a.iter().map(|x| doc.resolve(x).as_f64().unwrap_or(0.0)).collect();
    if v.len() == 4 {
        [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])]
    } else {
        [0.0; 4]
    }
}

fn string_of(doc: &Doc, o: Option<&Obj>) -> String {
    match o.map(|o| doc.resolve(o)) {
        Some(Obj::Str(s)) => text_string(&s),
        Some(Obj::Name(n)) => n,
        _ => String::new(),
    }
}

/// The page index of each page object number.
fn page_index(doc: &Doc) -> BTreeMap<u32, usize> {
    doc.pages.iter().enumerate().filter_map(|(i, p)| p.num.map(|n| (n, i))).collect()
}

/// The annotations of page `i`.
pub fn annotations(doc: &Doc, i: usize) -> Vec<Annot> {
    let Some(page) = doc.pages.get(i) else { return Vec::new() };
    let list = page.dict.get("Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    let names = field_names(doc);
    let mut out = Vec::new();
    for a in list.iter().take(10_000) {
        let num = if let Obj::Ref(n, _) = a { Some(*n) } else { None };
        let Some(d) = doc.resolve(a).as_dict().cloned() else { continue };
        let kind = d.get("Subtype").and_then(|s| s.as_name()).unwrap_or("?").into();
        let mut contents = string_of(doc, d.get("Contents"));
        // A link: its address, if it has one.
        if contents.is_empty() {
            if let Some(Obj::Dict(act)) = d.get("A").map(|x| doc.resolve(x)) {
                contents = string_of(doc, act.get("URI"));
            }
        }
        out.push(Annot {
            num,
            kind,
            rect: rect_of(doc, d.get("Rect")),
            contents,
            author: string_of(doc, d.get("T")).chars().take(80).collect(),
            field: num.and_then(|n| names.get(&n).cloned()),
        });
    }
    out
}

/// Widget object number -> field full name.
fn field_names(doc: &Doc) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    for f in fields(doc) {
        for (w, _, _) in &f.widgets {
            out.insert(*w, f.name.clone());
        }
    }
    out
}

/// The form's terminal fields, in the order of the form.
pub fn fields(doc: &Doc) -> Vec<Field> {
    let Some(root) = doc.root() else { return Vec::new() };
    let Some(form) = root.get("AcroForm").map(|f| doc.resolve(f)).and_then(|f| f.as_dict().cloned()) else { return Vec::new() };
    let top = form.get("Fields").map(|f| doc.resolve(f)).and_then(|f| f.as_array().cloned()).unwrap_or_default();
    let pages = page_index(doc);
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for f in &top {
        walk(doc, f, "", None, 0, &pages, &mut out, &mut seen);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn walk(doc: &Doc, node: &Obj, parent: &str, inherited: Option<(Option<String>, i64)>, depth: usize, pages: &BTreeMap<u32, usize>,
        out: &mut Vec<Field>, seen: &mut Vec<u32>) {
    let Obj::Ref(num, _) = node else { return };
    if depth > 16 || seen.contains(num) || out.len() > 5000 {
        return;
    }
    seen.push(*num);
    let Some(d) = doc.resolve(node).as_dict().cloned() else { return };
    let part = string_of(doc, d.get("T"));
    let name = match (parent.is_empty(), part.is_empty()) {
        (_, true) => String::from(parent),
        (true, false) => part.clone(),
        (false, false) => format!("{}.{}", parent, part),
    };
    let ft = d.get("FT").and_then(|f| f.as_name()).map(String::from).or(inherited.as_ref().and_then(|i| i.0.clone()));
    let flags = d.get("Ff").and_then(|f| doc.resolve(f).as_i64()).unwrap_or(inherited.as_ref().map(|i| i.1).unwrap_or(0));
    let kids = d.get("Kids").map(|k| doc.resolve(k)).and_then(|k| k.as_array().cloned()).unwrap_or_default();
    // Kids with a /T are fields of their own; kids without are this field's widgets.
    let field_kids: Vec<&Obj> = kids.iter().filter(|k| doc.resolve(k).as_dict().is_some_and(|kd| kd.get("T").is_some())).collect();
    if !field_kids.is_empty() {
        for k in field_kids {
            walk(doc, k, &name, Some((ft.clone(), flags)), depth + 1, pages, out, seen);
        }
        return;
    }
    let widget_of = |n: u32, w: &Dict| -> (u32, Option<usize>, [f64; 4]) {
        let page = match w.get("P") {
            Some(Obj::Ref(p, _)) => pages.get(p).copied(),
            _ => None,
        };
        (n, page, rect_of(doc, w.get("Rect")))
    };
    let mut widgets = Vec::new();
    let mut on_states = Vec::new();
    let mut collect_states = |w: &Dict| {
        if let Some(n) = w.get("AP").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().cloned()).and_then(|a| a.get("N").map(|n| doc.resolve(n))) {
            if let Some(nd) = n.as_dict() {
                for (k, _) in &nd.0 {
                    if k != "Off" && !on_states.contains(k) {
                        on_states.push(k.clone());
                    }
                }
            }
        }
    };
    if kids.is_empty() {
        widgets.push(widget_of(*num, &d));
        collect_states(&d);
    } else {
        for k in &kids {
            if let (Obj::Ref(kn, _), Some(kd)) = (k, doc.resolve(k).as_dict().cloned()) {
                widgets.push(widget_of(*kn, &kd));
                collect_states(&kd);
            }
        }
    }
    let kind = match ft.as_deref() {
        Some("Tx") => FieldKind::Text,
        Some("Btn") if flags & (1 << 16) != 0 => FieldKind::Push,
        Some("Btn") if flags & (1 << 15) != 0 => FieldKind::Radio,
        Some("Btn") => FieldKind::Check,
        Some("Ch") => FieldKind::Choice,
        Some("Sig") => FieldKind::Signature,
        _ => FieldKind::Other,
    };
    let mut options = on_states;
    if kind == FieldKind::Choice {
        options = d.get("Opt").map(|o| doc.resolve(o)).and_then(|o| o.as_array().cloned()).unwrap_or_default().iter()
            .map(|o| match doc.resolve(o) {
                Obj::Array(pair) => string_of(doc, pair.get(1).or(pair.first())),
                other => string_of(doc, Some(&other)),
            })
            .collect();
    }
    if matches!(kind, FieldKind::Check | FieldKind::Radio) && options.is_empty() {
        options.push(String::from("Yes"));
    }
    let value = string_of(doc, d.get("V"));
    out.push(Field { num: *num, name, kind, value, options, widgets, read_only: flags & 1 != 0 });
}

// ---- writing ----

fn write_name(out: &mut Vec<u8>, n: &str) {
    out.push(b'/');
    for &b in n.as_bytes() {
        if b <= b' ' || b >= 0x7F || matches!(b, b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') {
            out.extend_from_slice(format!("#{:02X}", b).as_bytes());
        } else {
            out.push(b);
        }
    }
}

fn write_real(out: &mut Vec<u8>, r: f64) {
    if !r.is_finite() {
        out.push(b'0');
        return;
    }
    let s = format!("{:.4}", r);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    out.extend_from_slice(if s.is_empty() || s == "-" { "0" } else { s }.as_bytes());
}

/// An object in PDF syntax (a stream with its raw bytes and a /Length set to them).
pub fn write_obj(out: &mut Vec<u8>, o: &Obj) {
    match o {
        Obj::Null | Obj::Op(_) => out.extend_from_slice(b"null"),
        Obj::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Obj::Int(i) => out.extend_from_slice(format!("{}", i).as_bytes()),
        Obj::Real(r) => write_real(out, *r),
        Obj::Str(s) => {
            out.push(b'<');
            for b in s {
                out.extend_from_slice(format!("{:02X}", b).as_bytes());
            }
            out.push(b'>');
        }
        Obj::Name(n) => write_name(out, n),
        Obj::Array(a) => {
            out.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                write_obj(out, x);
            }
            out.push(b']');
        }
        Obj::Dict(d) => write_dict(out, d, None),
        Obj::Stream(d, raw) => {
            write_dict(out, d, Some(raw.len()));
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(raw);
            out.extend_from_slice(b"\nendstream");
        }
        Obj::Ref(n, g) => out.extend_from_slice(format!("{} {} R", n, g).as_bytes()),
    }
}

fn write_dict(out: &mut Vec<u8>, d: &Dict, length: Option<usize>) {
    out.extend_from_slice(b"<<");
    for (k, v) in &d.0 {
        if length.is_some() && k == "Length" {
            continue;
        }
        write_name(out, k);
        out.push(b' ');
        write_obj(out, v);
        out.push(b' ');
    }
    if let Some(n) = length {
        out.extend_from_slice(format!("/Length {}", n).as_bytes());
    }
    out.extend_from_slice(b">>");
}

/// A PDF text string: plain bytes when every letter is in Latin-1's printable ASCII part, else UTF-16BE with its mark.
pub fn text_obj(s: &str) -> Obj {
    if s.chars().all(|c| (' '..='~').contains(&c)) {
        Obj::Str(s.as_bytes().to_vec())
    } else {
        let mut b = alloc::vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            b.extend_from_slice(&u.to_be_bytes());
        }
        Obj::Str(b)
    }
}

fn set(d: &mut Dict, key: &str, v: Obj) {
    match d.0.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = v,
        None => d.0.push((String::from(key), v)),
    }
}

fn remove(d: &mut Dict, key: &str) {
    d.0.retain(|(k, _)| k != key);
}

/// The changes waiting to be appended: changed objects by number, then new ones.
pub struct Update<'a> {
    doc: &'a Doc,
    changed: BTreeMap<u32, Obj>,
    next: u32,
}

impl<'a> Update<'a> {
    pub fn new(doc: &'a Doc) -> Update<'a> {
        Update { doc, changed: BTreeMap::new(), next: doc.size() }
    }

    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    /// The current version of object `n` (changed here, or from the file).
    fn object(&self, n: u32) -> Obj {
        match self.changed.get(&n) {
            Some(o) => o.clone(),
            None => self.doc.resolve(&Obj::Ref(n, self.doc.generation(n))),
        }
    }

    fn add(&mut self, o: Obj) -> u32 {
        let n = self.next;
        self.next += 1;
        self.changed.insert(n, o);
        n
    }

    /// Sets a field's value: a text (or list) field to `value`; a check box / radio button on ("da", "1", or one of
    /// its on names) or off ("nu", "0", "Off").
    pub fn set_field(&mut self, f: &Field, value: &str) -> Result<(), String> {
        if f.read_only {
            return Err(format!("campul {} nu se poate schimba (doar citire)", f.name));
        }
        let Some(mut d) = self.object(f.num).as_dict().cloned() else { return Err(format!("campul {} lipseste", f.name)) };
        match f.kind {
            FieldKind::Text | FieldKind::Choice => {
                set(&mut d, "V", text_obj(value));
                self.changed.insert(f.num, Obj::Dict(d));
                // The old appearance shows the old value: drop it, the viewer draws the new one (NeedAppearances).
                for (w, _, _) in &f.widgets {
                    if let Some(mut wd) = self.object(*w).as_dict().cloned() {
                        if wd.get("AP").is_some() {
                            remove(&mut wd, "AP");
                            self.changed.insert(*w, Obj::Dict(wd));
                        }
                    }
                }
                self.need_appearances()
            }
            FieldKind::Check | FieldKind::Radio => {
                let on = match value {
                    "da" | "1" | "Yes" | "on" => f.options.first().cloned().unwrap_or(String::from("Yes")),
                    "nu" | "0" | "Off" | "off" => String::from("Off"),
                    v if f.options.iter().any(|o| o == v) => String::from(v),
                    v => return Err(format!("campul {} nu are starea {} (are: {}, Off)", f.name, v, f.options.join(", "))),
                };
                set(&mut d, "V", Obj::Name(on.clone()));
                if f.widgets.len() == 1 && f.widgets[0].0 == f.num {
                    set(&mut d, "AS", Obj::Name(on.clone()));
                }
                self.changed.insert(f.num, Obj::Dict(d));
                for (w, _, _) in &f.widgets {
                    if *w == f.num {
                        continue;
                    }
                    if let Some(mut wd) = self.object(*w).as_dict().cloned() {
                        // A widget shows "on" only if that is one of its own states.
                        let has = wd.get("AP").map(|a| self.doc.resolve(a)).and_then(|a| a.as_dict().cloned())
                            .and_then(|a| a.get("N").map(|n| self.doc.resolve(n))).and_then(|n| n.as_dict().cloned())
                            .is_some_and(|n| n.get(&on).is_some());
                        set(&mut wd, "AS", Obj::Name(if has || f.widgets.len() == 1 { on.clone() } else { String::from("Off") }));
                        self.changed.insert(*w, Obj::Dict(wd));
                    }
                }
                Ok(())
            }
            _ => Err(format!("campul {} nu se completeaza (buton sau semnatura)", f.name)),
        }
    }

    /// /NeedAppearances true on the form (in the catalog or in its own object).
    fn need_appearances(&mut self) -> Result<(), String> {
        let Some(Obj::Ref(root, _)) = self.doc.trailer.get("Root").cloned() else { return Err(String::from("documentul nu are /Root")) };
        let Some(mut cat) = self.object(root).as_dict().cloned() else { return Err(String::from("catalogul lipseste")) };
        match cat.get("AcroForm").cloned() {
            Some(Obj::Ref(n, _)) => {
                let Some(mut form) = self.object(n).as_dict().cloned() else { return Ok(()) };
                if !matches!(form.get("NeedAppearances"), Some(Obj::Bool(true))) {
                    set(&mut form, "NeedAppearances", Obj::Bool(true));
                    self.changed.insert(n, Obj::Dict(form));
                }
            }
            Some(Obj::Dict(mut form)) => {
                if !matches!(form.get("NeedAppearances"), Some(Obj::Bool(true))) {
                    set(&mut form, "NeedAppearances", Obj::Bool(true));
                    set(&mut cat, "AcroForm", Obj::Dict(form));
                    self.changed.insert(root, Obj::Dict(cat));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Adds an annotation dictionary to page `i` (its /Annots array, direct or an object of its own).
    fn add_annot(&mut self, i: usize, mut a: Dict) -> Result<u32, String> {
        let page = self.doc.pages.get(i).ok_or_else(|| format!("documentul nu are pagina {}", i + 1))?;
        let pn = page.num.ok_or("pagina nu e un obiect separat: nu pot adauga notite pe ea")?;
        set(&mut a, "P", Obj::Ref(pn, self.doc.generation(pn)));
        let n = self.add(Obj::Dict(a));
        let Some(mut pd) = self.object(pn).as_dict().cloned() else { return Err(String::from("pagina lipseste")) };
        match pd.get("Annots").cloned() {
            Some(Obj::Ref(an, _)) => {
                let mut arr = self.object(an).as_array().cloned().unwrap_or_default();
                arr.push(Obj::Ref(n, 0));
                self.changed.insert(an, Obj::Array(arr));
            }
            Some(Obj::Array(mut arr)) => {
                arr.push(Obj::Ref(n, 0));
                set(&mut pd, "Annots", Obj::Array(arr));
                self.changed.insert(pn, Obj::Dict(pd));
            }
            _ => {
                set(&mut pd, "Annots", Obj::Array(alloc::vec![Obj::Ref(n, 0)]));
                self.changed.insert(pn, Obj::Dict(pd));
            }
        }
        Ok(n)
    }

    /// A note (a "Text" annotation, the yellow icon that opens to its text) at (x, y) points on page `i`.
    pub fn add_note(&mut self, i: usize, x: f64, y: f64, text: &str, author: &str, date: &str) -> Result<u32, String> {
        let mut a = Dict::default();
        set(&mut a, "Type", Obj::Name(String::from("Annot")));
        set(&mut a, "Subtype", Obj::Name(String::from("Text")));
        set(&mut a, "Rect", Obj::Array(alloc::vec![Obj::Real(x), Obj::Real(y - 20.0), Obj::Real(x + 20.0), Obj::Real(y)]));
        set(&mut a, "Contents", text_obj(text));
        set(&mut a, "T", text_obj(author));
        if !date.is_empty() {
            set(&mut a, "M", text_obj(date));
        }
        set(&mut a, "Name", Obj::Name(String::from("Comment")));
        set(&mut a, "C", Obj::Array(alloc::vec![Obj::Int(1), Obj::Int(1), Obj::Int(0)]));
        set(&mut a, "F", Obj::Int(4));
        self.add_annot(i, a)
    }

    /// A highlight over the boxes `quads` (x0, y0, x1, y1 each) of page `i`, with an optional comment.
    pub fn add_highlight(&mut self, i: usize, boxes: &[[f64; 4]], text: &str, author: &str, date: &str) -> Result<u32, String> {
        if boxes.is_empty() {
            return Err(String::from("nimic de evidentiat"));
        }
        let mut r = boxes[0];
        let mut quads = Vec::new();
        for b in boxes {
            r = [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])];
            // QuadPoints: upper-left, upper-right, lower-left, lower-right (the order the common viewers read).
            for v in [b[0], b[3], b[2], b[3], b[0], b[1], b[2], b[1]] {
                quads.push(Obj::Real(v));
            }
        }
        let mut a = Dict::default();
        set(&mut a, "Type", Obj::Name(String::from("Annot")));
        set(&mut a, "Subtype", Obj::Name(String::from("Highlight")));
        set(&mut a, "Rect", Obj::Array(r.iter().map(|v| Obj::Real(*v)).collect()));
        set(&mut a, "QuadPoints", Obj::Array(quads));
        if !text.is_empty() {
            set(&mut a, "Contents", text_obj(text));
        }
        set(&mut a, "T", text_obj(author));
        if !date.is_empty() {
            set(&mut a, "M", text_obj(date));
        }
        set(&mut a, "C", Obj::Array(alloc::vec![Obj::Int(1), Obj::Int(1), Obj::Int(0)]));
        set(&mut a, "F", Obj::Int(4));
        self.add_annot(i, a)
    }

    /// The file with the update appended (the original bytes first, unchanged).
    pub fn finish(&self) -> Result<Vec<u8>, String> {
        let (prev, stream) = self.doc.last_xref().ok_or("nu gasesc tabelul de referinte al fisierului")?;
        if self.doc.repaired {
            return Err(String::from("tabelul de referinte al fisierului e stricat: nu adaug la el"));
        }
        let mut out = self.doc.data.clone();
        if !out.ends_with(b"\n") && !out.ends_with(b"\r") {
            out.push(b'\n');
        }
        let mut offsets = Vec::new();
        for (n, o) in &self.changed {
            let g = if *n < self.doc.size() { self.doc.generation(*n) } else { 0 };
            offsets.push((*n, g, out.len()));
            out.extend_from_slice(format!("{} {} obj\n", n, g).as_bytes());
            write_obj(&mut out, o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let size = self.next.max(self.doc.size());
        let mut trailer = Dict::default();
        set(&mut trailer, "Size", Obj::Int(size as i64 + if stream { 1 } else { 0 }));
        for key in ["Root", "Info", "ID"] {
            if let Some(v) = self.doc.trailer.get(key) {
                set(&mut trailer, key, v.clone());
            }
        }
        set(&mut trailer, "Prev", Obj::Int(prev as i64));
        let xref_at = out.len();
        if stream {
            // An uncompressed cross-reference stream: type 1, 4-byte offset, 2-byte generation; itself included.
            let me = size;
            offsets.push((me, 0, xref_at));
            offsets.sort();
            let mut index = Vec::new();
            let mut rows = Vec::new();
            for (n, g, off) in &offsets {
                index.push(Obj::Int(*n as i64));
                index.push(Obj::Int(1));
                rows.push(1u8);
                rows.extend_from_slice(&(*off as u32).to_be_bytes());
                rows.extend_from_slice(&g.to_be_bytes());
            }
            set(&mut trailer, "Type", Obj::Name(String::from("XRef")));
            set(&mut trailer, "W", Obj::Array(alloc::vec![Obj::Int(1), Obj::Int(4), Obj::Int(2)]));
            set(&mut trailer, "Index", Obj::Array(index));
            if *offsets.last().map(|(_, _, o)| o).unwrap_or(&0) > u32::MAX as usize {
                return Err(String::from("fisierul e prea mare pentru adaugare"));
            }
            out.extend_from_slice(format!("{} 0 obj\n", me).as_bytes());
            write_obj(&mut out, &Obj::Stream(trailer, rows));
            out.extend_from_slice(b"\nendobj\n");
        } else {
            offsets.sort();
            out.extend_from_slice(b"xref\n");
            let mut i = 0;
            while i < offsets.len() {
                let mut j = i;
                while j + 1 < offsets.len() && offsets[j + 1].0 == offsets[j].0 + 1 {
                    j += 1;
                }
                out.extend_from_slice(format!("{} {}\n", offsets[i].0, j - i + 1).as_bytes());
                for (_, g, off) in &offsets[i..=j] {
                    out.extend_from_slice(format!("{:010} {:05} n \n", off, g).as_bytes());
                }
                i = j + 1;
            }
            out.extend_from_slice(b"trailer\n");
            write_obj(&mut out, &Obj::Dict(trailer));
            out.push(b'\n');
        }
        out.extend_from_slice(format!("startxref\n{}\n%%EOF\n", xref_at).as_bytes());
        Ok(out)
    }
}
