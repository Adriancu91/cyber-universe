//! A small page tree of our own: enough to test the bridge without the real page engine (`web/`).

use crate::cookies;
use crate::html;
use crate::stil::Styles;
use crate::tree::*;
use crate::url::Url;
use crate::xml;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Attr {
    pub ns: Rc<str>,
    pub prefix: Rc<str>,
    pub local: Rc<str>,
    pub value: String,
}

#[derive(Clone, Debug)]
struct Item {
    kind: NodeKind,
    doc: Node,
    parent: Option<Node>,
    first: Option<Node>,
    last: Option<Node>,
    prev: Option<Node>,
    next: Option<Node>,
    ns: Rc<str>,
    prefix: Rc<str>,
    local: Rc<str>,
    /// Text, or the public id of a doctype.
    data: String,
    system_id: String,
    attrs: Vec<Attr>,
    content: Option<Node>,
    marks: String,
    checked: Option<bool>,
    html: bool,
    quirks: bool,
}

/// What a page wants from a WebSocket.
pub enum Wire {
    Open { id: u32, url: String, protocols: String, origin: String, from: cookies::From },
    Send { id: u32, data: Vec<u8>, binary: bool },
    Close { id: u32, code: u16, reason: String },
}

/// The outside world of the test page.
/// Fonts of the test runner: what `Pagina::add_font`, `drop_font` and `text_shape` are asked.
pub struct Letters {
    pub add: fn(u32, &str, &[u8]) -> bool,
    pub drop: fn(u32),
    pub shape: fn(&str, &str, f64, f64) -> Option<crate::tree::TextShape>,
}

#[derive(Default)]
pub struct World {
    pub url: String,
    pub now_ms: Option<fn() -> f64>,
    pub load: Option<fn(&str) -> Option<Resource>>,
    /// `Some` = scripts and frames are not loaded at once: what was asked waits here (the test answers with `Page::loaded`).
    pub loads: Option<Vec<(u32, String)>>,
    pub lines: Vec<String>,
    /// Exchanges that wait for their answer (the test gives it with `Page::response`).
    pub requests: Vec<Request>,
    /// The requests whose answer is not wanted any more.
    pub cancelled: Vec<u32>,
    pub cookies: cookies::Jar,
    /// A jar that is not only the page's, in place of `cookies`.
    pub jar: Option<fn(&mut dyn FnMut(&mut cookies::Jar))>,
    /// Where the page wanted to go, and the changes of its history.
    pub navigations: Vec<Navigation>,
    pub history: Vec<HistoryChange>,
    /// `Some` = scripts may open tabs: (number, the document shown).
    pub tabs: Option<Vec<(u32, Node)>>,
    /// What was asked of the sockets: (id, "open …" / "text …" / "close …").
    pub sockets: Vec<(u32, String)>,
    /// `Some` = the same for a test that has a real network.
    pub wires: Option<Vec<Wire>>,
    /// What sites keep with `indexedDB`: (origin, name) → bytes.
    pub databases: alloc::collections::BTreeMap<(String, String), Vec<u8>>,
    /// What the fields of the page were told to show.
    pub fields: Vec<(Node, Option<String>)>,
    /// The styles that animations have given to elements.
    pub animated: Vec<(Node, String)>,
    /// `set_animated_attribute`: the element, the attribute, its value now.
    pub moved: Vec<(Node, String, Option<String>)>,
    /// The headers with which the page came.
    pub headers: Vec<(String, String)>,
    /// The encoding in which it came ("" = UTF-8).
    pub encoding: String,
    /// When the way to the page began.
    pub began: Option<f64>,
    /// Everything comes through `requests` (`Pagina::requests_all`).
    pub all: bool,
    /// Answers a synchronous request.
    pub exchange: Option<fn(&Request) -> Option<Response>>,
    /// Decodes pictures (type, bytes) → width, height, pixels; what the images show is then kept.
    pub decode: Option<fn(&str, &[u8]) -> Option<(u32, u32, Vec<u8>)>>,
    pub shown: alloc::collections::BTreeMap<Node, Vec<u8>>,
    /// Letters for `<canvas>`: what `Pagina::text_shape` is asked.
    pub letters: Option<Letters>,
    /// `getComputedStyle` answers, for simple sheets (`stil.rs`).
    pub styled: bool,
    /// The size of a window in which everything scrolls without limits (our own tests; there is no layout here).
    pub window: Option<(f64, f64)>,
    pub scroll: Vec<(Option<Node>, (f64, f64))>,
}

impl World {
    fn with_jar(&mut self, f: &mut dyn FnMut(&mut cookies::Jar)) {
        match self.jar {
            Some(jar) => jar(f),
            None => f(&mut self.cookies),
        }
    }
}

pub struct Arbore {
    items: Vec<Item>,
    /// Places of forgotten nodes.
    free: Vec<Node>,
    empty: Rc<str>,
    html_ns: Rc<str>,
    /// Documents being read.
    parsers: Vec<(Node, html::Parser)>,
    /// An XML page is read at once; its scripts wait here, in document order.
    xml: Vec<(Node, String)>,
    scripts: Vec<(Node, Node)>,
    /// What the page's parser has inserted (`Some` while it works).
    log: Option<Vec<Node>>,
    parsed: Vec<Node>,
    /// An XML page is read at once: the nodes that come after the script it has stopped at.
    later: Vec<Node>,
    /// Line of the script that a parser has stopped at.
    line: u32,
    random: u64,
    styles: Styles,
    pub world: World,
}

impl Default for Arbore {
    fn default() -> Self {
        Arbore::new(true)
    }
}

impl Arbore {
    /// Nodes in use.
    pub fn count(&self) -> usize {
        self.items.len() - self.free.len()
    }

    /// A page with an empty document (node 0).
    pub fn new(html: bool) -> Self {
        let mut a = Arbore { items: Vec::new(), free: Vec::new(), empty: "".into(), html_ns: HTML_NS.into(), parsers: Vec::new(), xml: Vec::new(), scripts: Vec::new(), log: None, parsed: Vec::new(), later: Vec::new(), line: 1, random: 0x9E37_79B9_7F4A_7C15, styles: Styles::default(), world: World::default() };
        a.new_document(html);
        a
    }

    /// Starts reading `text` as the HTML source of the page; `parser_resume` does the work.
    pub fn open(&mut self, text: &str) {
        self.parsers.push((0, html::Parser::new(text.strip_prefix('\u{feff}').unwrap_or(text), 0, None)));
    }

    /// The same with only the beginning of the source; the rest: `parser_feed(0, …)`, then `Page::more`.
    pub fn open_beginning(&mut self, text: &str) {
        self.open_part(0, text.strip_prefix('\u{feff}').unwrap_or(text));
    }

    /// Starts reading `text` as an XML page (XHTML, SVG).
    pub fn open_xml(&mut self, text: &str) {
        self.xml.push((0, text.to_string()));
    }

    fn intern(&self, s: &str) -> Rc<str> {
        if s.is_empty() {
            self.empty.clone()
        } else if s == HTML_NS {
            self.html_ns.clone()
        } else {
            s.into()
        }
    }

    fn at(&self, n: Node) -> Option<&Item> {
        self.items.get(n as usize)
    }

    fn at_mut(&mut self, n: Node) -> Option<&mut Item> {
        self.items.get_mut(n as usize)
    }

    fn push(&mut self, kind: NodeKind, doc: Node) -> (Node, &mut Item) {
        let e = self.empty.clone();
        let item = Item {
            kind,
            doc,
            parent: None,
            first: None,
            last: None,
            prev: None,
            next: None,
            ns: e.clone(),
            prefix: e.clone(),
            local: e,
            data: String::new(),
            system_id: String::new(),
            attrs: Vec::new(),
            content: None,
            marks: String::new(),
            checked: None,
            html: false,
            quirks: false,
        };
        let at = match self.free.pop() {
            Some(n) if (n as usize) < self.items.len() => n as usize,
            _ => {
                self.items.push(item.clone());
                self.items.len() - 1
            }
        };
        self.items[at] = item;
        (at as Node, &mut self.items[at])
    }
}

/// The size written at the beginning of an image; nothing is drawn here.
fn image_size(b: &[u8]) -> Option<(f64, f64)> {
    let be = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as f64);
    let le = |i: usize| Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as f64);
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some((be(16)? * 65536.0 + be(18)?, be(20)? * 65536.0 + be(22)?)),
        [b'G', b'I', b'F', b'8', ..] => Some((le(6)?, le(8)?)),
        [b'B', b'M', ..] => Some((le(18)?, le(22)?)),
        [0xff, 0xd8, ..] => {
            let mut i = 2;
            loop {
                let (mark, kind) = (*b.get(i)?, *b.get(i + 1)?);
                if mark != 0xff {
                    return None;
                }
                if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
                    return Some((be(i + 7)?, be(i + 5)?));
                }
                i += 2 + be(i + 2)? as usize;
            }
        }
        _ => {
            let t = core::str::from_utf8(b).ok()?;
            let svg = &t[t.find("<svg")?..];
            let tag = &svg[..svg.find('>')?];
            if !tag.contains("http://www.w3.org/2000/svg") {
                return None;
            }
            let part = |n: &str| tag.split_once(n).and_then(|x| x.1.split(['"', '\'']).nth(1)).and_then(|v| v.trim_end_matches("px").parse::<f64>().ok());
            Some((part(" width=").unwrap_or(300.0), part(" height=").unwrap_or(150.0)))
        }
    }
}

impl Pagina for Arbore {
    fn forget(&mut self, n: Node) {
        let mut todo = alloc::vec![n];
        while let Some(x) = todo.pop() {
            let mut c = self.first_child(x);
            while let Some(y) = c {
                todo.push(y);
                c = self.next_sibling(y);
            }
            let empty = self.empty.clone();
            if let Some(i) = self.at_mut(x) {
                *i = Item { kind: NodeKind::Comment, doc: 0, parent: None, first: None, last: None, prev: None, next: None, ns: empty.clone(), prefix: empty.clone(), local: empty, data: String::new(), system_id: String::new(), attrs: Vec::new(), content: None, marks: String::new(), checked: None, html: false, quirks: false };
                self.free.push(x);
            }
        }
    }
    fn set_marks(&mut self, el: Node, words: &str) {
        if let Some(i) = self.at_mut(el) {
            i.marks = words.to_string();
        }
    }
    fn marks(&self, el: Node) -> &str {
        self.at(el).map_or("", |i| &i.marks)
    }
    fn set_field(&mut self, el: Node, value: Option<&str>, checked: Option<bool>, _indeterminate: bool) {
        if let Some(i) = self.at_mut(el) {
            i.checked = checked;
            self.world.fields.push((el, value.map(String::from)));
        }
    }
    fn field_text(&self, el: Node) -> Option<&str> {
        self.world.fields.iter().rev().find(|f| f.0 == el)?.1.as_deref()
    }
    fn field_checked(&self, el: Node) -> Option<bool> {
        self.at(el).and_then(|i| i.checked)
    }
    fn database(&mut self, origin: &str, prefix: &str) -> Option<Vec<(String, Vec<u8>)>> {
        Some(self.world.databases.iter().filter(|(k, _)| k.0 == origin && k.1.starts_with(prefix)).map(|(k, v)| (k.1.clone(), v.clone())).collect())
    }
    fn set_database(&mut self, origin: &str, name: &str, value: Option<&[u8]>) {
        let key = (origin.to_string(), name.to_string());
        match value {
            Some(v) => self.world.databases.insert(key, v.to_vec()),
            None => self.world.databases.remove(&key),
        };
    }
    fn drop_database(&mut self, origin: &str, prefix: &str) {
        self.world.databases.retain(|k, _| k.0 != origin || !k.1.starts_with(prefix));
    }
    fn viewport(&self) -> (f64, f64) {
        self.world.window.unwrap_or((1024.0, 768.0))
    }
    fn scroll(&self, el: Option<Node>) -> (f64, f64) {
        self.world.scroll.iter().find(|s| s.0 == el).map_or((0.0, 0.0), |s| s.1)
    }
    fn set_scroll(&mut self, el: Option<Node>, x: f64, y: f64) {
        if self.world.window.is_some() {
            self.world.scroll.retain(|s| s.0 != el);
            self.world.scroll.push((el, (x.max(0.0), y.max(0.0))));
        }
    }
    fn document(&self) -> Node {
        0
    }
    fn kind(&self, n: Node) -> Option<NodeKind> {
        self.at(n).map(|i| i.kind)
    }
    fn parent(&self, n: Node) -> Option<Node> {
        self.at(n)?.parent
    }
    fn first_child(&self, n: Node) -> Option<Node> {
        self.at(n)?.first
    }
    fn last_child(&self, n: Node) -> Option<Node> {
        self.at(n)?.last
    }
    fn next_sibling(&self, n: Node) -> Option<Node> {
        self.at(n)?.next
    }
    fn prev_sibling(&self, n: Node) -> Option<Node> {
        self.at(n)?.prev
    }
    fn owner_document(&self, n: Node) -> Node {
        self.at(n).map_or(0, |i| i.doc)
    }
    fn is_html_document(&self, doc: Node) -> bool {
        self.at(doc).is_some_and(|i| i.html)
    }
    fn is_quirks(&self, doc: Node) -> bool {
        self.at(doc).is_some_and(|i| i.quirks)
    }
    fn set_quirks(&mut self, doc: Node, quirks: bool) {
        if let Some(i) = self.at_mut(doc) {
            i.quirks = quirks;
        }
    }
    fn namespace(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.ns)
    }
    fn prefix(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.prefix)
    }
    fn local_name(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.local)
    }
    fn data(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.data)
    }
    fn doctype_ids(&self, n: Node) -> (&str, &str) {
        self.at(n).map_or(("", ""), |i| (&i.data, &i.system_id))
    }
    fn attr_count(&self, el: Node) -> usize {
        self.at(el).map_or(0, |i| i.attrs.len())
    }
    fn attr_at(&self, el: Node, i: usize) -> Option<AttrRef<'_>> {
        self.at(el)?.attrs.get(i).map(|a| AttrRef { ns: &a.ns, prefix: &a.prefix, local: &a.local, value: &a.value })
    }

    fn new_document(&mut self, html: bool) -> Node {
        let (id, i) = self.push(NodeKind::Document, 0);
        i.doc = id;
        i.html = html;
        id
    }

    fn new_node(&mut self, doc: Node, what: NewNode<'_>) -> Node {
        let (n, template) = match what {
            NewNode::Element { ns, prefix, local } => {
                let (ns, prefix, local) = (self.intern(ns), self.intern(prefix), self.intern(local));
                let template = &*ns == HTML_NS && &*local == "template";
                let (n, i) = self.push(NodeKind::Element, doc);
                (i.ns, i.prefix, i.local) = (ns, prefix, local);
                (n, template)
            }
            NewNode::Text(s) => {
                let (n, i) = self.push(NodeKind::Text, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::CData(s) => {
                let (n, i) = self.push(NodeKind::CData, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::Comment(s) => {
                let (n, i) = self.push(NodeKind::Comment, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::Pi { target, data } => {
                let (n, i) = self.push(NodeKind::Pi, doc);
                i.local = target.into();
                i.data = data.to_string();
                (n, false)
            }
            NewNode::Doctype { name, public_id, system_id } => {
                let (n, i) = self.push(NodeKind::Doctype, doc);
                i.local = name.into();
                i.data = public_id.to_string();
                i.system_id = system_id.to_string();
                (n, false)
            }
            NewNode::Fragment => (self.push(NodeKind::Fragment, doc).0, false),
        };
        if template {
            let (c, _) = self.push(NodeKind::Fragment, doc);
            if let Some(i) = self.at_mut(n) {
                i.content = Some(c);
            }
        }
        n
    }

    fn insert(&mut self, parent: Node, child: Node, before: Option<Node>) {
        if self.at(parent).is_none() || self.at(child).is_none_or(|c| c.parent.is_some()) || parent == child {
            return;
        }
        if let Some(l) = &mut self.log {
            l.push(child);
        }
        let before = before.filter(|b| self.parent(*b) == Some(parent));
        let prev = match before {
            Some(b) => self.prev_sibling(b),
            None => self.last_child(parent),
        };
        if let Some(c) = self.at_mut(child) {
            (c.parent, c.prev, c.next) = (Some(parent), prev, before);
        }
        match prev.and_then(|p| self.at_mut(p)) {
            Some(p) => p.next = Some(child),
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.first = Some(child);
                }
            }
        }
        match before.and_then(|b| self.at_mut(b)) {
            Some(b) => b.prev = Some(child),
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.last = Some(child);
                }
            }
        }
    }

    fn remove(&mut self, child: Node) {
        let Some(c) = self.at_mut(child) else { return };
        let Some(parent) = c.parent.take() else { return };
        let (prev, next) = (c.prev.take(), c.next.take());
        match prev.and_then(|p| self.at_mut(p)) {
            Some(p) => p.next = next,
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.first = next;
                }
            }
        }
        match next.and_then(|n| self.at_mut(n)) {
            Some(n) => n.prev = prev,
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.last = prev;
                }
            }
        }
    }

    fn set_owner_document(&mut self, n: Node, doc: Node) {
        if let Some(i) = self.at_mut(n) {
            i.doc = doc;
        }
    }
    fn set_data(&mut self, n: Node, data: &str) {
        if let Some(i) = self.at_mut(n) {
            i.data = data.to_string();
        }
    }
    fn set_attr(&mut self, el: Node, ns: &str, prefix: &str, local: &str, value: &str) {
        let (rns, rprefix) = (self.intern(ns), self.intern(prefix));
        let Some(i) = self.at_mut(el) else { return };
        match i.attrs.iter_mut().find(|a| &*a.local == local && &*a.ns == ns) {
            Some(a) => a.value = value.to_string(),
            None => i.attrs.push(Attr { ns: rns, prefix: rprefix, local: local.into(), value: value.to_string() }),
        }
    }
    fn remove_attr(&mut self, el: Node, ns: &str, local: &str) {
        if let Some(i) = self.at_mut(el) {
            i.attrs.retain(|a| !(&*a.local == local && &*a.ns == ns));
        }
    }
    fn template_content(&mut self, el: Node) -> Option<Node> {
        self.at(el)?.content
    }
    fn attach_shadow(&mut self, el: Node) -> Option<Node> {
        let doc = self.owner_document(el);
        Some(self.push(NodeKind::Fragment, doc).0)
    }

    fn parse_fragment(&mut self, context: Node, html: &str) -> Node {
        let doc = self.owner_document(context);
        let frag = self.new_node(doc, NewNode::Fragment);
        let ctx = (self.namespace(context).to_string(), self.local_name(context).to_string());
        let mut p = html::Parser::new(html, doc, Some((frag, ctx)));
        while let ParserStop::Script(_) = p.run(self) {}
        frag
    }

    fn parse_document(&mut self, doc: Node, text: &str) -> Result<(), String> {
        if self.is_html_document(doc) {
            let mut p = html::Parser::new(text, doc, None);
            while let ParserStop::Script(_) = p.run(self) {}
            Ok(())
        } else {
            xml::parse_into(self, doc, text)
        }
    }

    fn open_document(&mut self, doc: Node, text: &str) {
        self.parsers.retain(|x| x.0 != doc);
        if self.is_html_document(doc) {
            self.parsers.push((doc, html::Parser::new(text, doc, None)));
        } else {
            self.xml.push((doc, text.to_string()));
        }
    }

    fn open_part(&mut self, doc: Node, text: &str) -> bool {
        if !self.is_html_document(doc) {
            return false;
        }
        self.open_document(doc, "");
        self.parser_feed(doc, text, false);
        true
    }

    fn parser_feed(&mut self, doc: Node, text: &str, last: bool) {
        if let Some((_, p)) = self.parsers.iter_mut().find(|x| x.0 == doc) {
            p.feed(text, last);
        }
    }

    fn parser_rest(&self, doc: Node) -> Option<String> {
        Some(self.parsers.iter().find(|x| x.0 == doc)?.1.rest().iter().collect())
    }

    fn parser_inserted(&mut self) -> Vec<Node> {
        core::mem::take(&mut self.parsed)
    }

    fn parser_resume(&mut self, doc: Node) -> ParserStop {
        if let Some(i) = self.xml.iter().position(|x| x.0 == doc) {
            let (_, t) = self.xml.remove(i);
            self.log = Some(Vec::new());
            let r = xml::parse_into(self, doc, &t);
            self.parsed.extend(self.log.take().unwrap_or_default());
            if let Err(e) = r {
                self.log(&e);
                // A page that is not XML at all shows the error.
                let mut c = self.first_child(doc);
                while let Some(x) = c.filter(|x| self.kind(*x) != Some(NodeKind::Element)) {
                    c = self.next_sibling(x);
                }
                if c.is_none() {
                    let el = self.new_node(doc, NewNode::Element { ns: HTML_NS, prefix: "", local: "parsererror" });
                    let t = self.new_node(doc, NewNode::Text(&e));
                    self.insert(el, t, None);
                    self.insert(doc, el, None);
                }
            }
            let first = self.scripts.len();
            let mut n = Some(doc);
            while let Some(x) = n {
                if self.local_name(x) == "script" && self.kind(x) == Some(NodeKind::Element) {
                    self.scripts.push((doc, x));
                }
                n = next_in_tree(self, x, doc);
            }
            self.scripts[first..].reverse();
        }
        self.parsed.append(&mut self.later);
        if let Some(i) = self.scripts.iter().rposition(|x| x.0 == doc) {
            let s = self.scripts.remove(i).1;
            self.line = 1;
            if let Some(k) = self.parsed.iter().position(|n| *n == s) {
                self.later = self.parsed.split_off(k + 1);
            }
            return ParserStop::Script(s);
        }
        let Some(i) = self.parsers.iter().position(|x| x.0 == doc) else { return ParserStop::End };
        let (_, mut p) = self.parsers.remove(i);
        self.log = Some(Vec::new());
        let stop = p.run(self);
        self.line = p.script_line();
        self.parsed.extend(self.log.take().unwrap_or_default());
        if stop != ParserStop::End {
            self.parsers.push((doc, p));
        }
        stop
    }

    fn set_style_sheet(&mut self, owner: Node, css: &str) {
        let mut then = String::new();
        let mut c = self.first_child(owner);
        while let Some(x) = c.filter(|_| self.local_name(owner) == "style") {
            then.push_str(self.data(x));
            c = self.next_sibling(x);
        }
        self.styles.given.insert(owner, (then, css.to_string()));
    }
    fn forbid_style(&mut self, el: Node, forbidden: bool) {
        self.styles.forbidden.retain(|x| *x != el);
        if forbidden {
            self.styles.forbidden.push(el);
        }
    }
    fn computed_style(&mut self, el: Node, property: &str) -> Option<String> {
        if !self.world.styled {
            return None;
        }
        let mut s = core::mem::take(&mut self.styles);
        let v = s.computed(self, el, property);
        self.styles = s;
        v
    }

    fn script_line(&self, _script: Node) -> u32 {
        self.line
    }

    fn parser_write(&mut self, doc: Node, what: Written<'_>) -> Option<ParserStop> {
        let i = self.parsers.iter().position(|x| x.0 == doc)?;
        let (_, mut p) = self.parsers.remove(i);
        self.log = Some(Vec::new());
        let stop = p.write(self, what);
        self.parsed.extend(self.log.take().unwrap_or_default());
        self.parsers.push((doc, p));
        Some(stop)
    }

    /// There is no layout here: every element of the body fills the page, so the last one is on top.
    fn hit_test(&mut self, _x: f64, _y: f64) -> Vec<Node> {
        let mut out = Vec::new();
        let mut n = Some(0);
        while let Some(x) = n {
            let hidden = self.kind(x) == Some(NodeKind::Element) && matches!(self.local_name(x), "head" | "script" | "style" | "template" | "noscript");
            if self.kind(x) == Some(NodeKind::Element) && !hidden {
                out.push(x);
            }
            n = if hidden { next_skipping(self, x, 0) } else { next_in_tree(self, x, 0) };
        }
        out.reverse();
        out
    }

    fn url(&self) -> String {
        if self.world.url.is_empty() { "about:blank".into() } else { self.world.url.clone() }
    }
    fn now_ms(&mut self) -> f64 {
        self.world.now_ms.map_or(0.0, |f| f())
    }
    /// SplitMix64 (public domain algorithm), mixed with the clock.
    fn random_u64(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ (self.now_ms() as u64) << 20;
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn log(&mut self, text: &str) {
        self.world.lines.push(text.to_string());
    }
    fn page_headers(&self) -> Vec<(String, String)> {
        self.world.headers.clone()
    }
    fn navigation_began(&self) -> Option<f64> {
        self.world.began
    }
    fn encoding(&self) -> String {
        if self.world.encoding.is_empty() { "UTF-8".into() } else { self.world.encoding.clone() }
    }
    fn requests_all(&self) -> bool {
        self.world.all
    }
    // (The rules of films are ours; here nobody sees or hears them.)
    fn can_play(&self, mime: &str) -> u8 {
        if self.world.all { crate::media::known(mime) } else { 0 }
    }
    fn open_media(&mut self, _el: Node, _url: &str, file: &[u8]) -> Option<crate::media::Media> {
        crate::media::read(file)
    }
    fn show_image(&mut self, el: Node, _url: &str, content_type: &str, bytes: &[u8]) -> Option<(f64, f64)> {
        self.world.shown.remove(&el);
        if let Some(decode) = self.world.decode {
            if matches!(bytes, [0x89, b'P', ..] | [b'G', b'I', b'F', ..]) {
                let (w, h, _) = decode(content_type, bytes)?;
                self.world.shown.insert(el, bytes.to_vec());
                return Some((w as f64, h as f64));
            }
        }
        image_size(bytes)
    }
    fn picture_of(&mut self, el: Node) -> Option<(u32, u32, Vec<u8>)> {
        let b = self.world.shown.get(&el)?;
        self.world.decode?("", b)
    }
    fn set_animated_style(&mut self, el: Node, style: &str) {
        if self.world.animated.len() < 1000 {
            self.world.animated.push((el, style.into()));
        }
    }
    fn set_animated_attribute(&mut self, el: Node, name: &str, value: Option<&str>) {
        if self.world.moved.len() < 1000 {
            self.world.moved.push((el, name.into(), value.map(String::from)));
        }
    }
    fn loads_fonts(&self) -> bool {
        self.world.letters.is_none()
    }
    fn add_font(&mut self, number: u32, family: &str, _descriptors: &str, bytes: &[u8]) -> bool {
        match &self.world.letters {
            Some(l) => (l.add)(number, family, bytes),
            None => bytes.len() > 100,
        }
    }
    fn drop_font(&mut self, number: u32) {
        if let Some(l) = &self.world.letters {
            (l.drop)(number);
        }
    }
    fn decode_picture(&mut self, content_type: &str, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        self.world.decode?(content_type, bytes)
    }
    fn text_shape(&mut self, font: &str, text: &str, letter: f64, word: f64) -> crate::tree::TextShape {
        if let Some(t) = self.world.letters.as_ref().and_then(|f| (f.shape)(font, text, letter, word)) {
            return t;
        }
        crate::tree::guess_text(font, text, letter, word)
    }
    fn cookies(&mut self, url: &str) -> String {
        self.cookies_from(url, cookies::From::SameSite)
    }
    fn cookies_from(&mut self, url: &str, from: cookies::From) -> String {
        let now = self.now_ms();
        let mut out = String::new();
        if let Some(u) = Url::parse(url, None) {
            self.world.with_jar(&mut |j| out = j.get(&u, false, from, now));
        }
        out
    }
    fn set_cookie(&mut self, url: &str, text: &str) {
        self.set_cookie_from(url, text, cookies::From::SameSite)
    }
    fn set_cookie_from(&mut self, url: &str, text: &str, from: cookies::From) {
        let now = self.now_ms();
        if let Some(u) = Url::parse(url, None) {
            self.world.with_jar(&mut |j| { j.set(&u, text, false, from, now); });
        }
    }
    fn navigate(&mut self, n: Navigation) {
        self.world.navigations.push(n);
    }
    fn open_tab(&mut self, tab: u32, _by_user: bool) -> bool {
        match &mut self.world.tabs {
            Some(l) => {
                l.push((tab, 0));
                true
            }
            None => false,
        }
    }
    fn tab_shows(&mut self, tab: u32, doc: Node) {
        for t in self.world.tabs.iter_mut().flatten().filter(|t| t.0 == tab) {
            t.1 = doc;
        }
    }
    fn close_tab(&mut self, tab: u32) {
        if let Some(l) = &mut self.world.tabs {
            l.retain(|t| t.0 != tab);
        }
    }
    fn history_changed(&mut self, c: HistoryChange) {
        self.world.history.push(c);
    }
    fn socket_open(&mut self, id: u32, url: &str, protocols: &str, _origin: &str) {
        self.world.sockets.push((id, format!("open {url} {protocols}")));
    }
    fn socket_open_from(&mut self, id: u32, url: &str, protocols: &str, origin: &str, from: cookies::From) {
        match &mut self.world.wires {
            Some(w) => w.push(Wire::Open { id, url: url.into(), protocols: protocols.into(), origin: origin.into(), from }),
            None => self.socket_open(id, url, protocols, origin),
        }
    }
    fn socket_send(&mut self, id: u32, data: &[u8], binary: bool) {
        if let Some(w) = &mut self.world.wires {
            return w.push(Wire::Send { id, data: data.to_vec(), binary });
        }
        self.world.sockets.push((id, format!("{} {}", if binary { "bytes" } else { "text" }, String::from_utf8_lossy(data))));
    }
    fn socket_close(&mut self, id: u32, code: u16, reason: &str) {
        if let Some(w) = &mut self.world.wires {
            return w.push(Wire::Close { id, code, reason: reason.into() });
        }
        self.world.sockets.push((id, format!("close {code} {reason}")));
    }
    fn request(&mut self, r: Request) {
        self.world.requests.push(r);
    }
    fn cancel_request(&mut self, id: u32) {
        self.world.requests.retain(|r| r.id != id);
        self.world.cancelled.push(id);
    }
    fn request_now(&mut self, r: Request) -> Option<Response> {
        self.world.exchange.and_then(|f| f(&r))
    }
    fn load_later(&mut self, id: u32, url: &str) -> bool {
        match &mut self.world.loads {
            Some(l) => {
                l.push((id, url.to_string()));
                true
            }
            None => false,
        }
    }

    fn load(&mut self, url: &str) -> Option<Resource> {
        self.world.load.and_then(|f| f(url))
    }
}
