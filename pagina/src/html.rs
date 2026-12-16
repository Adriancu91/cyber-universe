//! The HTML reader of the test page (`arbore.rs`). It follows the HTML Standard's parsing section for ordinary
//! pages (implied tags, tables, raw text, SVG / MathML) but not its full error recovery: the browser's real
//! parser lives in `web/` and passes html5lib-tests. It works on any `Pagina`, only through the trait.

use crate::{encoding, entity_table};
use crate::tree::*;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub struct Parser {
    src: Vec<char>,
    pos: usize,
    doc: Node,
    /// A fragment that goes inside the body: no head, no body of its own.
    part: bool,
    /// Fragment mode: the fragment under construction and the (namespace, local name) of the context element.
    frag: Option<(Node, (String, String))>,
    stack: Vec<Open>,
    mode: Mode,
    head: Option<Node>,
    done: bool,
    /// More of the text will come (`feed`).
    open: bool,
    /// The last piece ended with a CR: a LF that follows belongs to it.
    cr: bool,
    /// After `<plaintext>`: all the rest is text.
    plain: bool,
    text: String,
    last_closed: Closed,
    /// (place, line) of the text of the last script.
    script_at: (usize, u32),
    /// Where `document.write` puts its text, counted from the end; one for each script that runs inside another's writing.
    points: Vec<usize>,
    /// A written script waits: nothing more is read.
    blocked: bool,
    /// Depth limit of the stack of open elements: deeper elements become siblings.
    max_depth: usize,
}

#[derive(Clone)]
struct Open {
    node: Node,
    /// Where children go (the content of a `template`).
    inner: Node,
    html: bool,
    ns: &'static str,
    name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    AfterHead,
    InBody,
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    self_closing: bool,
}

enum Token {
    Start(Tag),
    End(String),
    Comment(String),
    Doctype(String, Option<String>, Option<String>),
}

const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track",
    "wbr",
];
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "center", "details", "dialog", "dir", "div", "dl", "fieldset", "figcaption", "figure", "footer",
    "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "main", "menu", "nav", "ol", "p", "pre", "listing", "search", "section",
    "summary", "table", "ul", "plaintext", "xmp", "li", "dd", "dt",
];
const HEAD_TAGS: &[&str] = &["base", "basefont", "bgsound", "link", "meta", "title", "noscript", "noframes", "style", "script", "template"];
const TABLE_PARTS: &[&str] = &["caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr"];
const BREAKOUT: &[&str] = &[
    "b", "big", "blockquote", "body", "br", "center", "code", "dd", "div", "dl", "dt", "em", "embed", "h1", "h2", "h3", "h4", "h5", "h6", "head",
    "hr", "i", "img", "li", "listing", "menu", "meta", "nobr", "ol", "p", "pre", "ruby", "s", "small", "span", "strong", "strike", "sub", "sup",
    "table", "tt", "u", "ul", "var",
];
/// Elements that stop the search for an open element ("in scope").
const SCOPE: &[&str] = &["applet", "caption", "html", "table", "td", "th", "marquee", "object", "select", "template"];
/// HTML 13.2.6.1, "adjust SVG attributes"
const SVG_ATTRS: &[&str] = &[
    "attributeName", "attributeType", "baseFrequency", "baseProfile", "calcMode", "clipPathUnits", "diffuseConstant",
    "edgeMode", "filterUnits", "glyphRef", "gradientTransform", "gradientUnits", "kernelMatrix", "kernelUnitLength",
    "keyPoints", "keySplines", "keyTimes", "lengthAdjust", "limitingConeAngle", "markerHeight", "markerUnits",
    "markerWidth", "maskContentUnits", "maskUnits", "numOctaves", "pathLength", "patternContentUnits",
    "patternTransform", "patternUnits", "pointsAtX", "pointsAtY", "pointsAtZ", "preserveAlpha", "preserveAspectRatio",
    "primitiveUnits", "refX", "refY", "repeatCount", "repeatDur", "requiredExtensions", "requiredFeatures",
    "specularConstant", "specularExponent", "spreadMethod", "startOffset", "stdDeviation", "stitchTiles",
    "surfaceScale", "systemLanguage", "tableValues", "targetX", "targetY", "textLength", "viewBox", "viewTarget",
    "xChannelSelector", "yChannelSelector", "zoomAndPan",
];
const SVG_NAMES: &[&str] = &[
    "altGlyph", "altGlyphDef", "altGlyphItem", "animateColor", "animateMotion", "animateTransform", "clipPath", "feBlend", "feColorMatrix",
    "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood",
    "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight",
    "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence", "foreignObject", "glyphRef", "linearGradient", "radialGradient", "textPath",
];

fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// A tag with a file of its own, found by `ahead`: its name ("svg:…" inside `<svg>`, "/picture" for the end of one) and
/// its attributes.
pub type Ahead = (String, Vec<(String, String)>);

/// Looks through text that the parser has not reached yet (HTML 13.2.6.4.7 "speculative HTML parsing"), without making
/// anything of it: the tags that bring files, and those that say how.
pub fn ahead(text: &str) -> Vec<Ahead> {
    let mut p = Parser::new(text, 0, None);
    let mut out = Vec::new();
    // For each open `template`: does its content count (`shadowrootmode`)?
    let mut templates: Vec<bool> = Vec::new();
    // Inside `<svg>` / `<math>`.
    let mut foreign = "";
    let mut body = false;
    while p.pos < p.src.len() {
        if p.src[p.pos] != '<' {
            p.pos += 1;
            continue;
        }
        let at = p.pos;
        match p.tag() {
            Some(Token::Start(t)) => {
                let name = t.name.as_str();
                let shown = templates.iter().all(|x| *x);
                let raw = matches!(name, "script" | "style" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript");
                if !foreign.is_empty() {
                    if BREAKOUT.contains(&name) || name == "font" && t.attrs.iter().any(|a| matches!(a.0.as_str(), "color" | "face" | "size")) {
                        foreign = "";
                    } else {
                        if foreign == "svg" && shown && matches!(name, "script" | "image") {
                            out.push((format!("svg:{name}"), t.attrs));
                        }
                        continue;
                    }
                }
                if !body && !matches!(name, "html" | "head" | "title" | "base" | "link" | "meta" | "style" | "script" | "noscript" | "template") && templates.is_empty() {
                    body = true;
                    out.push(("body".into(), Vec::new()));
                }
                match name {
                    "svg" | "math" if !t.self_closing => foreign = if name == "svg" { "svg" } else { "math" },
                    "plaintext" => break,
                    "template" => templates.push(t.attrs.iter().any(|a| a.0 == "shadowrootmode" && matches!(a.1.to_ascii_lowercase().as_str(), "open" | "closed"))),
                    // (What is said about the whole page does not count inside a shadow tree.)
                    "base" | "meta" if !templates.is_empty() => {}
                    "script" | "link" | "img" | "image" | "picture" | "source" | "video" | "input" | "base" | "meta" if shown => {
                        let name = if name == "image" { "img" } else { name };
                        out.push((name.into(), t.attrs));
                    }
                    _ => {}
                }
                if raw {
                    let end: Vec<char> = ("</".to_string() + &t.name).chars().collect();
                    let rest = &p.src[p.pos..];
                    match rest.windows(end.len()).position(|w| w[0] == '<' && w.iter().zip(&end).all(|(a, b)| a.eq_ignore_ascii_case(b))) {
                        Some(i) => p.pos += i,
                        None => break,
                    }
                }
            }
            Some(Token::End(n)) => match n.as_str() {
                "template" => {
                    templates.pop();
                }
                "svg" | "math" => foreign = "",
                "picture" => out.push(("/picture".into(), Vec::new())),
                _ => {}
            },
            _ => p.pos = p.pos.max(at + 1),
        }
        p.text.clear();
    }
    out
}

impl Parser {
    pub fn new(text: &str, doc: Node, frag: Option<(Node, (String, String))>) -> Self {
        let mode = match &frag {
            // The inside of `<html>`: a head and a body.
            Some((_, (ns, name))) if ns == HTML_NS && name == "html" => Mode::BeforeHead,
            Some(_) => Mode::InBody,
            None => Mode::Initial,
        };
        let part = mode == Mode::InBody;
        let mut new = Parser { src: Vec::new(), pos: 0, doc, part, frag, stack: Vec::new(), mode, head: None, done: false, open: false, cr: false, plain: false, text: String::new(), last_closed: Closed::default(), script_at: (0, 1), points: Vec::new(), blocked: false, max_depth: 512 };
        new.feed(text, true);
        new
    }

    /// The next piece of the text; `last` = there is no other.
    pub fn feed(&mut self, text: &str, last: bool) {
        let before = self.src.len();
        self.src.reserve(text.len());
        for c in text.chars() {
            match c {
                '\n' if self.cr => {}
                '\r' => self.src.push('\n'),
                c => self.src.push(c),
            }
            self.cr = c == '\r';
        }
        // (The places where scripts write are counted from the end.)
        let more = self.src.len() - before;
        self.points.iter_mut().for_each(|p| *p += more);
        self.open = !last;
    }

    /// What has not been read yet.
    pub fn rest(&self) -> &[char] {
        self.src.get(self.pos..).unwrap_or(&[])
    }

    /// The line on which the script that it has stopped at begins.
    pub fn script_line(&self) -> u32 {
        self.script_at.1
    }

    /// Reads until a script ends or the text does.
    pub fn run<P: Pagina>(&mut self, p: &mut P) -> ParserStop {
        self.points.clear();
        self.blocked = false;
        if let Some((_, (ns, name))) = &self.frag {
            // The context element decides how its text is read.
            if self.pos == 0 && ns == HTML_NS {
                let raw = match name.as_str() {
                    "title" | "textarea" => Some(true),
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" | "script" | "noscript" | "plaintext" => Some(false),
                    _ => None,
                };
                if let Some(decode) = raw {
                    let all: String = self.src.iter().collect();
                    self.pos = self.src.len();
                    let t = if decode { decode_entities(&all, false) } else { all };
                    self.add_text(p, &t);
                }
            }
        }
        while !self.done {
            if self.open && !self.whole() {
                self.flush(p);
                return ParserStop::More;
            }
            if self.pos >= self.src.len() {
                self.flush(p);
                self.finish(p);
                self.done = true;
                break;
            }
            if let Some(script) = self.step(p) {
                return ParserStop::Script(script);
            }
        }
        ParserStop::End
    }

    /// See `Pagina::parser_write`.
    pub fn write<P: Pagina>(&mut self, p: &mut P, what: Written<'_>) -> ParserStop {
        match what {
            Written::Text(t) => {
                if self.points.is_empty() {
                    self.points.push(self.src.len().saturating_sub(self.pos));
                }
                let at = self.src.len().saturating_sub(self.points.last().copied().unwrap_or(0)).max(self.pos);
                self.src.splice(at..at, t.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else { c }));
                if self.blocked {
                    return ParserStop::End;
                }
            }
            Written::Go => {
                self.points.pop();
            }
            Written::Block => {
                self.points.pop();
                self.blocked = true;
                return ParserStop::End;
            }
        }
        let Some(after) = self.points.last().copied() else { return ParserStop::End };
        // What follows the insertion point is put aside.
        let rest = self.src.split_off(self.src.len().saturating_sub(after).max(self.pos).min(self.src.len()));
        let mut stop = ParserStop::End;
        while self.whole() {
            if let Some(s) = self.step(p) {
                stop = ParserStop::Script(s);
                break;
            }
        }
        self.flush(p);
        self.src.extend(rest);
        if stop != ParserStop::End {
            self.points.push(self.src.len().saturating_sub(self.pos));
        }
        stop
    }

    /// Is the next piece here from end to end? (More may still be written after it.)
    fn whole(&self) -> bool {
        let rest = self.src.get(self.pos..).unwrap_or(&[]);
        let has = |from: usize, what: &str| {
            let w: Vec<char> = what.chars().collect();
            rest.get(from..).and_then(|r| r.windows(w.len()).position(|x| x.iter().zip(&w).all(|(a, b)| a.eq_ignore_ascii_case(b)))).map(|i| i + from)
        };
        match (rest.first(), rest.get(1)) {
            (Some(_), _) if self.plain => true,
            (None, _) | (Some('<'), None) => false,
            (Some('<'), Some('!')) if self.starts("<!--") => has(2, "-->").or_else(|| has(4, "--!>")).is_some(),
            (Some('<'), Some('!')) if self.starts("<![CDATA[") => has(9, "]]>").is_some(),
            (Some('<'), Some('!' | '/' | '?')) => has(2, ">").is_some(),
            (Some('<'), Some(c)) if c.is_ascii_alphabetic() => {
                let (mut quote, mut value, mut end) = (None, false, None);
                for (i, &c) in rest.iter().enumerate().skip(1) {
                    match quote {
                        Some(q) => {
                            if c == q {
                                quote = None;
                            }
                        }
                        None if c == '>' => {
                            end = Some(i);
                            break;
                        }
                        None if value && (c == '"' || c == '\'') => {
                            quote = Some(c);
                            value = false;
                        }
                        None => value = c == '=' || (value && is_ascii_ws(c)),
                    }
                }
                let Some(end) = end else { return false };
                let name: String = rest[1..end].iter().take_while(|c| !is_ascii_ws(**c) && **c != '/').take(12).map(|c| c.to_ascii_lowercase()).collect();
                let raw = matches!(name.as_str(), "script" | "style" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript");
                !raw || self.stack.last().is_some_and(|o| !o.html) || has(end, &("</".to_string() + &name)).is_some_and(|i| has(i, ">").is_some())
            }
            (Some('<'), _) => true,
            // Text: a name of a character that may go on.
            _ => {
                let text = rest.iter().position(|c| *c == '<').unwrap_or(rest.len());
                text < rest.len() || !rest[..text].iter().rev().take(32).take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '&' | '#')).any(|c| *c == '&')
            }
        }
    }

    fn finish<P: Pagina>(&mut self, p: &mut P) {
        if !self.part {
            self.need(p, Mode::InBody);
        }
    }

    fn peek(&self, k: usize) -> Option<char> {
        self.src.get(self.pos + k).copied()
    }

    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek(i).is_some_and(|d| d.eq_ignore_ascii_case(&c)))
    }

    fn step<P: Pagina>(&mut self, p: &mut P) -> Option<Node> {
        if self.plain {
            let rest: String = self.src[self.pos..].iter().collect();
            self.pos = self.src.len();
            self.add_text(p, &rest.replace('\0', "\u{fffd}"));
            return None;
        }
        let c = self.peek(0)?;
        if c != '<' {
            let start = self.pos;
            while self.peek(0).is_some_and(|c| c != '<') {
                self.pos += 1;
            }
            let raw: String = self.src[start..self.pos].iter().collect();
            self.text.push_str(&decode_entities(&raw, false));
            return None;
        }
        let token = self.tag();
        let Some(token) = token else {
            // Not a tag: the '<' is text.
            if self.pos < self.src.len() {
                self.text.push('<');
                self.pos += 1;
            }
            return None;
        };
        self.flush(p);
        match token {
            Token::Comment(t) => {
                self.comment(p, &t);
                None
            }
            Token::Doctype(name, public, system) => {
                if self.frag.is_none() && self.mode == Mode::Initial {
                    let d = p.new_node(self.doc, NewNode::Doctype { name: &name, public_id: public.as_deref().unwrap_or(""), system_id: system.as_deref().unwrap_or("") });
                    p.insert(self.doc, d, None);
                    p.set_quirks(self.doc, name != "html" || public.as_deref().is_some_and(|x| x.to_ascii_lowercase().starts_with("-//w3c//dtd html 3")));
                    self.mode = Mode::BeforeHtml;
                }
                None
            }
            Token::Start(t) => self.start(p, t),
            Token::End(n) => self.end(p, &n),
        }
    }

    // ---- tokens

    fn tag(&mut self) -> Option<Token> {
        let save = self.pos;
        match self.peek(1) {
            Some('!') => {
                if self.starts("<!--") {
                    self.pos += 4;
                    if self.peek(0) == Some('>') {
                        self.pos += 1;
                        return Some(Token::Comment(String::new()));
                    }
                    let start = self.pos;
                    while self.pos < self.src.len() && !self.starts("-->") && !self.starts("--!>") {
                        self.pos += 1;
                    }
                    let t: String = self.src[start..self.pos].iter().collect();
                    self.pos = (self.pos + if self.starts("-->") { 3 } else { 4 }).min(self.src.len());
                    return Some(Token::Comment(t));
                }
                if self.starts("<!doctype") {
                    self.pos += 9;
                    let start = self.pos;
                    while self.peek(0).is_some_and(|c| c != '>') {
                        self.pos += 1;
                    }
                    let t: String = self.src[start..self.pos].iter().collect();
                    self.pos = (self.pos + 1).min(self.src.len());
                    return Some(doctype(&t));
                }
                if self.starts("<![CDATA[") && self.stack.last().is_some_and(|o| !o.html) {
                    self.pos += 9;
                    while self.pos < self.src.len() && !self.starts("]]>") {
                        let c = self.src[self.pos];
                        self.text.push(c);
                        self.pos += 1;
                    }
                    self.pos = (self.pos + 3).min(self.src.len());
                    // Nothing to insert: the text is already collected.
                    return self.next_token_after_cdata();
                }
                self.pos += 2;
                Some(Token::Comment(self.until_gt()))
            }
            Some('?') => {
                self.pos += 1;
                Some(Token::Comment(self.until_gt()))
            }
            Some('/') if self.peek(2).is_some_and(|c| c.is_ascii_alphabetic()) => {
                self.pos += 2;
                let t = self.tag_body()?;
                Some(Token::End(t.name))
            }
            Some('/') if self.peek(2) == Some('>') => {
                self.pos += 3;
                self.next_token_after_cdata()
            }
            Some('/') if self.peek(2).is_some() => {
                self.pos += 2;
                Some(Token::Comment(self.until_gt()))
            }
            Some(c) if c.is_ascii_alphabetic() => {
                self.pos += 1;
                let t = self.tag_body();
                if t.is_none() {
                    // End of text inside a tag: everything from '<' is dropped.
                    self.pos = self.src.len();
                }
                t.map(Token::Start)
            }
            _ => {
                self.pos = save;
                None
            }
        }
    }

    /// After something that makes no token: an empty text step.
    fn next_token_after_cdata(&mut self) -> Option<Token> {
        if self.peek(0) == Some('<') { self.tag() } else { self.text_only() }
    }

    fn text_only(&mut self) -> Option<Token> {
        // `step` treats None as "the '<' is text"; avoid that by reading the text here.
        let start = self.pos;
        while self.peek(0).is_some_and(|c| c != '<') {
            self.pos += 1;
        }
        let raw: String = self.src[start..self.pos].iter().collect();
        self.text.push_str(&decode_entities(&raw, false));
        if self.pos < self.src.len() { self.tag() } else { None }
    }

    fn until_gt(&mut self) -> String {
        let start = self.pos;
        while self.peek(0).is_some_and(|c| c != '>') {
            self.pos += 1;
        }
        let t = self.src[start..self.pos].iter().collect();
        self.pos = (self.pos + 1).min(self.src.len());
        t
    }

    /// Name and attributes, up to and with '>'.
    fn tag_body(&mut self) -> Option<Tag> {
        let mut name = String::new();
        while let Some(c) = self.peek(0) {
            if is_ascii_ws(c) || c == '/' || c == '>' {
                break;
            }
            name.push(c.to_ascii_lowercase());
            self.pos += 1;
        }
        let mut t = Tag { name, attrs: Vec::new(), self_closing: false };
        loop {
            let c = self.peek(0)?;
            if is_ascii_ws(c) {
                self.pos += 1;
            } else if c == '>' {
                self.pos += 1;
                return Some(t);
            } else if c == '/' {
                self.pos += 1;
                if self.peek(0) == Some('>') {
                    t.self_closing = true;
                }
            } else {
                let mut n = String::new();
                n.push(c.to_ascii_lowercase());
                self.pos += 1;
                while let Some(c) = self.peek(0) {
                    if is_ascii_ws(c) || matches!(c, '/' | '>' | '=') {
                        break;
                    }
                    n.push(c.to_ascii_lowercase());
                    self.pos += 1;
                }
                while self.peek(0).is_some_and(is_ascii_ws) {
                    self.pos += 1;
                }
                let mut v = String::new();
                if self.peek(0) == Some('=') {
                    self.pos += 1;
                    while self.peek(0).is_some_and(is_ascii_ws) {
                        self.pos += 1;
                    }
                    match self.peek(0)? {
                        q @ ('"' | '\'') => {
                            self.pos += 1;
                            while self.peek(0)? != q {
                                v.push(self.src[self.pos]);
                                self.pos += 1;
                            }
                            self.pos += 1;
                        }
                        '>' => {}
                        _ => {
                            while let Some(c) = self.peek(0) {
                                if is_ascii_ws(c) || c == '>' {
                                    break;
                                }
                                v.push(c);
                                self.pos += 1;
                            }
                        }
                    }
                }
                if !t.attrs.iter().any(|(k, _)| *k == n) {
                    t.attrs.push((n, decode_entities(&v, true)));
                }
            }
        }
    }

    // ---- the tree

    fn place(&self) -> Node {
        match self.stack.last() {
            Some(o) => o.inner,
            None => self.frag.as_ref().map_or(self.doc, |f| f.0),
        }
    }

    fn current(&self) -> &str {
        match self.stack.last() {
            Some(o) if o.html => &o.name,
            Some(_) => "",
            None => self.frag.as_ref().map_or("", |f| f.1.1.as_str()),
        }
    }

    /// The place for something that is not allowed in a table: before the table (foster parenting).
    fn foster(&self, p: &impl Pagina) -> Option<(Node, Node)> {
        if !matches!(self.current(), "table" | "tbody" | "tfoot" | "thead" | "tr") {
            return None;
        }
        let i = self.stack.iter().rposition(|o| o.html && o.name == "table")?;
        let table = self.stack[i].node;
        p.parent(table).map(|par| (par, table))
    }

    fn add_text<P: Pagina>(&mut self, p: &mut P, t: &str) {
        if t.is_empty() {
            return;
        }
        let (parent, before) = if t.chars().all(is_ascii_ws) {
            (self.place(), None)
        } else {
            match self.foster(p) {
                Some((a, b)) => (a, Some(b)),
                None => (self.place(), None),
            }
        };
        let prev = match before {
            Some(b) => p.prev_sibling(b),
            None => p.last_child(parent),
        };
        if let Some(prev) = prev.filter(|l| p.kind(*l) == Some(NodeKind::Text)) {
            let joined = p.data(prev).to_owned() + t;
            p.set_data(prev, &joined);
        } else {
            let doc = p.owner_document(parent);
            let n = p.new_node(doc, NewNode::Text(t));
            p.insert(parent, n, before);
        }
    }

    /// Inserts the collected text.
    fn flush<P: Pagina>(&mut self, p: &mut P) {
        if self.text.is_empty() {
            return;
        }
        let t = core::mem::take(&mut self.text);
        let mut t = t.as_str();
        if self.mode < Mode::InBody {
            let rest = t.trim_start_matches(is_ascii_ws);
            let ws = &t[..t.len() - rest.len()];
            if matches!(self.mode, Mode::InHead | Mode::AfterHead) && !ws.is_empty() {
                self.add_text(p, ws);
            }
            if rest.is_empty() {
                return;
            }
            self.need(p, Mode::InBody);
            t = rest;
        }
        let t = t.replace('\0', "");
        self.add_text(p, &t);
    }

    fn comment<P: Pagina>(&mut self, p: &mut P, t: &str) {
        let parent = if self.frag.is_none() && self.mode <= Mode::BeforeHtml { self.doc } else { self.place() };
        let doc = p.owner_document(parent);
        let n = p.new_node(doc, NewNode::Comment(t));
        p.insert(parent, n, None);
    }

    /// Makes the elements a page always has, until the parser is in `mode`.
    fn need<P: Pagina>(&mut self, p: &mut P, mode: Mode) {
        while self.mode < mode {
            match self.mode {
                Mode::Initial => {
                    p.set_quirks(self.doc, true);
                    self.mode = Mode::BeforeHtml;
                }
                Mode::BeforeHtml => {
                    self.open(p, "html", &[]);
                    self.mode = Mode::BeforeHead;
                }
                Mode::BeforeHead => {
                    self.head = Some(self.open(p, "head", &[]));
                    self.mode = Mode::InHead;
                }
                Mode::InHead => {
                    self.pop_to("head");
                    self.mode = Mode::AfterHead;
                }
                Mode::AfterHead => {
                    self.open(p, "body", &[]);
                    self.mode = Mode::InBody;
                }
                Mode::InBody => {}
            }
        }
    }

    fn open<P: Pagina>(&mut self, p: &mut P, name: &str, attrs: &[(String, String)]) -> Node {
        self.open_ns(p, HTML_NS, name, attrs)
    }

    fn open_ns<P: Pagina>(&mut self, p: &mut P, ns: &'static str, name: &str, attrs: &[(String, String)]) -> Node {
        let allowed = ns != HTML_NS || TABLE_PARTS.contains(&name) || matches!(name, "script" | "style" | "template" | "input" | "form");
        let (parent, before) = match if allowed { None } else { self.foster(p) } {
            Some((a, b)) => (a, Some(b)),
            None => (self.place(), None),
        };
        let doc = p.owner_document(parent);
        let n = p.new_node(doc, NewNode::Element { ns, prefix: "", local: name });
        for (k, v) in attrs {
            if ns == HTML_NS {
                p.set_attr(n, "", "", k, v);
            } else {
                foreign_attr(p, n, ns, k, v);
            }
        }
        p.insert(parent, n, before);
        let inner = if ns == HTML_NS && name == "template" { p.template_content(n).unwrap_or(n) } else { n };
        self.stack.push(Open { node: n, inner, html: ns == HTML_NS, ns, name: name.to_string() });
        n
    }

    fn pop_to(&mut self, name: &str) {
        if let Some(i) = self.stack.iter().rposition(|o| o.html && o.name == name) {
            self.stack.truncate(i);
        }
    }

    fn in_scope(&self, names: &[&str], extra: &[&str]) -> Option<usize> {
        for (i, o) in self.stack.iter().enumerate().rev() {
            if o.html && names.contains(&o.name.as_str()) {
                return Some(i);
            }
            if o.html && (SCOPE.contains(&o.name.as_str()) || extra.contains(&o.name.as_str())) {
                return None;
            }
            if !o.html && matches!(o.name.as_str(), "foreignObject" | "desc" | "title" | "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml") {
                return None;
            }
        }
        None
    }

    fn close_p(&mut self) {
        if let Some(i) = self.in_scope(&["p"], &["button"]) {
            self.stack.truncate(i);
        }
    }

    fn start<P: Pagina>(&mut self, p: &mut P, t: Tag) -> Option<Node> {
        let name = t.name.as_str();
        // Foreign content.
        if let Some(o) = self.stack.last().filter(|o| !o.html).cloned() {
            let integration = (o.ns == SVG_NS && matches!(o.name.as_str(), "foreignObject" | "desc" | "title"))
                || (o.ns == MATHML_NS && matches!(o.name.as_str(), "mi" | "mo" | "mn" | "ms" | "mtext") && !matches!(name, "mglyph" | "malignmark"));
            if !integration {
                let out = BREAKOUT.contains(&name) || name == "font" && t.attrs.iter().any(|a| matches!(a.0.as_str(), "color" | "face" | "size"));
                if !out {
                    let n = if o.ns == SVG_NS { svg_name(name) } else { name.to_string() };
                    self.open_ns(p, o.ns, &n, &t.attrs);
                    if t.self_closing {
                        self.stack.pop();
                    }
                    return None;
                }
                while self.stack.last().is_some_and(|o| !o.html) {
                    self.stack.pop();
                }
            }
        } else if self.stack.is_empty() {
            let ns = match &self.frag {
                Some((_, (ns, _))) if ns == SVG_NS => Some(SVG_NS),
                Some((_, (ns, _))) if ns == MATHML_NS => Some(MATHML_NS),
                _ => None,
            };
            if let Some(ns) = ns.filter(|_| !BREAKOUT.contains(&name)) {
                let n = if ns == SVG_NS { svg_name(name) } else { name.to_string() };
                self.open_ns(p, ns, &n, &t.attrs);
                if t.self_closing {
                    self.stack.pop();
                }
                return None;
            }
        }
        match name {
            "html" => {
                if self.frag.is_some() {
                    return None;
                }
                if self.mode < Mode::BeforeHead {
                    self.need(p, Mode::BeforeHtml);
                    self.open(p, "html", &t.attrs);
                    self.mode = Mode::BeforeHead;
                } else if let Some(h) = self.stack.first().map(|o| o.node) {
                    merge_attrs(p, h, &t.attrs);
                }
                return None;
            }
            "head" => {
                if !self.part && self.mode < Mode::InHead {
                    self.need(p, Mode::BeforeHead);
                    self.head = Some(self.open(p, "head", &t.attrs));
                    self.mode = Mode::InHead;
                }
                return None;
            }
            "body" | "frameset" => {
                if self.part {
                    return None;
                }
                if self.mode < Mode::InBody {
                    self.need(p, Mode::AfterHead);
                    self.open(p, name, &t.attrs);
                    self.mode = Mode::InBody;
                } else if let Some(b) = self.stack.get(1).map(|o| o.node) {
                    merge_attrs(p, b, &t.attrs);
                }
                return None;
            }
            _ => {}
        }
        if self.mode < Mode::InBody {
            if HEAD_TAGS.contains(&name) {
                if self.mode == Mode::AfterHead {
                    // Goes back into the head.
                    if let Some(h) = self.head {
                        let ns = HTML_NS;
                        self.stack.push(Open { node: h, inner: h, html: true, ns, name: "head".into() });
                        self.mode = Mode::InHead;
                    }
                } else {
                    self.need(p, Mode::InHead);
                }
            } else if !(self.mode == Mode::InHead && self.in_template()) {
                self.need(p, Mode::InBody);
            }
        }
        if self.stack.len() > self.max_depth {
            self.stack.pop();
        }
        // Table structure.
        if TABLE_PARTS.contains(&name) && !self.prepare_table(p, name) {
            return None;
        }
        match name {
            "li" => {
                if let Some(i) = self.in_scope(&["li"], &["ul", "ol"]) {
                    self.stack.truncate(i);
                }
            }
            "dd" | "dt" => {
                if let Some(i) = self.in_scope(&["dd", "dt"], &["dl"]) {
                    self.stack.truncate(i);
                }
            }
            "option" if self.current() == "option" => {
                self.stack.pop();
            }
            "optgroup" => {
                if self.current() == "option" {
                    self.stack.pop();
                }
                if self.current() == "optgroup" {
                    self.stack.pop();
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_p();
                if matches!(self.current(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                    self.stack.pop();
                }
            }
            "a" | "button" | "nobr" => {
                if let Some(i) = self.in_scope(&[name], &[]) {
                    self.stack.truncate(i);
                }
            }
            "image" => {
                self.open(p, "img", &t.attrs);
                self.stack.pop();
                return None;
            }
            _ => {}
        }
        if CLOSES_P.contains(&name) {
            self.close_p();
        }
        if name == "svg" || name == "math" {
            self.open_ns(p, if name == "svg" { SVG_NS } else { MATHML_NS }, name, &t.attrs);
            if t.self_closing {
                self.stack.pop();
            }
            return None;
        }
        self.open(p, name, &t.attrs);
        if VOID.contains(&name) {
            self.stack.pop();
            return None;
        }
        if name == "script" {
            let (from, line) = if self.script_at.0 <= self.pos { self.script_at } else { (0, 1) };
            self.script_at = (self.pos, line + self.src[from..self.pos].iter().filter(|c| **c == '\n').count() as u32);
        }
        match name {
            "title" | "textarea" => self.raw_text(p, name, true),
            "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" | "script" => {
                self.raw_text(p, name, false);
            }
            "plaintext" => {
                self.plain = true;
            }
            "pre" | "listing" if self.peek(0) == Some('\n') => self.pos += 1,
            _ => {}
        }
        if name == "script" {
            return self.last_closed.take_script();
        }
        None
    }

    fn in_template(&self) -> bool {
        self.stack.iter().any(|o| o.html && o.name == "template")
    }

    /// Opens / closes table elements so that `name` can come next; false = the tag is ignored.
    fn prepare_table<P: Pagina>(&mut self, p: &mut P, name: &str) -> bool {
        let ctx = self.frag.as_ref().map_or("", |f| f.1.1.as_str()).to_string();
        let table = self.stack.iter().rposition(|o| o.html && matches!(o.name.as_str(), "table" | "template"));
        let base = match table {
            Some(i) if self.stack[i].name == "template" => {
                return !matches!(self.current(), "select");
            }
            Some(i) => i + 1,
            None if matches!(ctx.as_str(), "table" | "tbody" | "thead" | "tfoot" | "tr" | "template") => 0,
            None => return false,
        };
        let has = |s: &Self, names: &[&str]| s.stack[base..].iter().position(|o| o.html && names.contains(&o.name.as_str())).map(|i| i + base);
        match name {
            "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => self.stack.truncate(base),
            "col" => {
                if self.current() != "colgroup" {
                    self.stack.truncate(base);
                    if ctx != "colgroup" {
                        self.open(p, "colgroup", &[]);
                    }
                }
            }
            "tr" => match has(self, &["tbody", "thead", "tfoot"]) {
                Some(i) => self.stack.truncate(i + 1),
                None => {
                    self.stack.truncate(base);
                    if !(base == 0 && matches!(ctx.as_str(), "tbody" | "thead" | "tfoot")) {
                        self.open(p, "tbody", &[]);
                    }
                }
            },
            _ => match has(self, &["tr"]) {
                Some(i) => self.stack.truncate(i + 1),
                None => {
                    if !(base == 0 && ctx == "tr") {
                        self.prepare_table(p, "tr");
                        self.open(p, "tr", &[]);
                    } else {
                        self.stack.truncate(base);
                    }
                }
            },
        }
        true
    }

    /// Text of the element just opened, up to its end tag.
    fn raw_text<P: Pagina>(&mut self, p: &mut P, name: &str, decode: bool) {
        let close = "</".to_string() + name;
        let start = self.pos;
        let mut end = self.src.len();
        let mut i = self.pos;
        while i < self.src.len() {
            if self.src[i] == '<' {
                self.pos = i;
                if self.starts(&close) && self.peek(close.len()).is_none_or(|c| is_ascii_ws(c) || c == '/' || c == '>') {
                    end = i;
                    break;
                }
            }
            i += 1;
        }
        let mut t: String = self.src[start..end].iter().collect();
        self.pos = end;
        if end < self.src.len() {
            self.until_gt();
        }
        if decode {
            t = decode_entities(&t, false);
        }
        if name == "textarea" && t.starts_with('\n') {
            t.remove(0);
        }
        let t = t.replace('\0', "\u{fffd}");
        self.add_text(p, &t);
        self.last_closed = Closed(self.stack.pop().map(|o| o.node));
    }

    fn end<P: Pagina>(&mut self, p: &mut P, name: &str) -> Option<Node> {
        if let Some(o) = self.stack.last().filter(|o| !o.html).cloned() {
            // Foreign content: the nearest element with this name.
            let i = self.stack.iter().rposition(|x| x.name.eq_ignore_ascii_case(name));
            let html_below = self.stack.iter().rposition(|x| x.html).unwrap_or(0);
            if let Some(i) = i.filter(|i| *i >= html_below) {
                let script = !self.stack[i].html && name == "script" && self.stack[i].ns == SVG_NS;
                let n = self.stack[i].node;
                self.stack.truncate(i);
                return script.then_some(n);
            }
            if !matches!(name, "p" | "br") {
                let _ = o;
                return None;
            }
        }
        if self.mode < Mode::InBody && !self.in_template() {
            match name {
                "head" => {
                    self.need(p, Mode::AfterHead);
                    return None;
                }
                "body" | "html" | "br" => self.need(p, Mode::InBody),
                _ => return None,
            }
        }
        match name {
            // Later text still goes into the body.
            "body" | "html" => {}
            "br" => {
                self.open(p, "br", &[]);
                self.stack.pop();
            }
            "p" => {
                if self.in_scope(&["p"], &["button"]).is_none() {
                    self.open(p, "p", &[]);
                }
                self.close_p();
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if let Some(i) = self.in_scope(&["h1", "h2", "h3", "h4", "h5", "h6"], &[]) {
                    self.stack.truncate(i);
                }
            }
            "template" => self.pop_to("template"),
            "table" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th" | "caption" => {
                for i in (0..self.stack.len()).rev() {
                    let o = &self.stack[i];
                    if o.html && o.name == name {
                        self.stack.truncate(i);
                        break;
                    }
                    if o.html && (o.name == "template" || (o.name == "table" && name != "table")) {
                        break;
                    }
                }
            }
            "select" => self.pop_to("select"),
            _ => {
                if let Some(i) = self.in_scope(&[name], if name == "li" { &["ul", "ol"] } else { &[] }) {
                    self.stack.truncate(i);
                }
            }
        }
        None
    }
}

fn svg_name(n: &str) -> String {
    SVG_NAMES.iter().find(|s| s.eq_ignore_ascii_case(n)).map_or_else(|| n.to_string(), |s| s.to_string())
}

fn foreign_attr<P: Pagina>(p: &mut P, n: Node, ns: &str, k: &str, v: &str) {
    if k == "xmlns" {
        return p.set_attr(n, XMLNS_NS, "", "xmlns", v);
    }
    if let Some((pre, local)) = k.split_once(':') {
        let ans = match pre {
            "xlink" => XLINK_NS,
            "xml" => XML_NS,
            "xmlns" => XMLNS_NS,
            _ => "",
        };
        if !ans.is_empty() {
            return p.set_attr(n, ans, pre, local, v);
        }
    }
    let k = match k {
        k if ns == SVG_NS => SVG_ATTRS.iter().find(|s| s.eq_ignore_ascii_case(k)).copied().unwrap_or(k),
        "definitionurl" if ns == MATHML_NS => "definitionURL",
        k => k,
    };
    p.set_attr(n, "", "", k, v)
}

fn merge_attrs<P: Pagina>(p: &mut P, n: Node, attrs: &[(String, String)]) {
    for (k, v) in attrs {
        if attr(p, n, k).is_none() {
            p.set_attr(n, "", "", k, v);
        }
    }
}

fn doctype(t: &str) -> Token {
    let t = t.trim_matches(is_ascii_ws);
    let end = t.find(is_ascii_ws).unwrap_or(t.len());
    let name = lower(&t[..end]);
    let rest = t[end..].trim_start_matches(is_ascii_ws);
    fn quoted(s: &str) -> (Option<String>, &str) {
        let s = s.trim_start_matches(is_ascii_ws);
        match s.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let body = &s[1..];
                let e = body.find(q).unwrap_or(body.len());
                (Some(body[..e].to_string()), body.get(e + 1..).unwrap_or(""))
            }
            _ => (None, s),
        }
    }
    let kw = rest.get(..6).map(lower);
    match kw.as_deref() {
        Some("public") => {
            let (public, r) = quoted(&rest[6..]);
            let (system, _) = quoted(r);
            Token::Doctype(name, public, system)
        }
        Some("system") => Token::Doctype(name, None, quoted(&rest[6..]).0),
        _ => Token::Doctype(name, None, None),
    }
}

/// Character references (13.2.5.72–80).
pub fn decode_entities(s: &str, in_attr: bool) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(num) = rest.strip_prefix('#') {
            let (digits, radix) = match num.strip_prefix(['x', 'X']) {
                Some(h) => (h, 16),
                None => (num, 10),
            };
            let end = digits.find(|c: char| !c.is_digit(radix)).unwrap_or(digits.len());
            if end > 0 {
                let code = u32::from_str_radix(&digits[..end], radix).unwrap_or(0x110000);
                out.push(match code {
                    0 => '\u{fffd}',
                    // These numbers mean the characters of windows-1252.
                    0x80..=0x9F => encoding::decode("windows-1252", &[code as u8], false).and_then(|s| s.chars().next()).unwrap_or('\u{fffd}'),
                    c => char::from_u32(c).unwrap_or('\u{fffd}'),
                });
                rest = digits[end..].strip_prefix(';').unwrap_or(&digits[end..]);
                continue;
            }
        } else {
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
            let find = |name: &str| entity_table::TABLE.binary_search_by(|e| e.0.cmp(name)).ok().map(|i| &entity_table::TABLE[i]);
            if rest[end..].starts_with(';') {
                if let Some(e) = find(&rest[..end]) {
                    out.push_str(e.1);
                    rest = &rest[end + 1..];
                    continue;
                }
            }
            // The longest of the old names that need no `;` (the longest has six letters).
            let short = (2..=end.min(6)).rev().find_map(|n| find(&rest[..n]).filter(|e| e.2).map(|e| (n, e.1)));
            if let Some((n, text)) = short {
                let more = rest[n..].starts_with(|c: char| c == '=' || c.is_ascii_alphanumeric());
                if !(in_attr && more) {
                    out.push_str(text);
                    rest = &rest[n..];
                    continue;
                }
            }
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

/// The raw-text element that was just closed (a script to run, maybe).
#[derive(Default)]
struct Closed(Option<Node>);

impl Closed {
    fn take_script(&mut self) -> Option<Node> {
        self.0.take()
    }
}
