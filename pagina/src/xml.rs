//! The XML reader of the test page: well-formedness, namespaces, the five predefined entities and the internal
//! entities of a DOCTYPE, after the W3C texts "XML 1.0" and "Namespaces in XML". Any error stops the reading.

use crate::tree::*;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

struct Xml<'a> {
    s: &'a str,
    pos: usize,
    entities: Vec<(String, String)>,
    /// (depth, prefix, namespace)
    ns: Vec<(usize, String, String)>,
}

type Res<T> = Result<T, String>;

const MAX_DEPTH: usize = 2000;

pub fn parse_into<P: Pagina>(p: &mut P, doc: Node, text: &str) -> Res<()> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
    let mut x = Xml { s: &text, pos: 0, entities: Vec::new(), ns: Vec::new() };
    x.ns.push((0, "xml".into(), XML_NS.into()));
    if x.rest().starts_with("<?xml") && x.rest()[5..].starts_with(is_ascii_ws) {
        let e = x.rest().find("?>").ok_or("unfinished XML declaration")?;
        x.pos += e + 2;
    }
    let mut open: Vec<(Node, String)> = Vec::new();
    let mut root_seen = false;
    let mut doctype_seen = false;
    while !x.rest().is_empty() {
        let parent = open.last().map_or(doc, |o| o.0);
        let rest = x.rest();
        if rest.starts_with("<!--") {
            let e = rest[4..].find("--").ok_or("unfinished comment")?;
            if !rest[4 + e..].starts_with("-->") {
                return Err("'--' inside a comment".into());
            }
            let n = p.new_node(doc, NewNode::Comment(&rest[4..4 + e]));
            p.insert(parent, n, None);
            x.pos += e + 7;
        } else if rest.starts_with("<![CDATA[") && !open.is_empty() {
            let e = rest.find("]]>").ok_or("unfinished CDATA section")?;
            let n = p.new_node(doc, NewNode::CData(&rest[9..e]));
            p.insert(parent, n, None);
            x.pos += e + 3;
        } else if rest.starts_with("<?") {
            let e = rest.find("?>").ok_or("unfinished processing instruction")?;
            let body = &rest[2..e];
            let t = body.find(is_ascii_ws).unwrap_or(body.len());
            let target = &body[..t];
            if !is_name(target) || target.eq_ignore_ascii_case("xml") {
                return Err("bad processing instruction".into());
            }
            let n = p.new_node(doc, NewNode::Pi { target, data: body[t..].trim_start_matches(is_ascii_ws) });
            p.insert(parent, n, None);
            x.pos += e + 2;
        } else if rest.starts_with("<!DOCTYPE") {
            if root_seen || doctype_seen {
                return Err("misplaced DOCTYPE".into());
            }
            doctype_seen = true;
            x.pos += 9;
            let (name, public, system) = x.doctype()?;
            let n = p.new_node(doc, NewNode::Doctype { name: &name, public_id: &public, system_id: &system });
            p.insert(doc, n, None);
        } else if rest.starts_with("</") {
            x.pos += 2;
            let name = x.name()?;
            x.ws();
            x.eat(">")?;
            match open.pop() {
                Some((_, n)) if n == name => {}
                _ => return Err(format!("wrong end tag {name}")),
            }
            let depth = open.len();
            x.ns.retain(|n| n.0 <= depth);
        } else if rest.starts_with('<') {
            if open.is_empty() && root_seen {
                return Err("more than one root element".into());
            }
            root_seen = true;
            x.pos += 1;
            let name = x.name()?;
            let mut attrs: Vec<(String, String)> = Vec::new();
            let closed = loop {
                let had_ws = x.ws();
                if x.rest().starts_with("/>") {
                    x.pos += 2;
                    break true;
                }
                if x.rest().starts_with('>') {
                    x.pos += 1;
                    break false;
                }
                if !had_ws {
                    return Err("space expected between attributes".into());
                }
                let k = x.name()?;
                x.ws();
                x.eat("=")?;
                x.ws();
                let v = x.quoted()?;
                if v.contains('<') {
                    return Err("'<' in an attribute".into());
                }
                let v: String = v.chars().map(|c| if is_ascii_ws(c) { ' ' } else { c }).collect();
                let v = x.decode(&v, 0)?;
                if attrs.iter().any(|(a, _)| *a == k) {
                    return Err("the same attribute twice".into());
                }
                attrs.push((k, v));
            };
            let depth = open.len() + 1;
            if depth > MAX_DEPTH {
                return Err("too many nested elements".into());
            }
            for (k, v) in &attrs {
                if k == "xmlns" {
                    x.ns.push((depth, String::new(), v.clone()));
                } else if let Some(pre) = k.strip_prefix("xmlns:") {
                    x.ns.push((depth, pre.to_string(), v.clone()));
                }
            }
            let (pre, local) = split(&name)?;
            let ns = x.lookup(pre)?;
            let el = p.new_node(doc, NewNode::Element { ns: &ns, prefix: pre, local });
            for (k, v) in &attrs {
                if k == "xmlns" {
                    p.set_attr(el, XMLNS_NS, "", "xmlns", v);
                    continue;
                }
                let (pre, local) = split(k)?;
                let ans = match pre {
                    "" => String::new(),
                    "xmlns" => XMLNS_NS.into(),
                    _ => x.lookup(pre)?,
                };
                p.set_attr(el, &ans, pre, local, v);
            }
            p.insert(parent, el, None);
            if closed {
                x.ns.retain(|n| n.0 < depth);
            } else {
                // Children of a template go into its content.
                let inner = if ns == HTML_NS && local == "template" { p.template_content(el).unwrap_or(el) } else { el };
                open.push((inner, name));
            }
        } else {
            let e = rest.find('<').unwrap_or(rest.len());
            let raw = &rest[..e];
            if open.is_empty() {
                if !raw.chars().all(is_ascii_ws) {
                    return Err("text outside the root element".into());
                }
            } else {
                if raw.contains("]]>") {
                    return Err("']]>' in text".into());
                }
                // An entity may hold markup: then its text is read in place.
                if let Some((before, body, after)) = x.markup_entity(raw) {
                    if x.s.len() > 4 << 20 {
                        return Err("entities grow too much".into());
                    }
                    let _ = after;
                    let t = x.decode(before, 0)?;
                    if !t.is_empty() {
                        let n = p.new_node(doc, NewNode::Text(&t));
                        p.insert(parent, n, None);
                    }
                    parse_entity(p, &x, doc, parent, &body)?;
                    x.pos += raw.len() - after.len();
                    continue;
                }
                let t = x.decode(raw, 0)?;
                add_text(p, doc, parent, &t);
            }
            x.pos += e;
        }
    }
    if !open.is_empty() || !root_seen {
        return Err("unfinished document".into());
    }
    Ok(())
}

fn add_text<P: Pagina>(p: &mut P, doc: Node, parent: Node, t: &str) {
    if t.is_empty() {
        return;
    }
    if let Some(l) = p.last_child(parent).filter(|l| p.kind(*l) == Some(NodeKind::Text)) {
        let joined = p.data(l).to_string() + t;
        p.set_data(l, &joined);
        return;
    }
    let n = p.new_node(doc, NewNode::Text(t));
    p.insert(parent, n, None);
}

/// The content of an entity that holds markup: parsed as a small document, its nodes moved under `parent`.
fn parse_entity<P: Pagina>(p: &mut P, x: &Xml<'_>, doc: Node, parent: Node, body: &str) -> Res<()> {
    let mut decl = String::new();
    for (_, pre, ns) in &x.ns {
        if pre != "xml" && !decl.contains(&format!("xmlns{}{pre}=", if pre.is_empty() { "" } else { ":" })) {
            decl.push_str(&format!(" xmlns{}{pre}=\"{ns}\"", if pre.is_empty() { "" } else { ":" }));
        }
    }
    let tmp = p.new_document(false);
    parse_into(p, tmp, &format!("<r{decl}>{body}</r>"))?;
    let Some(root) = p.first_child(tmp) else { return Ok(()) };
    while let Some(c) = p.first_child(root) {
        p.remove(c);
        let mut n = Some(c);
        while let Some(m) = n {
            p.set_owner_document(m, doc);
            n = next_in_tree(p, m, c);
        }
        p.insert(parent, c, None);
    }
    Ok(())
}

pub fn is_name_start(c: char) -> bool {
    matches!(c, ':' | '_' | 'A'..='Z' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}'
        | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
}

pub fn is_name_char(c: char) -> bool {
    is_name_start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

pub fn is_name(s: &str) -> bool {
    s.starts_with(is_name_start) && s.chars().all(is_name_char)
}

/// "Char" of XML 1.0.
pub fn is_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

fn split(q: &str) -> Res<(&str, &str)> {
    match q.split_once(':') {
        None => Ok(("", q)),
        Some((a, b)) if !a.is_empty() && !b.is_empty() && !b.contains(':') && b.starts_with(is_name_start) => Ok((a, b)),
        _ => Err(format!("bad name {q}")),
    }
}

impl<'a> Xml<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }
    fn ws(&mut self) -> bool {
        let r = self.rest();
        let n = r.len() - r.trim_start_matches(is_ascii_ws).len();
        self.pos += n;
        n > 0
    }
    fn eat(&mut self, t: &str) -> Res<()> {
        if self.rest().starts_with(t) {
            self.pos += t.len();
            return Ok(());
        }
        Err(format!("'{t}' expected"))
    }
    fn name(&mut self) -> Res<String> {
        let r = self.rest();
        let e = r.find(|c| !is_name_char(c)).unwrap_or(r.len());
        if !is_name(&r[..e]) {
            return Err("name expected".into());
        }
        self.pos += e;
        Ok(r[..e].to_string())
    }
    fn quoted(&mut self) -> Res<String> {
        let r = self.rest();
        let q = r.chars().next().filter(|c| matches!(c, '"' | '\'')).ok_or("quote expected")?;
        let e = r[1..].find(q).ok_or("unfinished value")?;
        self.pos += e + 2;
        Ok(r[1..1 + e].to_string())
    }
    fn lookup(&self, prefix: &str) -> Res<String> {
        match self.ns.iter().rev().find(|n| n.1 == prefix) {
            Some(n) => Ok(n.2.clone()),
            None if prefix.is_empty() => Ok(String::new()),
            None => Err(format!("unknown prefix {prefix}")),
        }
    }
    fn doctype(&mut self) -> Res<(String, String, String)> {
        self.ws();
        let name = self.name()?;
        self.ws();
        let (mut public, mut system) = (String::new(), String::new());
        if self.rest().starts_with("PUBLIC") {
            self.pos += 6;
            self.ws();
            public = self.quoted()?;
            self.ws();
            system = self.quoted()?;
        } else if self.rest().starts_with("SYSTEM") {
            self.pos += 6;
            self.ws();
            system = self.quoted()?;
        }
        self.ws();
        if self.rest().starts_with('[') {
            self.pos += 1;
            loop {
                self.ws();
                let r = self.rest();
                if r.starts_with(']') {
                    self.pos += 1;
                    break;
                }
                if r.starts_with("<!ENTITY") {
                    self.pos += 8;
                    self.ws();
                    if self.rest().starts_with('%') {
                        return Err("parameter entities are not read".into());
                    }
                    let n = self.name()?;
                    self.ws();
                    if self.rest().starts_with(['"', '\'']) {
                        let v = self.quoted()?;
                        let v = char_refs(&v);
                        if !self.entities.iter().any(|e| e.0 == n) {
                            self.entities.push((n, v));
                        }
                    }
                    let e = self.rest().find('>').ok_or("unfinished declaration")?;
                    self.pos += e + 1;
                } else if r.starts_with("<!--") {
                    self.pos += r.find("-->").ok_or("unfinished comment")? + 3;
                } else if r.starts_with("<?") {
                    self.pos += r.find("?>").ok_or("unfinished instruction")? + 2;
                } else if r.starts_with("<!") {
                    self.pos += r.find('>').ok_or("unfinished declaration")? + 1;
                } else {
                    return Err("bad DOCTYPE".into());
                }
            }
            self.ws();
        }
        self.eat(">")?;
        // The XHTML document types bring the HTML character entities.
        if public.starts_with("-//W3C//DTD XHTML 1.") {
            self.entities.push(("nbsp".into(), "\u{a0}".into()));
        }
        Ok((name, public, system))
    }
    /// The first entity of `raw` that holds markup: (text before it, its content, text after it).
    fn markup_entity<'b>(&self, raw: &'b str) -> Option<(&'b str, String, &'b str)> {
        let mut from = 0;
        while let Some(i) = raw[from..].find('&').map(|i| i + from) {
            let e = raw[i..].find(';')? + i;
            let name = &raw[i + 1..e];
            if let Some((_, v)) = self.entities.iter().find(|x| x.0 == name).filter(|x| x.1.contains('<')) {
                return Some((&raw[..i], v.clone(), &raw[e + 1..]));
            }
            from = e;
        }
        None
    }
    fn decode(&self, s: &str, depth: usize) -> Res<String> {
        if !s.contains('&') {
            return Ok(s.to_string());
        }
        if depth > 8 {
            return Err("entities inside entities".into());
        }
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('&') {
            out.push_str(&rest[..i]);
            let e = rest[i..].find(';').ok_or("unfinished entity")? + i;
            let name = &rest[i + 1..e];
            match name {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ if name.starts_with('#') => out.push(char_ref(&name[1..]).ok_or("bad character reference")?),
                _ => {
                    let v = &self.entities.iter().find(|x| x.0 == name).ok_or_else(|| format!("unknown entity {name}"))?.1;
                    out.push_str(&self.decode(v, depth + 1)?);
                    if out.len() > 4 << 20 {
                        return Err("entities grow too much".into());
                    }
                }
            }
            rest = &rest[e + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

fn char_ref(s: &str) -> Option<char> {
    let n = match s.strip_prefix('x') {
        Some(h) => u32::from_str_radix(h, 16).ok()?,
        None => s.parse().ok()?,
    };
    char::from_u32(n).filter(|c| *c != '\0')
}

/// Character references are replaced when an entity is declared.
fn char_refs(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]);
        match rest[i..].find(';').and_then(|e| char_ref(&rest[i + 2..i + e]).map(|c| (c, i + e + 1))) {
            Some((c, next)) => {
                out.push(c);
                rest = &rest[next..];
            }
            None => {
                out.push_str("&#");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}
