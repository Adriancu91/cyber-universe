//! P6-TUF-126: PowerPoint presentations (.pptx) edited and saved without loss (TUF lab queue L4, next to the view in
//! `pptx.rs`). Every part of the package is kept as it was read; an edit rewrites only the bytes it changes:
//! - the text of a slide's own shape (`p:sp` with `p:txBody`): its paragraphs are made again from the new lines, each
//!   keeping the paragraph and run properties of the old paragraph at its place (the last one for added lines); the
//!   body properties and list styles stay byte for byte;
//! - the place of a shape (`a:off` in its own `a:xfrm`; a placeholder that takes its place from the layout has none
//!   and is refused, so nothing invented is written);
//! - a slide added (a copy of a slide, put after it: the slide part, its relationships without the speaker notes, the
//!   content type, the presentation's relationship and its `p:sldId`), or deleted (the same, taken away, with its
//!   speaker notes part; the last slide cannot go).
//! The byte positions come from a small tag scanner (`spans`), so everything not edited, prefixes, namespaces,
//! unknown elements and extensions included, is written back exactly. ECMA-376 parts 1 (PresentationML, DrawingML)
//! and 2 (OPC: relationships, content types). Written from the public specification; no code from LibreOffice,
//! Apache POI, python-pptx or other programs. `alloc` only (tested on the host too).

use crate::arhiva;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const SLIDE_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const SLIDE_CT: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";

/// One element found by the scanner: its local name and qualified name, where it starts (`<`), where its content
/// starts and ends, and where it ends (after `>` of its end tag, or of itself when empty).
#[derive(Clone, Debug)]
pub struct Span {
    pub name: String,
    pub qname: String,
    pub start: usize,
    pub inner: (usize, usize),
    pub end: usize,
}

fn local(q: &str) -> &str {
    q.rsplit(':').next().unwrap_or(q)
}

/// The end of a tag starting at `i` (`<`), quotes respected: the index after `>`.
fn tag_end(x: &[u8], i: usize) -> Option<usize> {
    let mut q = 0u8;
    let mut k = i + 1;
    while k < x.len() {
        let b = x[k];
        if q != 0 {
            if b == q {
                q = 0;
            }
        } else if b == b'"' || b == b'\'' {
            q = b;
        } else if b == b'>' {
            return Some(k + 1);
        }
        k += 1;
    }
    None
}

fn find(x: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    x.get(from..)?.windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}

/// The direct child elements in `x[from..to]` (the content of one element). Comments, processing instructions,
/// CDATA and text are stepped over.
pub fn spans(x: &[u8], from: usize, to: usize) -> Result<Vec<Span>, String> {
    let mut out = Vec::new();
    let mut i = from;
    let mut open: Vec<(String, String, usize, usize)> = Vec::new();
    while i < to {
        if x[i] != b'<' {
            i += 1;
            continue;
        }
        if x[i..].starts_with(b"<!--") {
            i = find(x, i, b"-->").ok_or("comentariu neinchis")? + 3;
            continue;
        }
        if x[i..].starts_with(b"<![CDATA[") {
            i = find(x, i, b"]]>").ok_or("CDATA neinchis")? + 3;
            continue;
        }
        if x[i..].starts_with(b"<?") || x[i..].starts_with(b"<!") {
            i = tag_end(x, i).ok_or("eticheta neinchisa")?;
            continue;
        }
        let e = tag_end(x, i).ok_or("eticheta neinchisa")?;
        if x[i + 1] == b'/' {
            let q = String::from_utf8_lossy(&x[i + 2..e - 1]).trim().to_string();
            let (oq, on, s, inner) = open.pop().ok_or_else(|| format!("</{}> fara inceput", q))?;
            if oq != q {
                return Err(format!("</{}> in loc de </{}>", q, oq));
            }
            if open.is_empty() {
                out.push(Span { name: on, qname: oq, start: s, inner: (inner, i), end: e });
            }
        } else {
            let body = &x[i + 1..e - 1];
            let n = body.iter().position(|&b| b.is_ascii_whitespace() || b == b'/').unwrap_or(body.len());
            let q = String::from_utf8_lossy(&body[..n]).to_string();
            let name = local(&q).to_string();
            if body.last() == Some(&b'/') {
                if open.is_empty() {
                    out.push(Span { name, qname: q, start: i, inner: (e, e), end: e });
                }
            } else {
                open.push((q, name, i, e));
            }
        }
        i = e;
    }
    if let Some((q, ..)) = open.last() {
        return Err(format!("<{}> neinchis", q));
    }
    Ok(out)
}

fn child<'a>(kids: &'a [Span], name: &str) -> Option<&'a Span> {
    kids.iter().find(|s| s.name == name)
}

fn kids(x: &[u8], s: &Span) -> Result<Vec<Span>, String> {
    spans(x, s.inner.0, s.inner.1)
}

/// The root element of a part.
fn root(x: &[u8]) -> Result<Span, String> {
    spans(x, 0, x.len())?.into_iter().next().ok_or_else(|| String::from("XML gol"))
}

/// The value of attribute `name` (qualified, or any prefix when `name` has none) in the start tag at `s`.
fn attr(x: &[u8], s: &Span, name: &str) -> Option<String> {
    let tag = core::str::from_utf8(&x[s.start..tag_end(x, s.start)?]).ok()?;
    attr_spans(tag).into_iter().find(|(k, _, _)| *k == name || (!name.contains(':') && local(k) == name)).map(|(_, a, b)| unescape(&tag[a..b]))
}

/// The attributes of a start tag: (name, value start, value end) inside `tag`.
fn attr_spans(tag: &str) -> Vec<(&str, usize, usize)> {
    let b = tag.as_bytes();
    let mut out = Vec::new();
    let mut i = b.iter().position(|c| c.is_ascii_whitespace()).unwrap_or(b.len());
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let ns = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'/' && b[i] != b'>' {
            i += 1;
        }
        let name = &tag[ns..i];
        while i < b.len() && b[i] != b'=' && b[i] != b'>' {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            break;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let Some(&q) = b.get(i) else { break };
        if q != b'"' && q != b'\'' {
            break;
        }
        let vs = i + 1;
        let ve = vs + b[vs..].iter().position(|&c| c == q).unwrap_or(b.len() - vs);
        out.push((name, vs, ve));
        i = ve + 1;
    }
    out
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// `x` with `[a, b)` replaced.
fn splice(x: &[u8], a: usize, b: usize, with: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(x.len() + with.len());
    o.extend_from_slice(&x[..a]);
    o.extend_from_slice(with);
    o.extend_from_slice(&x[b..]);
    o
}

/// A start tag with one attribute set (added at the end when missing).
fn set_attr(tag: &str, name: &str, value: &str) -> String {
    match attr_spans(tag).into_iter().find(|(k, _, _)| *k == name) {
        Some((_, a, b)) => format!("{}{}{}", &tag[..a], escape(value), &tag[b..]),
        None => {
            let close = if tag.ends_with("/>") { tag.len() - 2 } else { tag.len() - 1 };
            format!("{} {}=\"{}\"{}", &tag[..close], name, escape(value), &tag[close..])
        }
    }
}

fn dir_of(part: &str) -> &str {
    part.rsplit_once('/').map_or("", |(d, _)| d)
}

fn rels_name(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((d, f)) => format!("{}/_rels/{}.rels", d, f),
        None => format!("_rels/{}.rels", part),
    }
}

/// A relationship target made a part name, relative to `dir`.
fn resolve(dir: &str, target: &str) -> String {
    let mut segs: Vec<&str> = if target.starts_with('/') { Vec::new() } else { dir.split('/').filter(|s| !s.is_empty()).collect() };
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

/// What a slide's own shape is, for the list shown to the user.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeInfo {
    /// The element (`sp`, `pic`, `grpSp`, `graphicFrame`, `cxnSp`, ...).
    pub kind: String,
    /// Its name (`p:cNvPr name`).
    pub name: String,
    /// The text, paragraphs joined by '\n' (None: no text body).
    pub text: Option<String>,
    /// Its own place (EMU), None when it takes it from the layout.
    pub at: Option<(i64, i64)>,
}

pub struct Pptx {
    /// Every part, in the order of the package.
    parts: Vec<(String, Vec<u8>)>,
    main: String,
}

impl Pptx {
    pub fn open(bytes: &[u8]) -> Result<Pptx, String> {
        if !arhiva::is_zip(bytes) {
            return Err(String::from("nu e un fisier .pptx (nu e ZIP)"));
        }
        let (items, _) = arhiva::read(bytes, true)?;
        let parts: Vec<(String, Vec<u8>)> = items.into_iter().filter_map(|(l, d)| d.map(|d| (l.name, d))).collect();
        let mut p = Pptx { parts, main: String::new() };
        p.main = p.rels("").into_iter().find(|r| r.1.ends_with("/officeDocument")).map(|r| r.2).unwrap_or_else(|| String::from("ppt/presentation.xml"));
        let pres = p.part(&p.main).ok_or_else(|| format!("lipseste {} (nu e o prezentare)", p.main))?;
        if root(pres)?.name != "presentation" {
            return Err(format!("{} nu e o prezentare", p.main));
        }
        p.slides()?;
        Ok(p)
    }

    pub fn save(&self) -> Result<Vec<u8>, String> {
        let items: Vec<arhiva::Item> = self
            .parts
            .iter()
            .map(|(name, data)| arhiva::Item { name: name.clone(), data: Some(data.clone()) })
            .collect();
        arhiva::zip_make(&items)
    }

    pub fn part(&self, name: &str) -> Option<&[u8]> {
        self.parts.iter().find(|(n, _)| n == name).map(|(_, d)| d.as_slice())
    }

    fn put(&mut self, name: &str, data: Vec<u8>) {
        match self.parts.iter_mut().find(|(n, _)| n == name) {
            Some(p) => p.1 = data,
            None => self.parts.push((name.to_string(), data)),
        }
    }

    fn drop_part(&mut self, name: &str) {
        self.parts.retain(|(n, _)| n != name);
    }

    /// The relationships of a part: (id, type, target part, external).
    fn rels(&self, part: &str) -> Vec<(String, String, String)> {
        let Some(x) = self.part(&rels_name(part)) else { return Vec::new() };
        let Ok(r) = root(x) else { return Vec::new() };
        let dir = dir_of(part);
        kids(x, &r)
            .unwrap_or_default()
            .iter()
            .filter(|s| s.name == "Relationship" && attr(x, s, "TargetMode").as_deref() != Some("External"))
            .filter_map(|s| Some((attr(x, s, "Id")?, attr(x, s, "Type").unwrap_or_default(), resolve(dir, &attr(x, s, "Target")?))))
            .collect()
    }

    /// The slide parts, in the order of the presentation.
    pub fn slides(&self) -> Result<Vec<String>, String> {
        let x = self.part(&self.main).ok_or("lipseste prezentarea")?;
        let rels = self.rels(&self.main);
        let r = root(x)?;
        let Some(list) = child(&kids(x, &r)?, "sldIdLst").cloned() else { return Ok(Vec::new()) };
        Ok(kids(x, &list)?
            .iter()
            .filter(|s| s.name == "sldId")
            .filter_map(|s| {
                let id = r_id(x, s)?;
                rels.iter().find(|r| r.0 == id).map(|r| r.2.clone())
            })
            .collect())
    }

    fn slide(&self, n: usize) -> Result<String, String> {
        let s = self.slides()?;
        let count = s.len();
        s.into_iter().nth(n.wrapping_sub(1)).ok_or_else(|| format!("nu exista diapozitiva {} (sunt {})", n, count))
    }

    /// The slide's own shapes (the children of `p:spTree`, without its group properties).
    fn tree(&self, part: &str) -> Result<(Vec<u8>, Vec<Span>), String> {
        let x = self.part(part).ok_or_else(|| format!("lipseste {}", part))?.to_vec();
        let r = root(&x)?;
        let csld = child(&kids(&x, &r)?, "cSld").cloned().ok_or("diapozitiva fara p:cSld")?;
        let tree = child(&kids(&x, &csld)?, "spTree").cloned().ok_or("diapozitiva fara p:spTree")?;
        let shapes = kids(&x, &tree)?.into_iter().filter(|s| !matches!(s.name.as_str(), "nvGrpSpPr" | "grpSpPr" | "extLst")).collect();
        Ok((x, shapes))
    }

    pub fn shapes(&self, n: usize) -> Result<Vec<ShapeInfo>, String> {
        let part = self.slide(n)?;
        let (x, shapes) = self.tree(&part)?;
        shapes.iter().map(|s| info(&x, s)).collect()
    }

    /// The text of shape `k` (1-based) on slide `n` becomes `text` (lines = paragraphs).
    pub fn set_text(&mut self, n: usize, k: usize, text: &str) -> Result<(), String> {
        let part = self.slide(n)?;
        let (x, shapes) = self.tree(&part)?;
        let s = shapes.get(k.wrapping_sub(1)).ok_or_else(|| format!("nu exista forma {} (sunt {})", k, shapes.len()))?;
        let body = child(&kids(&x, s)?, "txBody").cloned().ok_or_else(|| format!("forma {} nu are text", k))?;
        let inner = kids(&x, &body)?;
        let paras: Vec<&Span> = inner.iter().filter(|p| p.name == "p").collect();
        let Some(first) = paras.first() else { return Err(format!("forma {} nu are paragrafe", k)) };
        let prefix = first.qname.strip_suffix("p").unwrap_or("a:").to_string();
        let mut out = String::new();
        for (i, line) in text.split('\n').enumerate() {
            let model = paras.get(i).or(paras.last()).copied().expect("at least one");
            let pk = kids(&x, model)?;
            let bytes = |s: &Span| String::from_utf8_lossy(&x[s.start..s.end]).into_owned();
            let ppr = child(&pk, "pPr").map(bytes).unwrap_or_default();
            // The run properties of the first run, else of the paragraph's end mark.
            let rpr = pk
                .iter()
                .filter(|r| r.name == "r")
                .find_map(|r| kids(&x, r).ok().and_then(|rk| child(&rk, "rPr").map(|p| bytes(p))))
                .or_else(|| child(&pk, "endParaRPr").map(|e| bytes(e).replacen("endParaRPr", "rPr", 2)))
                .unwrap_or_default();
            let end = child(&pk, "endParaRPr").map(bytes).unwrap_or_default();
            out.push_str(&format!("<{p}p>{ppr}", p = prefix));
            if !line.is_empty() {
                out.push_str(&format!("<{p}r>{rpr}<{p}t>{t}</{p}t></{p}r>", p = prefix, t = escape(line)));
            }
            out.push_str(&format!("{end}</{p}p>", p = prefix));
        }
        // The paragraphs go where the first one was; the other old ones go away; anything else stays.
        let last = paras.last().expect("at least one");
        let mut x2 = Vec::new();
        x2.extend_from_slice(&x[..first.start]);
        x2.extend_from_slice(out.as_bytes());
        let mut at = first.end;
        for p in &paras[1..] {
            x2.extend_from_slice(&x[at..p.start]);
            at = p.end;
        }
        // What sat between the old paragraphs (whitespace, comments) stays.
        x2.extend_from_slice(&x[at.max(last.end)..]);
        self.put(&part, x2);
        Ok(())
    }

    /// Shape `k` on slide `n` goes to `(x, y)` (EMU).
    pub fn move_to(&mut self, n: usize, k: usize, x_emu: i64, y_emu: i64) -> Result<(), String> {
        let part = self.slide(n)?;
        let (x, shapes) = self.tree(&part)?;
        let s = shapes.get(k.wrapping_sub(1)).ok_or_else(|| format!("nu exista forma {} (sunt {})", k, shapes.len()))?;
        let off = offset(&x, s)?.ok_or_else(|| format!("forma {} isi ia locul din aspect; nu o mut", k))?;
        let e = tag_end(&x, off.start).ok_or("eticheta neinchisa")?;
        let tag = core::str::from_utf8(&x[off.start..e]).map_err(|_| "XML gresit")?;
        let tag = set_attr(&set_attr(tag, "x", &x_emu.to_string()), "y", &y_emu.to_string());
        let x2 = splice(&x, off.start, e, tag.as_bytes());
        self.put(&part, x2);
        Ok(())
    }

    /// A copy of slide `n` is put right after it; returns its number.
    pub fn duplicate(&mut self, n: usize) -> Result<usize, String> {
        let part = self.slide(n)?;
        let data = self.part(&part).ok_or("lipseste diapozitiva")?.to_vec();
        // A free name in the same folder.
        let dir = dir_of(&part).to_string();
        let mut k = self.parts.len() + 1;
        for i in 1.. {
            if self.part(&format!("{}/slide{}.xml", dir, i)).is_none() {
                k = i;
                break;
            }
        }
        let new = format!("{}/slide{}.xml", dir, k);
        self.put(&new, data);
        // Its relationships, without the speaker notes (a notes part belongs to one slide).
        if let Some(rx) = self.part(&rels_name(&part)).map(<[u8]>::to_vec) {
            let r = root(&rx)?;
            let mut out = rx.clone();
            for s in kids(&rx, &r)?.iter().rev() {
                if s.name == "Relationship" && attr(&rx, s, "Type").is_some_and(|t| t.ends_with("/notesSlide")) {
                    out = splice(&out, s.start, s.end, b"");
                }
            }
            self.put(&rels_name(&new), out);
        }
        // The content type.
        let ct = self.part("[Content_Types].xml").ok_or("lipseste [Content_Types].xml")?.to_vec();
        let close = find(&ct, 0, b"</Types>").ok_or("[Content_Types].xml fara </Types>")?;
        let line = format!("<Override PartName=\"/{}\" ContentType=\"{}\"/>", new, SLIDE_CT);
        self.put("[Content_Types].xml", splice(&ct, close, close, line.as_bytes()));
        // The presentation's relationship.
        let main = self.main.clone();
        let rn = rels_name(&main);
        let rx = self.part(&rn).ok_or("prezentarea fara relatii")?.to_vec();
        let r = root(&rx)?;
        let ids: Vec<String> = kids(&rx, &r)?.iter().filter_map(|s| attr(&rx, s, "Id")).collect();
        let mut i = ids.len() + 1;
        while ids.iter().any(|x| *x == format!("rId{}", i)) {
            i += 1;
        }
        let rid = format!("rId{}", i);
        let target = new.strip_prefix(&format!("{}/", dir_of(&main))).unwrap_or(&new).to_string();
        let line = format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>", rid, SLIDE_TYPE, target);
        self.put(&rn, splice(&rx, r.inner.1, r.inner.1, line.as_bytes()));
        // The slide id, right after slide n's.
        let px = self.part(&main).ok_or("lipseste prezentarea")?.to_vec();
        let pr = root(&px)?;
        let list = child(&kids(&px, &pr)?, "sldIdLst").cloned().ok_or("prezentarea fara p:sldIdLst")?;
        let entries: Vec<Span> = kids(&px, &list)?.into_iter().filter(|s| s.name == "sldId").collect();
        let max = entries.iter().filter_map(|s| attr(&px, s, "id").and_then(|v| v.parse::<u64>().ok())).max().unwrap_or(255);
        let at = entries.get(n - 1).ok_or("lista de diapozitive gresita")?;
        let tag = core::str::from_utf8(&px[at.start..at.end]).map_err(|_| "XML gresit")?;
        let rattr = attr_spans(tag).into_iter().map(|a| a.0).find(|k| k.contains(':') && local(k) == "id").unwrap_or("r:id").to_string();
        let line = format!("<{} id=\"{}\" {}=\"{}\"/>", at.qname, (max + 1).max(256), rattr, rid);
        self.put(&main, splice(&px, at.end, at.end, line.as_bytes()));
        Ok(n + 1)
    }

    /// Slide `n` is taken away, with its relationships, its content type and its speaker notes.
    pub fn delete(&mut self, n: usize) -> Result<(), String> {
        let slides = self.slides()?;
        if slides.len() <= 1 {
            return Err(String::from("ultima diapozitiva nu se sterge"));
        }
        let part = self.slide(n)?;
        let notes: Vec<String> = self.rels(&part).into_iter().filter(|r| r.1.ends_with("/notesSlide")).map(|r| r.2).collect();
        let main = self.main.clone();
        let px = self.part(&main).ok_or("lipseste prezentarea")?.to_vec();
        let pr = root(&px)?;
        let list = child(&kids(&px, &pr)?, "sldIdLst").cloned().ok_or("prezentarea fara p:sldIdLst")?;
        let entries: Vec<Span> = kids(&px, &list)?.into_iter().filter(|s| s.name == "sldId").collect();
        let at = entries.get(n - 1).ok_or("lista de diapozitive gresita")?;
        let rid = r_id(&px, at).ok_or("p:sldId fara r:id")?;
        self.put(&main, splice(&px, at.start, at.end, b""));
        let rn = rels_name(&main);
        let rx = self.part(&rn).ok_or("prezentarea fara relatii")?.to_vec();
        let r = root(&rx)?;
        if let Some(s) = kids(&rx, &r)?.iter().find(|s| attr(&rx, s, "Id").as_deref() == Some(rid.as_str())) {
            self.put(&rn, splice(&rx, s.start, s.end, b""));
        }
        for p in core::iter::once(part).chain(notes) {
            self.drop_part(&p);
            self.drop_part(&rels_name(&p));
            let ct = self.part("[Content_Types].xml").ok_or("lipseste [Content_Types].xml")?.to_vec();
            let r = root(&ct)?;
            let name = format!("/{}", p);
            if let Some(s) = kids(&ct, &r)?.iter().find(|s| s.name == "Override" && attr(&ct, s, "PartName").as_deref() == Some(name.as_str())) {
                self.put("[Content_Types].xml", splice(&ct, s.start, s.end, b""));
            }
        }
        Ok(())
    }
}

/// The relationship id of a `p:sldId` (its attribute `id` in the relationships namespace, any prefix).
fn r_id(x: &[u8], s: &Span) -> Option<String> {
    let tag = core::str::from_utf8(&x[s.start..tag_end(x, s.start)?]).ok()?;
    attr_spans(tag).into_iter().find(|(k, _, _)| k.contains(':') && local(k) == "id").map(|(_, a, b)| tag[a..b].to_string())
}

/// The `a:off` of a shape's own transform: in `spPr` (sp, pic, cxnSp), `grpSpPr` (grpSp) or `p:xfrm` (graphicFrame).
fn offset(x: &[u8], s: &Span) -> Result<Option<Span>, String> {
    let k = kids(x, s)?;
    let xfrm = if let Some(f) = child(&k, "xfrm") {
        Some(f.clone())
    } else {
        match k.iter().find(|c| c.name == "spPr" || c.name == "grpSpPr") {
            Some(p) => child(&kids(x, p)?, "xfrm").cloned(),
            None => None,
        }
    };
    match xfrm {
        Some(f) => Ok(child(&kids(x, &f)?, "off").cloned()),
        None => Ok(None),
    }
}

fn info(x: &[u8], s: &Span) -> Result<ShapeInfo, String> {
    let k = kids(x, s)?;
    // The name: <p:nvSpPr><p:cNvPr name=".."/> (nvPicPr, nvGrpSpPr, ... alike).
    let name = k
        .iter()
        .find(|c| c.name.starts_with("nv"))
        .and_then(|nv| kids(x, nv).ok())
        .and_then(|nk| child(&nk, "cNvPr").and_then(|c| attr(x, c, "name")))
        .unwrap_or_default();
    let text = match child(&k, "txBody") {
        Some(b) => {
            let mut lines = Vec::new();
            for p in kids(x, b)?.iter().filter(|p| p.name == "p") {
                let mut line = String::new();
                for r in kids(x, p)? {
                    match r.name.as_str() {
                        "r" | "fld" => {
                            for t in kids(x, &r)?.iter().filter(|t| t.name == "t") {
                                line.push_str(&unescape(&String::from_utf8_lossy(&x[t.inner.0..t.inner.1])));
                            }
                        }
                        "br" => line.push('\n'),
                        _ => {}
                    }
                }
                lines.push(line);
            }
            Some(lines.join("\n"))
        }
        None => None,
    };
    let at = match offset(x, s)? {
        Some(o) => Some((attr(x, &o, "x").and_then(|v| v.parse().ok()).unwrap_or(0), attr(x, &o, "y").and_then(|v| v.parse().ok()).unwrap_or(0))),
        None => None,
    };
    Ok(ShapeInfo { kind: s.name.clone(), name, text, at })
}

/// The parts that differ between two packages (by name), for `--compara`.
pub fn differences(a: &[u8], b: &[u8]) -> Result<Vec<String>, String> {
    let (x, _) = arhiva::read(a, true)?;
    let (y, _) = arhiva::read(b, true)?;
    let mut out = Vec::new();
    for (l, d) in &x {
        match y.iter().find(|(m, _)| m.name == l.name) {
            Some((_, e)) if e == d => {}
            Some(_) => out.push(format!("schimbat {}", l.name)),
            None => out.push(format!("scos {}", l.name)),
        }
    }
    for (m, _) in &y {
        if !x.iter().any(|(l, _)| l.name == m.name) {
            out.push(format!("adaugat {}", m.name));
        }
    }
    Ok(out)
}
